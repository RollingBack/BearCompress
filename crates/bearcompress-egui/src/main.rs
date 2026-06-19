//! BearCompress egui — lightweight native compression tool
//!
//! Drag a file/folder, watch the hardware-aware strategy pick the best settings,
//! and see real-time progress.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use bearcompress_core::{
    analyze_path, compress, determine_compression_strategy, format_size, get_hardware_info,
    resolve_output_path, ArchiveFormat, CancelToken, CompressRequest, FnProgress, TierPreference,
};
use eframe::egui;
use std::path::PathBuf;
use std::sync::mpsc;

fn main() -> Result<(), eframe::Error> {
    eframe::run_native(
        "BearCompress",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([520.0, 680.0])
                .with_min_inner_size([400.0, 400.0]),
            ..Default::default()
        },
        Box::new(|_cc| Ok(Box::new(BearCompressApp::default()))),
    )
}

struct CompressJob {
    cancel: CancelToken,
    progress_rx: mpsc::Receiver<f32>,
    handle: Option<std::thread::JoinHandle<Result<String, String>>>,
}

#[derive(Default)]
struct BearCompressApp {
    picked_path: Option<PathBuf>,
    status: String,
    result: Option<String>,
    job: Option<CompressJob>,
}

impl eframe::App for BearCompressApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Poll progress from compress thread
        let progress_pct = self
            .job
            .as_ref()
            .and_then(|j| j.progress_rx.try_recv().ok())
            .unwrap_or(0.0);

        // Check if compress thread finished
        if let Some(ref job) = self.job {
            if let Some(ref handle) = job.handle {
                if handle.is_finished() {
                    let mut job = self.job.take().unwrap();
                    let handle = job.handle.take().unwrap();
                    match handle.join().unwrap() {
                        Ok(summary) => self.result = Some(summary),
                        Err(e) => self.result = Some(format!("失败: {}", e)),
                    }
                }
            }
        }

        let compressing = self.job.is_some();

        // Accept drops when idle
        if !compressing {
            self.accept_drops(&ctx);
        }

        egui::CentralPanel::default().show_inside(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.heading("🐻 BearCompress");
                ui.label("智能检测 · 自动优化 · 极致压缩");
            });

            ui.add_space(12.0);

            if let Some(ref path) = self.picked_path {
                ui.label(format!("已选择: {}", path.display()));
                ui.add_space(4.0);
                ui.label(&self.status);

                if compressing {
                    ui.add_space(8.0);
                    let bar = egui::ProgressBar::new((progress_pct / 100.0).clamp(0.0, 1.0))
                        .show_percentage()
                        .animate(true);
                    ui.add(bar);

                    if ui.button("✕ 取消").clicked() {
                        if let Some(ref job) = self.job {
                            job.cancel.cancel();
                        }
                    }
                }

                if let Some(ref result) = self.result {
                    ui.add_space(8.0);
                    ui.separator();
                    ui.label(result);
                    if ui.button("🔄 再来一个").clicked() {
                        self.reset();
                    }
                }

                if !compressing && self.result.is_none() {
                    ui.add_space(8.0);
                    if ui.button("⚡ 智能压缩").clicked() {
                        self.start_compress();
                    }
                }
            } else {
                ui.add_space(40.0);
                ui.label("拖文件或文件夹到窗口");
                ui.add_space(8.0);
                ui.label("或点击下方按钮选择");

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button("📄 选择文件").clicked() {
                        if let Some(path) = rfd::FileDialog::new().pick_file() {
                            self.analyze(path);
                        }
                    }
                    if ui.button("📁 选择文件夹").clicked() {
                        if let Some(path) = rfd::FileDialog::new().pick_folder() {
                            self.analyze(path);
                        }
                    }
                });
            }
        });

        // Repaint during compression for progress updates
        if compressing {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
}

impl BearCompressApp {
    fn reset(&mut self) {
        self.picked_path = None;
        self.status.clear();
        self.result = None;
        self.job = None;
    }

    fn accept_drops(&mut self, ctx: &egui::Context) {
        ctx.input(|i| {
            if let Some(dropped) = i.raw.dropped_files.first() {
                if let Some(p) = dropped.path.as_ref() {
                    self.analyze(p.to_path_buf());
                }
            }
        });
    }

    fn analyze(&mut self, path: PathBuf) {
        match analyze_path(&path) {
            Ok(analysis) => {
                let hw = get_hardware_info();
                let strategy = determine_compression_strategy(&analysis, &hw, TierPreference::Auto);
                self.status = format!(
                    "{} — {} 个文件 — 策略: {:?} ({}线程, zstd-{})",
                    format_size(analysis.total_size),
                    analysis.file_count,
                    strategy.tier,
                    strategy.threads,
                    strategy.zstd_level,
                );
                self.picked_path = Some(path);
            }
            Err(e) => {
                self.status = format!("分析失败: {}", e);
            }
        }
    }

    fn start_compress(&mut self) {
        let Some(ref source) = self.picked_path else {
            return;
        };

        let source = source.clone();
        let analysis = analyze_path(&source).expect("analyze in start_compress");
        let hw = get_hardware_info();
        let strategy = determine_compression_strategy(&analysis, &hw, TierPreference::Auto);
        let output = resolve_output_path(&source, None, true, Some(ArchiveFormat::Zstd))
            .expect("output path");
        let cancel = CancelToken::new();
        let cancel_clone = cancel.clone();

        let (tx, rx) = mpsc::channel();

        let handle = std::thread::spawn(move || {
            let mut progress = FnProgress::new(move |p| {
                let _ = tx.send(p.percentage);
            });

            let result = compress(
                CompressRequest {
                    source: source.clone(),
                    output: output.clone(),
                    format: ArchiveFormat::Zstd,
                    strategy,
                    analysis: Some(analysis),
                    entry_paths: None,
                    cancel: Some(cancel_clone),
                    compute_output_sha256: false,
                },
                &mut progress,
            );

            match result {
                Ok(r) => Ok(r.summary()),
                Err(e) => Err(e.to_string()),
            }
        });

        self.status = "压缩中...".into();
        self.job = Some(CompressJob {
            cancel,
            progress_rx: rx,
            handle: Some(handle),
        });
    }
}
