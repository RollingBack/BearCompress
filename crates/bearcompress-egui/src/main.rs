//! BearCompress egui — lightweight native compression tool
//!
//! Dark neon theme, hardware-aware strategy, animated progress.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use bearcompress_core::{
    analyze_path, compress, determine_compression_strategy, format_size, get_hardware_info,
    resolve_output_path, ArchiveFormat, CancelToken, CompressRequest, FnProgress, HardwareInfo,
    TierPreference,
};
use eframe::egui::{self, Color32, CornerRadius, Frame, Stroke, Vec2};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Instant;

// ── Neon bear theme ──
const PURPLE: Color32 = Color32::from_rgb(168, 85, 247);
const CYAN: Color32 = Color32::from_rgb(6, 182, 212);
const PINK: Color32 = Color32::from_rgb(236, 72, 153);
const DARK_BG: Color32 = Color32::from_rgb(15, 23, 42);
const SURFACE: Color32 = Color32::from_rgb(20, 30, 52);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(248, 250, 252);
const TEXT_DIM: Color32 = Color32::from_rgb(148, 163, 184);

fn main() -> Result<(), eframe::Error> {
    eframe::run_native(
        "BearCompress",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([560.0, 720.0])
                .with_min_inner_size([420.0, 500.0])
                .with_decorations(false) // frameless — custom titlebar
                .with_transparent(true),
            ..Default::default()
        },
        Box::new(|cc| {
            setup_theme(&cc.egui_ctx);
            Ok(Box::new(BearCompressApp::default()))
        }),
    )
}

fn setup_theme(ctx: &egui::Context) {
    let mut style = (*ctx.global_style()).clone();
    style.visuals.override_text_color = Some(TEXT_PRIMARY);
    style.visuals.panel_fill = DARK_BG;
    style.visuals.window_fill = DARK_BG;
    style.visuals.extreme_bg_color = SURFACE;
    style.visuals.widgets.noninteractive.bg_fill = SURFACE;
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(30, 40, 60);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(60, 50, 80);
    style.visuals.widgets.active.bg_fill = PURPLE;
    style.visuals.selection.bg_fill = PURPLE;
    ctx.set_global_style(style);
}

struct CompressJob {
    cancel: CancelToken,
    progress_rx: mpsc::Receiver<f32>,
    handle: Option<std::thread::JoinHandle<Result<String, String>>>,
}

struct BearCompressApp {
    // File state
    picked_path: Option<PathBuf>,
    status: String,
    result: Option<String>,

    // Compression
    job: Option<CompressJob>,
    tier: TierPreference,
    format: ArchiveFormat,

    // Hardware (refreshed periodically)
    hw: HardwareInfo,
    hw_last_update: Instant,

    // UI state
    show_settings: bool,
    drop_hover: bool,
    anim_t: f64, // animation time for particles
}

impl Default for BearCompressApp {
    fn default() -> Self {
        Self {
            picked_path: None,
            status: String::new(),
            result: None,
            job: None,
            tier: TierPreference::Auto,
            format: ArchiveFormat::Zstd,
            hw: get_hardware_info(),
            hw_last_update: Instant::now(),
            show_settings: false,
            drop_hover: false,
            anim_t: 0.0,
        }
    }
}

impl eframe::App for BearCompressApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.anim_t += ui.input(|i| i.unstable_dt) as f64;

        // ── Poll progress ──
        let progress_pct = self
            .job
            .as_ref()
            .and_then(|j| j.progress_rx.try_recv().ok())
            .unwrap_or(0.0);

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

        // ── Hardware refresh (every 2s) ──
        if self.hw_last_update.elapsed().as_secs_f64() > 2.0 {
            self.hw = get_hardware_info();
            self.hw_last_update = Instant::now();
        }

        // ── Accept drops ──
        if !compressing {
            ctx.input(|i| {
                self.drop_hover = !i.raw.hovered_files.is_empty();
                if let Some(dropped) = i.raw.dropped_files.first() {
                    if let Some(p) = dropped.path.as_ref() {
                        self.analyze(p.to_path_buf());
                    }
                }
            });
        }

        // ── Paint background ──
        let screen = ctx.content_rect();
        ui.painter()
            .rect_filled(screen, CornerRadius::ZERO, DARK_BG);
        // Subtle grid
        let grid_spacing = 40.0;
        for x in (0..(screen.width() as i32)).step_by(grid_spacing as usize) {
            let x = x as f32;
            ui.painter().line_segment(
                [screen.left_top() + Vec2::new(x, 0.0), screen.left_top() + Vec2::new(x, screen.height())],
                Stroke::new(0.5, Color32::from_rgba_unmultiplied(99, 102, 241, 12)),
            );
        }

        // ── Custom titlebar ──
        self.titlebar(ui);

        // ── Main content ──
        Frame::NONE
            .inner_margin(egui::Margin::symmetric(24, 8))
            .show(ui, |ui| {
                // Header
                ui.vertical_centered(|ui| {
                    ui.add_space(12.0);
                    ui.heading(
                        egui::RichText::new("🐻 BearCompress")
                            .size(28.0)
                            .color(PURPLE),
                    );
                    ui.label(
                        egui::RichText::new("智能检测 · 自动优化 · 极致压缩")
                            .color(TEXT_DIM)
                            .size(13.0),
                    );
                });

                ui.add_space(16.0);

                // ── Hardware strip (always visible) ──
                self.hardware_strip(ui);

                ui.add_space(8.0);

                if self.picked_path.is_some() {
                    let path = self.picked_path.clone().unwrap();
                    self.file_info_card(ui, &path);

                    if compressing {
                        ui.add_space(12.0);
                        self.progress_section(ui, progress_pct);
                    }

                    if self.result.is_some() {
                        let result = self.result.clone().unwrap();
                        ui.add_space(12.0);
                        self.result_card(ui, &result);
                    }

                    if !compressing && self.result.is_none() {
                        ui.add_space(12.0);
                        let tier = self.tier;
                        let fmt = self.format;
                        self.action_buttons(ui, tier, fmt);
                    }
                } else {
                    // ── Empty state: drop zone ──
                    ui.add_space(20.0);
                    self.drop_zone(ui);
                }
            });

        // ── Settings modal ──
        if self.show_settings {
            self.settings_modal(ctx.clone());
        }

        if compressing {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
}

// ──────────────────────────────────────────
//  UI sections
// ──────────────────────────────────────────

impl BearCompressApp {
    fn reset(&mut self) {
        self.picked_path = None;
        self.status.clear();
        self.result = None;
        self.job = None;
    }

    fn titlebar(&mut self, ui: &mut egui::Ui) {
        let height = 32.0;
        let rect = egui::Rect::from_min_size(
            ui.next_widget_position(),
            Vec2::new(ui.available_width(), height),
        );
        let response = ui.allocate_rect(rect, egui::Sense::click());

        // Drag region
        if response.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        // Background
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(3, 7, 18, 210));

        // Title text
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "BearCompress",
            egui::FontId::proportional(12.0),
            TEXT_DIM,
        );

        // Settings gear button
        let gear_rect = egui::Rect::from_min_size(
            rect.right_top() + Vec2::new(-88.0, 0.0),
            Vec2::new(44.0, height),
        );
        let gear_resp = ui.allocate_rect(gear_rect, egui::Sense::click());
        if gear_resp.hovered() {
            ui.painter()
                .rect_filled(gear_rect, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(255, 255, 255, 25));
        }
        if gear_resp.clicked() {
            self.show_settings = true;
        }
        ui.painter().text(
            gear_rect.center(),
            egui::Align2::CENTER_CENTER,
            "⚙",
            egui::FontId::proportional(16.0),
            TEXT_DIM,
        );

        // Close button
        let close_rect = egui::Rect::from_min_size(
            rect.right_top() + Vec2::new(-44.0, 0.0),
            Vec2::new(44.0, height),
        );
        let close_resp = ui.allocate_rect(close_rect, egui::Sense::click());
        let close_hover = close_resp.hovered();
        if close_hover {
            ui.painter()
                .rect_filled(close_rect, CornerRadius::ZERO, Color32::from_rgb(225, 29, 72));
        }
        if close_resp.clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ui.painter().text(
            close_rect.center(),
            egui::Align2::CENTER_CENTER,
            "✕",
            egui::FontId::proportional(14.0),
            if close_hover { Color32::WHITE } else { TEXT_DIM },
        );

        // Advance past titlebar
        ui.allocate_space(Vec2::new(ui.available_width(), height));
    }

    fn hardware_strip(&mut self, ui: &mut egui::Ui) {
        let mem_gb = self.hw.available_memory as f64 / (1024.0 * 1024.0 * 1024.0);
        let cpu_pct = self.hw.cpu_usage;

        Frame::NONE
            .fill(SURFACE)
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("🖥").size(14.0));
                    ui.label(
                        egui::RichText::new(format!("{}核", self.hw.cpu_cores))
                            .color(TEXT_PRIMARY)
                            .size(13.0),
                    );
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!("CPU {:.0}%", cpu_pct))
                            .color(if cpu_pct > 70.0 { PINK } else { CYAN })
                            .size(13.0),
                    );
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!("{:.1}GB 可用", mem_gb))
                            .color(TEXT_PRIMARY)
                            .size(13.0),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (tier_label, tier_color) = match self.tier {
                            TierPreference::Auto => ("自动", TEXT_DIM),
                            TierPreference::Fast => ("极速", CYAN),
                            TierPreference::Normal => ("正常", TEXT_PRIMARY),
                            TierPreference::Extreme => ("极限", PURPLE),
                        };
                        ui.label(
                            egui::RichText::new(format!("档位: {}", tier_label))
                                .color(tier_color)
                                .size(12.0),
                        );
                    });
                });
            });
    }

    fn drop_zone(&mut self, ui: &mut egui::Ui) {
        let desired_size = Vec2::new(ui.available_width(), 180.0);
        let (rect, _resp) = ui.allocate_exact_size(desired_size, egui::Sense::hover());

        let border_color = if self.drop_hover { PURPLE } else { Color32::from_rgba_unmultiplied(255, 255, 255, 25) };
        let fill = if self.drop_hover {
            Color32::from_rgba_unmultiplied(168, 85, 247, 20)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 5)
        };

        // Pulsing animation on hover
        let dash_phase = if self.drop_hover {
            (self.anim_t * 60.0) as f32 % 20.0
        } else {
            0.0
        };

        ui.painter().rect_filled(rect, CornerRadius::same(16), fill);
        // Dashed border via manual segments
        let dash_len = 8.0;
        let gap = 6.0;
        let total = dash_len + gap;
        let mut pos = dash_phase;
        while pos < rect.width() * 2.0 + rect.height() * 2.0 {
            let p0 = point_on_rect_perimeter(&rect, pos);
            let p1 = point_on_rect_perimeter(&rect, (pos + dash_len).min(rect.width() * 2.0 + rect.height() * 2.0));
            ui.painter().line_segment([p0, p1], Stroke::new(2.0, border_color));
            pos += total;
        }

        // Icon + text
        ui.painter().text(
            rect.center() - Vec2::new(0.0, 20.0),
            egui::Align2::CENTER_CENTER,
            "📂",
            egui::FontId::proportional(36.0),
            Color32::WHITE,
        );
        ui.painter().text(
            rect.center() + Vec2::new(0.0, 18.0),
            egui::Align2::CENTER_CENTER,
            if self.drop_hover { "松开放下！" } else { "拖文件或文件夹到此处" },
            egui::FontId::proportional(15.0),
            if self.drop_hover { PURPLE } else { TEXT_DIM },
        );

        // File picker buttons below
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("📁 选择文件夹").clicked() {
                    if let Some(path) = rfd::FileDialog::new().pick_folder() {
                        self.analyze(path);
                    }
                }
                if ui.button("📄 选择文件").clicked() {
                    if let Some(path) = rfd::FileDialog::new().pick_file() {
                        self.analyze(path);
                    }
                }
            });
        });
    }

    fn file_info_card(&mut self, ui: &mut egui::Ui, path: &PathBuf) {
        Frame::NONE
            .fill(SURFACE)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!("📎 {}", path.display()))
                        .color(TEXT_PRIMARY)
                        .size(13.0),
                );
                ui.add_space(6.0);
                ui.label(egui::RichText::new(&self.status).color(TEXT_DIM).size(12.0));
            });
    }

    fn action_buttons(&mut self, ui: &mut egui::Ui, _tier: TierPreference, _format: ArchiveFormat) {
        ui.horizontal(|ui| {
            let compress_btn = egui::Button::new(
                egui::RichText::new("⚡ 智能压缩")
                    .size(15.0)
                    .color(Color32::WHITE),
            )
            .fill(PURPLE)
            .min_size(Vec2::new(200.0, 40.0))
            .corner_radius(CornerRadius::same(10));

            if ui.add(compress_btn).clicked() {
                self.start_compress();
            }

            // Quick tier toggle
            ui.menu_button("⚙ 选项", |ui| {
                ui.radio_value(&mut self.tier, TierPreference::Auto, "自动（智能检测）");
                ui.radio_value(&mut self.tier, TierPreference::Fast, "极速");
                ui.radio_value(&mut self.tier, TierPreference::Normal, "正常");
                ui.radio_value(&mut self.tier, TierPreference::Extreme, "极限");
                ui.separator();
                ui.radio_value(&mut self.format, ArchiveFormat::Zstd, "tar.zst (推荐)");
                ui.radio_value(&mut self.format, ArchiveFormat::SevenZ, ".7z");
                ui.radio_value(&mut self.format, ArchiveFormat::Zip, ".zip");
                ui.radio_value(&mut self.format, ArchiveFormat::TarGz, ".tar.gz");
                ui.radio_value(&mut self.format, ArchiveFormat::TarXz, ".tar.xz");
            });
        });
    }

    fn progress_section(&mut self, ui: &mut egui::Ui, pct: f32) {
        Frame::NONE
            .fill(SURFACE)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!("压缩中... {:.0}%", pct))
                        .color(TEXT_PRIMARY)
                        .size(14.0),
                );
                ui.add_space(8.0);

                // Animated progress bar with gradient
                let bar_resp = ui.allocate_space(Vec2::new(ui.available_width(), 8.0));
                let bar_rect = bar_resp.1; // (Id, Rect) tuple from allocate_space

                // Background
                ui.painter().rect_filled(
                    bar_rect,
                    CornerRadius::same(4),
                    Color32::from_rgba_unmultiplied(255, 255, 255, 13),
                );
                // Fill
                let fill_w = bar_rect.width() * (pct / 100.0).clamp(0.0, 1.0);
                if fill_w > 0.0 {
                    let fill_rect = egui::Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height()));
                    // Gradient: purple → cyan
                    let t = pct / 100.0;
                    let color = Color32::from_rgb(
                        (168.0 + (6.0 - 168.0) * t) as u8,
                        (85.0 + (182.0 - 85.0) * t) as u8,
                        (247.0 + (212.0 - 247.0) * t) as u8,
                    );
                    ui.painter()
                        .rect_filled(fill_rect, CornerRadius::same(4), color);

                    // Glow particles on the leading edge
                    let edge = bar_rect.min + Vec2::new(fill_w, bar_rect.height() / 2.0);
                    let particle_count = 4;
                    for i in 0..particle_count {
                        let angle = self.anim_t * 3.0 + i as f64 * std::f64::consts::TAU / particle_count as f64;
                        let dist = 6.0 + (self.anim_t * 2.0).sin() as f32 * 4.0;
                        let particle_pos = edge + Vec2::new(angle.cos() as f32 * dist, angle.sin() as f32 * dist);
                        ui.painter().circle_filled(
                            particle_pos,
                            2.5,
                            Color32::from_rgba_unmultiplied(168, 85, 247, 160),
                        );
                    }
                }

                ui.add_space(8.0);
                if ui.button("✕ 取消压缩").clicked() {
                    if let Some(ref job) = self.job {
                        job.cancel.cancel();
                    }
                }
            });
    }

    fn result_card(&mut self, ui: &mut egui::Ui, result: &str) {
        Frame::NONE
            .fill(SURFACE)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new("✨ 完成!").size(18.0).color(CYAN));
                });
                ui.add_space(8.0);
                ui.label(egui::RichText::new(result).color(TEXT_PRIMARY).size(13.0));
                ui.add_space(12.0);
                if ui
                    .button(egui::RichText::new("🔄 再来一个").color(Color32::WHITE))
                    .clicked()
                {
                    self.reset();
                }
            });
    }

    fn settings_modal(&mut self, ctx: egui::Context) {
        egui::Window::new("设置")
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .collapsible(false)
            .resizable(false)
            .show(&ctx, |ui| {
                ui.label("默认压缩档位");
                ui.radio_value(&mut self.tier, TierPreference::Auto, "自动");
                ui.radio_value(&mut self.tier, TierPreference::Fast, "极速");
                ui.radio_value(&mut self.tier, TierPreference::Normal, "正常");
                ui.radio_value(&mut self.tier, TierPreference::Extreme, "极限");
                ui.separator();
                ui.label("默认格式");
                ui.radio_value(&mut self.format, ArchiveFormat::Zstd, ".tar.zst (ZSTD)");
                ui.radio_value(&mut self.format, ArchiveFormat::SevenZ, ".7z");
                ui.radio_value(&mut self.format, ArchiveFormat::Zip, ".zip");
                ui.radio_value(&mut self.format, ArchiveFormat::TarGz, ".tar.gz");
                ui.add_space(12.0);
                if ui.button("关闭").clicked() {
                    self.show_settings = false;
                }
            });
    }

    // ── Logic ──

    fn analyze(&mut self, path: PathBuf) {
        match analyze_path(&path) {
            Ok(analysis) => {
                let strategy = determine_compression_strategy(&analysis, &self.hw, self.tier);
                self.status = format!(
                    "{}  ·  {} 个文件  ·  策略 {:?} ({}线程, zstd-{})",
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

        // Clone everything needed before spawning the thread
        let source = source.clone();
        let analysis = analyze_path(&source).expect("analyze in start_compress");
        let strategy = determine_compression_strategy(&analysis, &self.hw, self.tier);
        let format = self.format;
        let output =
            resolve_output_path(&source, None, true, Some(format)).expect("output path");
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
                    format,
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

// ── Helper: walk rectangle perimeter ──
fn point_on_rect_perimeter(rect: &egui::Rect, dist: f32) -> egui::Pos2 {
    let w = rect.width();
    let h = rect.height();
    let mut d = dist;
    // Top edge
    if d < w {
        return rect.left_top() + Vec2::new(d, 0.0);
    }
    d -= w;
    // Right edge
    if d < h {
        return rect.right_top() + Vec2::new(0.0, d);
    }
    d -= h;
    // Bottom edge (right to left)
    if d < w {
        return rect.right_bottom() + Vec2::new(-d, 0.0);
    }
    d -= w;
    // Left edge (bottom to top)
    if d < h {
        return rect.left_bottom() + Vec2::new(0.0, -d);
    }
    rect.left_top()
}
