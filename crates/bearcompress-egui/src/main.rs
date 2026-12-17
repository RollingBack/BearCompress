//! BearCompress egui — lightweight native compression tool
//!
//! Dark neon theme, hardware-aware strategy, animated progress.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod glass;
mod i18n;
mod ipc;
mod tray;

#[cfg(windows)]
mod win_registry;

use config::AppConfig;
use i18n::{format_error, format_message, strategy_text, Language};

use bearcompress_core::{
    analyze_path, archive_supports_password, collect_entries_filtered, compress, decompress,
    detect_archive_encryption, detect_archive_type, determine_compression_strategy,
    determine_decompression_strategy, format_size, generate_strategy_report, get_hardware_info,
    resolve_output_path,     ArchiveCrypto, ArchiveFormat, CancelToken, CompressRequest, CompressionTier,
    DecompressRequest, FileAnalysis, FnProgress, HardwareInfo, I18nMessage, Progress,
    StrategyReport, TierPreference,
};
use glass::{Theme, ThemeColors};

use eframe::egui::{
    self, Color32, CornerRadius, FontDefinitions, FontFamily, Frame, Stroke, Vec2,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Instant;

// Theme-derived colors are accessed via `self.tc()` — no module-level constants needed.
fn fill_available_width(ui: &mut egui::Ui) {
    ui.set_width(ui.available_width());
}

// ── Embedded fonts (Noto family for CJK + SEA scripts + Mongolian + Emoji) ──
static FONT_NOTO_SANS: &[u8] = include_bytes!("../fonts/NotoSans-Regular.ttf");
static FONT_NOTO_THAI: &[u8] = include_bytes!("../fonts/NotoSansThai-Regular.ttf");
static FONT_NOTO_LAO: &[u8] = include_bytes!("../fonts/NotoSansLao-Regular.ttf");
static FONT_NOTO_SC: &[u8] = include_bytes!("../fonts/NotoSansSC-Regular.ttf");
static FONT_NOTO_JP: &[u8] = include_bytes!("../fonts/NotoSansJP-Regular.ttf");
static FONT_NOTO_KR: &[u8] = include_bytes!("../fonts/NotoSansKR-Regular.ttf");
static FONT_NOTO_MONGOLIAN: &[u8] = include_bytes!("../fonts/NotoSansMongolian-Regular.ttf");
static FONT_NOTO_EMOJI: &[u8] = include_bytes!("../fonts/NotoEmoji-Regular.ttf");

fn main() -> Result<(), eframe::Error> {
    #[cfg(windows)]
    if std::env::args().any(|a| a == "--unregister-shell") {
        match win_registry::unregister_shell_integration() {
            Ok(()) => return Ok(()),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }

    let ipc::InstanceRole::Primary(path_rx) = ipc::init();
    let app_config = config::load();
    let language = Language::from_code(&app_config.language);
    let tray = tray::TrayHandle::new(language);
    let startup_path = std::env::args().nth(1).map(PathBuf::from);

    eframe::run_native(
        "BearCompress",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([800.0, 720.0])
                .with_min_inner_size([420.0, 520.0])
                .with_decorations(false)
                .with_app_id("com.bearcompress.desktop"),
            ..Default::default()
        },
        Box::new(move |cc| {
            configure_fonts(&cc.egui_ctx);
            setup_theme(&cc.egui_ctx, Theme::from_str(&app_config.theme));
            Ok(Box::new(BearCompressApp::new(
                app_config,
                path_rx,
                tray,
                startup_path,
            )))
        }),
    )
}

fn setup_theme(ctx: &egui::Context, theme: Theme) {
    let tc = glass::theme_colors(theme);
    let mut style = (*ctx.global_style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(14.0, 8.0);
    // Start from egui's light/dark base so `dark_mode`, text options, and shadows stay in sync.
    style.visuals = match theme {
        Theme::Dark => egui::Visuals::dark(),
        Theme::Light => egui::Visuals::light(),
    };
    // Background fills
    style.visuals.panel_fill = tc.bg;
    style.visuals.window_fill = tc.surface_card;
    style.visuals.extreme_bg_color = tc.surface_card;
    style.visuals.window_corner_radius = CornerRadius::same(16);
    style.visuals.window_stroke = Stroke::new(1.0_f32, tc.border);
    let apply_widget = |w: &mut egui::style::WidgetVisuals,
                            fill: Color32,
                            fg: Color32,
                            border: Color32,
                            radius: u8| {
        // Buttons and ComboBoxes paint `weak_bg_fill`, not `bg_fill`.
        w.weak_bg_fill = fill;
        w.bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0_f32, border);
        w.fg_stroke = Stroke::new(1.0_f32, fg);
        w.corner_radius = CornerRadius::same(radius);
    };
    // Non-interactive (labels, separators, frames)
    apply_widget(
        &mut style.visuals.widgets.noninteractive,
        tc.surface_card,
        tc.text_secondary,
        tc.border_soft,
        8,
    );
    // Inactive widgets (idle buttons, inputs, combo boxes)
    apply_widget(
        &mut style.visuals.widgets.inactive,
        tc.widget_inactive,
        tc.text_primary,
        tc.border_soft,
        8,
    );
    // Hovered widgets
    apply_widget(
        &mut style.visuals.widgets.hovered,
        tc.widget_hovered,
        tc.text_primary,
        tc.border,
        8,
    );
    // Active / pressed buttons — white text on the purple accent
    apply_widget(
        &mut style.visuals.widgets.active,
        tc.purple,
        Color32::WHITE,
        tc.purple,
        8,
    );
    // Open (combo box popup trigger, etc.)
    apply_widget(
        &mut style.visuals.widgets.open,
        tc.widget_hovered,
        tc.text_primary,
        tc.border,
        8,
    );
    // Selection
    style.visuals.selection.bg_fill = tc.selection_bg;
    style.visuals.selection.stroke = Stroke::new(1.0_f32, tc.purple);
    // Hyperlinks & faint text follow the theme
    style.visuals.hyperlink_color = tc.purple;
    style.visuals.faint_bg_color = tc.surface_card;
    ctx.set_global_style(style);
}

/// Latin digits and punctuation use NotoSans first to avoid wide CJK digit spacing.
fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    fonts
        .font_data
        .insert("NotoSans".to_owned(), Arc::new(egui::FontData::from_static(FONT_NOTO_SANS)));
    fonts.font_data.insert(
        "NotoThai".to_owned(),
        Arc::new(egui::FontData::from_static(FONT_NOTO_THAI)),
    );
    fonts
        .font_data
        .insert("NotoLao".to_owned(), Arc::new(egui::FontData::from_static(FONT_NOTO_LAO)));
    fonts
        .font_data
        .insert("NotoSC".to_owned(), Arc::new(egui::FontData::from_static(FONT_NOTO_SC)));
    fonts
        .font_data
        .insert("NotoJP".to_owned(), Arc::new(egui::FontData::from_static(FONT_NOTO_JP)));
    fonts
        .font_data
        .insert("NotoKR".to_owned(), Arc::new(egui::FontData::from_static(FONT_NOTO_KR)));
    fonts.font_data.insert(
        "NotoMongolian".to_owned(),
        Arc::new(egui::FontData::from_static(FONT_NOTO_MONGOLIAN)),
    );
    fonts.font_data.insert(
        "NotoEmoji".to_owned(),
        Arc::new(egui::FontData::from_static(FONT_NOTO_EMOJI)),
    );

    let font_stack = vec![
        "NotoSans".to_owned(),
        "NotoThai".to_owned(),
        "NotoLao".to_owned(),
        "NotoSC".to_owned(),
        "NotoJP".to_owned(),
        "NotoKR".to_owned(),
        "NotoMongolian".to_owned(),
        "NotoEmoji".to_owned(),
    ];

    fonts
        .families
        .insert(FontFamily::Proportional, font_stack.clone());
    fonts.families.insert(FontFamily::Monospace, font_stack);

    ctx.set_fonts(fonts);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OperationKind {
    Compress,
    Decompress,
}

struct OperationJob {
    kind: OperationKind,
    rage: bool,
    cancel: CancelToken,
    progress_rx: mpsc::Receiver<Progress>,
    handle: Option<std::thread::JoinHandle<Result<(I18nMessage, PathBuf), I18nMessage>>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CryptoModalAction {
    Compress,
    Decompress,
}

#[derive(Clone)]
struct FileState {
    path: PathBuf,
    analysis: FileAnalysis,
    is_archive: bool,
    is_encrypted: bool,
    supports_password: bool,
    archive_type: Option<String>,
    strategy_report: StrategyReport,
}

struct BearCompressApp {
    file: Option<FileState>,
    pending_path: Option<PathBuf>,
    path_rx: mpsc::Receiver<PathBuf>,
    tray: Option<tray::TrayHandle>,

    language: Language,
    theme: Theme,
    colors: ThemeColors,
    error: Option<String>,
    result: Option<String>,
    last_output_path: Option<PathBuf>,

    job: Option<OperationJob>,
    paused: bool,
    progress_pct: f32,
    progress_indeterminate: bool,
    progress_message: String,

    tier: TierPreference,
    format: ArchiveFormat,

    hw: HardwareInfo,
    hw_last_update: Instant,

    show_settings: bool,
    settings_lang_backup: Option<Language>,
    settings_notice: String,
    drop_hover: bool,
    anim_t: f64,
    logo_texture: Option<egui::TextureHandle>,
    logo_rage: bool,

    crypto_enable: bool,
    crypto_password: String,
    crypto_key_file: Option<PathBuf>,
    encrypt_header: bool,
    show_crypto_modal: bool,
    crypto_modal_action: CryptoModalAction,
    crypto_modal_password: String,
    crypto_modal_key_file: Option<PathBuf>,
    /// Exclude system junk when compressing.
    exclude_junk: bool,
}

impl BearCompressApp {
    fn new(
        cfg: AppConfig,
        path_rx: mpsc::Receiver<PathBuf>,
        tray: Option<tray::TrayHandle>,
        pending_path: Option<PathBuf>,
    ) -> Self {
        Self {
            file: None,
            pending_path,
            path_rx,
            tray,
            language: Language::from_code(&cfg.language),
            theme: Theme::from_str(&cfg.theme),
            colors: glass::theme_colors(Theme::from_str(&cfg.theme)),
            error: None,
            result: None,
            last_output_path: None,
            job: None,
            paused: false,
            progress_pct: 0.0,
            progress_indeterminate: false,
            progress_message: String::new(),
            tier: TierPreference::from_str(&cfg.tier),
            format: ArchiveFormat::from_str(&cfg.format).unwrap_or(ArchiveFormat::Zstd),
            hw: get_hardware_info(),
            hw_last_update: Instant::now(),
            show_settings: false,
            settings_lang_backup: None,
            settings_notice: String::new(),
            drop_hover: false,
            anim_t: 0.0,
            logo_texture: None,
            logo_rage: false,
            crypto_enable: false,
            crypto_password: String::new(),
            crypto_key_file: None,
            encrypt_header: false,
            show_crypto_modal: false,
            crypto_modal_action: CryptoModalAction::Decompress,
            crypto_modal_password: String::new(),
            crypto_modal_key_file: None,
            exclude_junk: cfg.exclude_junk,
        }
    }

    fn current_crypto(&self) -> ArchiveCrypto {
        ArchiveCrypto {
            password: if self.crypto_password.is_empty() {
                None
            } else {
                Some(self.crypto_password.clone())
            },
            key_file: self.crypto_key_file.clone(),
            encrypt_header: self.encrypt_header,
        }
    }

    fn encryption_format_ok(&self) -> bool {
        matches!(self.format, ArchiveFormat::Zip | ArchiveFormat::SevenZ)
    }

    fn crypto_from_modal(&self) -> ArchiveCrypto {
        ArchiveCrypto {
            password: if self.crypto_modal_password.is_empty() {
                None
            } else {
                Some(self.crypto_modal_password.clone())
            },
            key_file: self.crypto_modal_key_file.clone(),
            encrypt_header: self.encrypt_header,
        }
    }

    fn open_crypto_modal(&mut self, action: CryptoModalAction) {
        self.crypto_modal_action = action;
        self.crypto_modal_password = self.crypto_password.clone();
        self.crypto_modal_key_file = self.crypto_key_file.clone();
        self.show_crypto_modal = true;
    }

    fn apply_crypto_modal(&mut self) {
        self.crypto_password = self.crypto_modal_password.clone();
        self.crypto_key_file = self.crypto_modal_key_file.clone();
        if self.crypto_modal_action == CryptoModalAction::Compress {
            self.crypto_enable = self.crypto_from_modal().is_enabled();
        }
    }

    fn uses_rage_branding(&self) -> bool {
        if matches!(self.tier, TierPreference::Extreme) {
            return true;
        }
        self.job
            .as_ref()
            .is_some_and(|j| j.kind == OperationKind::Compress && j.rage)
    }

    fn sync_branding(&mut self, ctx: &egui::Context) {
        let rage = self.uses_rage_branding();
        if self.logo_texture.is_none() || self.logo_rage != rage {
            self.logo_texture = Some(glass::load_logo_texture(ctx, rage));
            self.logo_rage = rage;
            glass::set_viewport_icon(ctx, rage);
            if let Some(ref mut tray) = self.tray {
                tray.set_rage_icon(rage);
            }
        }
    }

    fn ensure_logo_texture(&mut self, ctx: &egui::Context) {
        self.sync_branding(ctx);
    }

    fn t(&self, key: &str) -> String {
        i18n::t(self.language, key, &[])
    }

    fn save_config(&self) {
        config::save(&AppConfig {
            language: self.language.code().to_string(),
            theme: self.theme.code().to_string(),
            tier: match self.tier {
                TierPreference::Auto => "auto",
                TierPreference::Fast => "fast",
                TierPreference::Normal => "normal",
                TierPreference::Extreme => "extreme",
            }
            .to_string(),
            format: match self.format {
                ArchiveFormat::Zstd => "zst",
                ArchiveFormat::SevenZ => "7z",
                ArchiveFormat::Zip => "zip",
                ArchiveFormat::TarGz => "tar.gz",
                ArchiveFormat::TarXz => "tar.xz",
                ArchiveFormat::Tar => "tar",
                ArchiveFormat::Bzip2 => "bz2",
            }
            .to_string(),
            exclude_junk: self.exclude_junk,
        });
    }

    fn show_window(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        if let Some(ref tray) = self.tray {
            tray.set_tooltip(&self.t("tray.tooltip"));
        }
    }

    fn hide_to_tray(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        if let Some(ref tray) = self.tray {
            tray.set_tooltip(&self.t("tray.busy"));
        }
    }

    fn request_close(&self, ctx: &egui::Context) {
        if self.job.is_some() {
            self.hide_to_tray(ctx);
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn poll_ipc_and_tray(&mut self, ctx: &egui::Context) {
        while let Ok(path) = self.path_rx.try_recv() {
            if path.as_os_str().is_empty() {
                self.show_window(ctx);
            } else {
                self.analyze(path);
                self.show_window(ctx);
            }
        }

        if let Some(ref tray) = self.tray {
            match tray.poll() {
                Some(tray::TrayAction::Show) => self.show_window(ctx),
                Some(tray::TrayAction::Quit) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                None => {}
            }
        }

        if ctx.input(|i| i.viewport().close_requested()) {
            if self.job.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.hide_to_tray(ctx);
            }
        }
    }
}

impl eframe::App for BearCompressApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let c = self.colors.bg;
        [
            c.r() as f32 / 255.0,
            c.g() as f32 / 255.0,
            c.b() as f32 / 255.0,
            1.0,
        ]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.anim_t += ui.input(|i| i.unstable_dt) as f64;
        self.poll_job();
        self.poll_ipc_and_tray(&ctx);

        if let Some(path) = self.pending_path.take() {
            self.analyze(path);
        }

        let busy = self.job.is_some();

        if self.hw_last_update.elapsed().as_secs_f64() > if busy { 5.0 } else { 2.0 } {
            self.hw = get_hardware_info();
            self.hw_last_update = Instant::now();
        }

        if !busy {
            ctx.input(|i| {
                self.drop_hover = !i.raw.hovered_files.is_empty();
                if let Some(dropped) = i.raw.dropped_files.first() {
                    let p = dropped.path();
                    if !p.as_os_str().is_empty() {
                        self.analyze(p.to_path_buf());
                    }
                }
            });
        }

        let screen = ctx.content_rect();
        ui.painter()
            .rect_filled(screen, CornerRadius::ZERO, self.colors.bg);

        self.titlebar(ui);

        Frame::NONE
            .inner_margin(egui::Margin::symmetric(24, 8))
            .show(ui, |ui| {
                self.ensure_logo_texture(&ctx);
                ui.vertical_centered(|ui| {
                    let logo_size = 72.0;
                    let (logo_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(logo_size), egui::Sense::hover());
                    if let Some(tex) = &self.logo_texture {
                        ui.painter().image(
                            tex.id(),
                            logo_rect,
                            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("BearCompress")
                            .size(26.0)
                            .strong()
                            .color(self.tc().text_primary),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new(self.t("app.subtitle"))
                            .color(self.tc().text_secondary)
                            .size(12.0),
                    );
                });

                ui.add_space(12.0);
                self.hardware_strip(ui);
                ui.add_space(8.0);

                if let Some(file) = self.file.clone() {
                    if busy {
                        ui.add_space(12.0);
                        let pct = self.progress_pct;
                        let msg = self.progress_message.clone();
                        let indeterminate = self.progress_indeterminate;
                        self.progress_section(ui, pct, &msg, indeterminate);
                    } else if self.result.is_some() {
                        let result = self.result.clone().unwrap();
                        ui.add_space(12.0);
                        self.result_card(ui, &result, self.error.is_some());
                    } else {
                        let remaining_h = ui.available_height().max(120.0);
                        egui::ScrollArea::vertical()
                            .id_salt("file_workflow_scroll")
                            .auto_shrink([false; 2])
                            .max_height(remaining_h)
                            .show(ui, |ui| {
                                fill_available_width(ui);
                                self.file_workflow(ui, &file);
                            });
                    }
                } else if let Some(err) = self.error.clone() {
                    ui.add_space(12.0);
                    self.error_card(ui, &err);
                    ui.add_space(12.0);
                    if ui.button(self.t("btn.back")).clicked() {
                        self.error = None;
                    }
                } else {
                    ui.add_space(20.0);
                    self.drop_zone(ui);
                }

                ui.add_space(16.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(self.t("app.footer"))
                            .color(self.tc().text_secondary)
                            .size(11.0),
                    );
                });
            });

        if self.show_settings {
            self.settings_modal(ctx.clone());
        }

        if self.show_crypto_modal {
            self.crypto_modal(ctx.clone());
        }

        if busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
}

impl BearCompressApp {
    fn tc(&self) -> ThemeColors {
        self.colors
    }

    fn poll_job(&mut self) {
        if let Some(ref job) = self.job {
            while let Ok(p) = job.progress_rx.try_recv() {
                self.progress_pct = p.percentage;
                self.progress_indeterminate = p.is_indeterminate;
                if !p.message.key.is_empty() {
                    self.progress_message = format_message(self.language, &p.message);
                }
            }
        } else {
            self.progress_pct = 0.0;
            self.progress_indeterminate = false;
            self.progress_message.clear();
        }

        if let Some(ref job) = self.job {
            if let Some(ref handle) = job.handle {
                if handle.is_finished() {
                    let mut job = self.job.take().unwrap();
                    let handle = job.handle.take().unwrap();
                    self.paused = false;
                    match handle.join() {
                        Ok(Ok((msg, output))) => {
                            self.error = None;
                            self.result = Some(format_message(self.language, &msg));
                            self.last_output_path = Some(output);
                        }
                        Ok(Err(msg)) => {
                            let formatted = format_message(self.language, &msg);
                            if msg.key == "error.password_required"
                                || msg.key == "error.password_wrong"
                            {
                                self.crypto_modal_action = CryptoModalAction::Decompress;
                                self.crypto_modal_password = self.crypto_password.clone();
                                self.crypto_modal_key_file = self.crypto_key_file.clone();
                                self.show_crypto_modal = true;
                                self.error = Some(formatted);
                                self.result = None;
                            } else {
                                self.error = Some(formatted.clone());
                                self.result = Some(formatted);
                            }
                            self.last_output_path = None;
                        }
                        Err(panic_payload) => {
                            let msg = if let Some(s) = panic_payload.downcast_ref::<String>() {
                                s.clone()
                            } else if let Some(s) = panic_payload.downcast_ref::<&str>() {
                                s.to_string()
                            } else {
                                "Worker thread panicked".to_string()
                            };
                            self.error = Some(format_message(
                                self.language,
                                &I18nMessage::with_params(
                                    "error.thread_panic",
                                    vec![msg],
                                ),
                            ));
                            self.result = Some(self.error.clone().unwrap());
                            self.last_output_path = None;
                        }
                    }
                }
            }
        }
    }

    fn reset(&mut self) {
        self.file = None;
        self.error = None;
        self.result = None;
        self.last_output_path = None;
        self.job = None;
        self.paused = false;
        self.progress_pct = 0.0;
        self.progress_indeterminate = false;
        self.progress_message.clear();
        self.crypto_enable = false;
        self.crypto_password.clear();
        self.crypto_key_file = None;
    }

    fn titlebar(&mut self, ui: &mut egui::Ui) {
        const HEIGHT: f32 = 32.0;
        const BTN_W: f32 = 44.0;

        let full_width = ui.available_width();
        let pos = ui.next_widget_position();
        let bar_rect = egui::Rect::from_min_size(pos, Vec2::new(full_width, HEIGHT));

        ui.painter().rect_filled(
            bar_rect,
            CornerRadius::ZERO,
            self.colors.titlebar_bg,
        );
        ui.painter().hline(
            bar_rect.left()..=bar_rect.right(),
            bar_rect.bottom(),
            Stroke::new(1.0_f32, glass::BORDER),
        );

        ui.painter().text(
            bar_rect.left_center() + Vec2::new(16.0, 0.0),
            egui::Align2::LEFT_CENTER,
            "BearCompress",
            egui::FontId::proportional(12.0),
            self.tc().text_secondary,
        );

        let close_rect = egui::Rect::from_min_size(
            bar_rect.right_top() - Vec2::new(BTN_W, 0.0),
            Vec2::new(BTN_W, HEIGHT),
        );
        let min_rect = egui::Rect::from_min_size(
            close_rect.left_top() - Vec2::new(BTN_W, 0.0),
            Vec2::new(BTN_W, HEIGHT),
        );
        let gear_rect = egui::Rect::from_min_size(
            min_rect.left_top() - Vec2::new(BTN_W, 0.0),
            Vec2::new(BTN_W, HEIGHT),
        );

        let drag_rect = egui::Rect::from_min_size(
            bar_rect.left_top(),
            Vec2::new(gear_rect.left() - bar_rect.left(), HEIGHT),
        );
        let drag_resp = ui.allocate_rect(drag_rect, egui::Sense::drag());
        if drag_resp.drag_started()
            || (drag_resp.hovered() && ui.input(|i| i.pointer.primary_pressed()))
        {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        let gear_resp = ui.allocate_rect(gear_rect, egui::Sense::click());
        if gear_resp.hovered() {
            ui.painter().rect_filled(
                gear_rect,
                CornerRadius::ZERO,
                self.tc().titlebar_hover,
            );
        }
        if gear_resp.clicked() {
            self.show_settings = true;
        }

        let min_resp = ui.allocate_rect(min_rect, egui::Sense::click());
        if min_resp.hovered() {
            ui.painter().rect_filled(
                min_rect,
                CornerRadius::ZERO,
                self.tc().titlebar_hover,
            );
        }
        if min_resp.clicked() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }

        let close_resp = ui.allocate_rect(close_rect, egui::Sense::click());
        let close_hover = close_resp.hovered();
        if close_hover {
            ui.painter()
                .rect_filled(close_rect, CornerRadius::ZERO, Color32::from_rgb(225, 29, 72));
        }
        if close_resp.clicked() {
            self.request_close(ui.ctx());
        }

        ui.painter().text(
            gear_rect.center(),
            egui::Align2::CENTER_CENTER,
            "⚙",
            egui::FontId::proportional(16.0),
            self.tc().text_secondary,
        );
        ui.painter().text(
            min_rect.center(),
            egui::Align2::CENTER_CENTER,
            "—",
            egui::FontId::proportional(14.0),
            self.tc().text_secondary,
        );
        ui.painter().text(
            close_rect.center(),
            egui::Align2::CENTER_CENTER,
            "×",
            egui::FontId::proportional(14.0),
            if close_hover {
                Color32::WHITE
            } else {
                self.tc().text_secondary
            },
        );

        ui.allocate_space(Vec2::new(full_width, HEIGHT));
    }

    fn hardware_strip(&mut self, ui: &mut egui::Ui) {
        let mem_gb = self.hw.available_memory as f64 / (1024.0 * 1024.0 * 1024.0);
        let cpu_pct = self.hw.cpu_usage;
        let cores_label =
            i18n::t(self.language, "info.cpu_cores_logical", &[&self.hw.cpu_cores.to_string()]);

        glass::card_frame(self.theme, 12)
            .inner_margin(egui::Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(self.t("hw.strip_cpu"))
                            .size(13.0)
                            .color(self.tc().text_secondary),
                    );
                    ui.label(
                        egui::RichText::new(cores_label)
                            .color(self.tc().text_primary)
                            .size(13.0),
                    );
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!("{:.1}%", cpu_pct))
                            .color(if cpu_pct > 70.0 { self.tc().pink } else { self.tc().cyan })
                            .size(13.0),
                    );
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!("{:.2} GB", mem_gb))
                            .color(self.tc().text_primary)
                            .size(13.0),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let tier_label = match self.tier {
                            TierPreference::Auto => self.t("tier.auto"),
                            TierPreference::Fast => self.t("tier.fast"),
                            TierPreference::Normal => self.t("tier.normal"),
                            TierPreference::Extreme => self.t("tier.extreme"),
                        };
                        let tier_color = match self.tier {
                            TierPreference::Auto => self.tc().text_secondary,
                            TierPreference::Fast => self.tc().cyan,
                            TierPreference::Normal => self.tc().text_primary,
                            TierPreference::Extreme => self.tc().purple,
                        };
                        ui.label(
                            egui::RichText::new(format!(
                                "{}: {}",
                                self.t("info.tier_strip"),
                                tier_label
                            ))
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

        let border_color = if self.drop_hover {
            self.tc().purple
        } else {
            self.tc().border
        };
        let fill = if self.drop_hover {
            Color32::from_rgba_unmultiplied(168, 85, 247, 20)
        } else {
            self.tc().border_soft
        };
        ui.painter().rect_filled(rect, CornerRadius::same(16), fill);

        let dash_phase = if self.drop_hover {
            (self.anim_t * 60.0) as f32 % 20.0
        } else {
            0.0
        };
        let dash_len = 8.0;
        let gap = 6.0;
        let total = dash_len + gap;
        let mut pos = dash_phase;
        while pos < rect.width() * 2.0 + rect.height() * 2.0 {
            let p0 = point_on_rect_perimeter(&rect, pos);
            let p1 = point_on_rect_perimeter(
                &rect,
                (pos + dash_len).min(rect.width() * 2.0 + rect.height() * 2.0),
            );
            ui.painter().line_segment([p0, p1], Stroke::new(2.0_f32, border_color));
            pos += total;
        }

        ui.painter().text(
            rect.center() - Vec2::new(0.0, 20.0),
            egui::Align2::CENTER_CENTER,
            "📂",
            egui::FontId::proportional(36.0),
            Color32::WHITE,
        );
        let drop_text = if self.drop_hover {
            self.t("drop.text_hover")
        } else {
            self.t("drop.text")
        };
        ui.painter().text(
            rect.center() + Vec2::new(0.0, 18.0),
            egui::Align2::CENTER_CENTER,
            &drop_text,
            egui::FontId::proportional(15.0),
            if self.drop_hover { self.tc().purple } else { self.tc().text_secondary },
        );

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(self.t("btn.select_folder")).clicked() {
                    if let Some(path) = rfd::FileDialog::new().pick_folder() {
                        self.analyze(path);
                    }
                }
                if ui.button(self.t("btn.select_file")).clicked() {
                    if let Some(path) = rfd::FileDialog::new().pick_file() {
                        self.analyze(path);
                    }
                }
            });
        });
    }

    fn file_workflow(&mut self, ui: &mut egui::Ui, file: &FileState) {
        self.file_info_card(ui, file);
        if file.supports_password
            || file.is_encrypted
            || (!file.is_archive && self.encryption_format_ok())
        {
            ui.add_space(8.0);
            self.crypto_panel(ui, file);
        }
        if let Some(err) = self.error.clone() {
            ui.add_space(12.0);
            self.error_card(ui, &err);
        }
        if self.result.is_none() && self.error.is_none() {
            ui.add_space(12.0);
            self.action_buttons(ui, file);
        }
    }

    fn file_info_card(&mut self, ui: &mut egui::Ui, file: &FileState) {
        glass::card_frame(self.theme, 12)
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                fill_available_width(ui);
                ui.label(
                    egui::RichText::new(file.path.display().to_string())
                        .color(self.tc().text_primary)
                        .size(13.0),
                );
                ui.add_space(8.0);

                let chip = format_chip_label(self.format);
                let chip_resp = ui.add(
                    egui::Button::new(
                        egui::RichText::new(format!(
                            "{}: {}",
                            self.t("info.default_format_label"),
                            chip
                        ))
                        .size(12.0)
                        .color(self.tc().cyan),
                    )
                    .fill(Color32::from_rgba_unmultiplied(6, 182, 212, 25))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(6, 182, 212, 80)))
                    .corner_radius(CornerRadius::same(8)),
                );
                if chip_resp.clicked() {
                    self.show_settings = true;
                }

                ui.add_space(10.0);
                egui::Grid::new("file_info_grid")
                    .num_columns(2)
                    .spacing([24.0, 6.0])
                    .show(ui, |ui| {
                        info_cell(self, ui, &self.t("info.size"), &format_size(file.analysis.total_size));
                        info_cell(self,
                            ui,
                            &self.t("info.count"),
                            &file.analysis.file_count.to_string(),
                        );
                        let mut type_label = file_type_label(self.language, file);
                        if file.is_encrypted {
                            type_label = format!("{} · {}", type_label, self.t("info.encrypted"));
                        }
                        info_cell(self, ui, &self.t("info.type"), &type_label);
                        info_cell(self,
                            ui,
                            &self.t("info.cpu_cores"),
                            &i18n::t(
                                self.language,
                                "info.cpu_cores_logical",
                                &[&file.strategy_report.cpu_cores.to_string()],
                            ),
                        );
                        info_cell(self,
                            ui,
                            &self.t("info.cpu_usage"),
                            &format!("{:.1}%", file.strategy_report.cpu_usage),
                        );
                        info_cell(self,
                            ui,
                            &self.t("info.memory"),
                            &format!("{:.2} GB", file.strategy_report.available_memory_gb),
                        );
                    });

                ui.add_space(10.0);
                Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(168, 85, 247, 15))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(self.t("info.strategy"))
                                .color(self.tc().purple)
                                .size(12.0)
                                .strong(),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(strategy_text(self.language, &file.strategy_report))
                                .color(self.tc().text_primary)
                                .size(12.0),
                        );
                    });
            });
    }

    fn action_buttons(&mut self, ui: &mut egui::Ui, file: &FileState) {
        fill_available_width(ui);
        ui.horizontal_centered(|ui| {
            let compress_enabled = !file.is_archive;
            let decompress_enabled = file.is_archive;

            let compress_btn = egui::Button::new(
                egui::RichText::new(self.t("btn.compress"))
                    .size(15.0)
                    .color(if compress_enabled {
                        Color32::WHITE
                    } else {
                        self.tc().text_tertiary
                    }),
            )
            .fill(if compress_enabled {
                self.tc().purple
            } else {
                self.tc().surface_panel
            })
            .min_size(Vec2::new(160.0, 40.0))
            .corner_radius(CornerRadius::same(10));

            if ui
                .add_enabled(compress_enabled, compress_btn)
                .clicked()
            {
                if self.crypto_enable && !self.encryption_format_ok() {
                    self.error = Some(self.t("error.encryption_format_unsupported"));
                } else if self.crypto_enable && !self.current_crypto().is_enabled() {
                    self.open_crypto_modal(CryptoModalAction::Compress);
                } else {
                    self.start_compress();
                }
            }

            let decompress_btn = egui::Button::new(
                egui::RichText::new(self.t("btn.decompress"))
                    .size(15.0)
                    .color(if decompress_enabled {
                        Color32::WHITE
                    } else {
                        self.tc().text_tertiary
                    }),
            )
            .fill(if decompress_enabled {
                self.tc().purple
            } else {
                self.tc().surface_panel
            })
            .min_size(Vec2::new(160.0, 40.0))
            .corner_radius(CornerRadius::same(10));

            if ui
                .add_enabled(decompress_enabled, decompress_btn)
                .clicked()
            {
                if file.is_encrypted && !self.current_crypto().is_enabled() {
                    self.open_crypto_modal(CryptoModalAction::Decompress);
                } else {
                    self.start_decompress();
                }
            }

            let options_label = self.t("btn.options");
            let tier_auto = self.t("settings.menu_auto");
            let tier_fast = self.t("tier.fast");
            let tier_normal = self.t("tier.normal");
            let tier_extreme = self.t("tier.extreme");
            let fmt_zstd = i18n::format_label_short(self.language, ArchiveFormat::Zstd);
            let fmt_7z = i18n::format_label(self.language, ArchiveFormat::SevenZ);
            let fmt_zip = i18n::format_label(self.language, ArchiveFormat::Zip);
            let fmt_tgz = i18n::format_label(self.language, ArchiveFormat::TarGz);
            let fmt_txz = i18n::format_label(self.language, ArchiveFormat::TarXz);

            ui.menu_button(options_label, |ui| {
                ui.radio_value(&mut self.tier, TierPreference::Auto, tier_auto);
                ui.radio_value(&mut self.tier, TierPreference::Fast, tier_fast);
                ui.radio_value(&mut self.tier, TierPreference::Normal, tier_normal);
                ui.radio_value(&mut self.tier, TierPreference::Extreme, tier_extreme);
                ui.separator();
                ui.radio_value(&mut self.format, ArchiveFormat::Zstd, fmt_zstd);
                ui.radio_value(&mut self.format, ArchiveFormat::SevenZ, fmt_7z);
                ui.radio_value(&mut self.format, ArchiveFormat::Zip, fmt_zip);
                ui.radio_value(&mut self.format, ArchiveFormat::TarGz, fmt_tgz);
                ui.radio_value(&mut self.format, ArchiveFormat::TarXz, fmt_txz);
            });
        });
    }

    fn progress_section(&mut self, ui: &mut egui::Ui, pct: f32, message: &str, indeterminate: bool) {
        let paused = self.paused;
        let kind = self
            .job
            .as_ref()
            .map(|j| j.kind)
            .unwrap_or(OperationKind::Compress);

        glass::card_frame(self.theme, 12)
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                let title = match (kind, paused) {
                    (OperationKind::Decompress, true) => self.t("status.paused_decompress"),
                    (OperationKind::Decompress, false) => self.t("status.decompressing"),
                    (_, true) => self.t("status.paused_compress"),
                    (_, false) => self.t("status.compressing"),
                };
                ui.label(
                    egui::RichText::new(if indeterminate {
                        format!("{} …", title)
                    } else {
                        format!("{} {:.0}%", title, pct)
                    })
                        .color(if paused { self.tc().cyan } else { self.tc().text_primary })
                        .size(14.0),
                );
                if !message.is_empty() {
                    ui.label(egui::RichText::new(message).color(self.tc().text_secondary).size(12.0));
                }
                ui.add_space(8.0);

                let bar_resp = ui.allocate_space(Vec2::new(ui.available_width(), 8.0));
                let bar_rect = bar_resp.1;

                ui.painter().rect_filled(
                    bar_rect,
                    CornerRadius::same(4),
                    Color32::from_rgba_unmultiplied(255, 255, 255, 13),
                );
                let fill_w = if indeterminate {
                    let pulse = 0.35 + 0.25 * (self.anim_t * 2.0).sin() as f32;
                    bar_rect.width() * pulse
                } else {
                    bar_rect.width() * (pct / 100.0).clamp(0.0, 1.0)
                };
                if fill_w > 0.0 {
                    let fill_rect =
                        egui::Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height()));
                    let t = pct / 100.0;
                    let color = if paused {
                        self.tc().cyan
                    } else {
                        Color32::from_rgb(
                            (168.0 + (6.0 - 168.0) * t) as u8,
                            (85.0 + (182.0 - 85.0) * t) as u8,
                            (247.0 + (212.0 - 247.0) * t) as u8,
                        )
                    };
                    ui.painter()
                        .rect_filled(fill_rect, CornerRadius::same(4), color);

                    if !paused {
                        let edge = bar_rect.min + Vec2::new(fill_w, bar_rect.height() / 2.0);
                        for i in 0..4 {
                            let angle = self.anim_t * 3.0
                                + i as f64 * std::f64::consts::TAU / 4.0;
                            let dist = 6.0 + (self.anim_t * 2.0).sin() as f32 * 4.0;
                            let particle_pos = edge
                                + Vec2::new(angle.cos() as f32 * dist, angle.sin() as f32 * dist);
                            ui.painter().circle_filled(
                                particle_pos,
                                2.5,
                                Color32::from_rgba_unmultiplied(168, 85, 247, 160),
                            );
                        }
                    }
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if paused {
                        if ui.button(self.t("btn.resume")).clicked() {
                            if let Some(ref job) = self.job {
                                job.cancel.resume();
                                self.paused = false;
                            }
                        }
                    } else if ui.button(self.t("btn.pause")).clicked() {
                        if let Some(ref job) = self.job {
                            job.cancel.pause();
                            self.paused = true;
                        }
                    }
                    if ui.button(self.t("btn.cancel")).clicked() {
                        if let Some(ref job) = self.job {
                            job.cancel.cancel();
                            self.paused = false;
                        }
                    }
                });
            });
    }

    fn result_card(&mut self, ui: &mut egui::Ui, result: &str, is_error: bool) {
        glass::card_frame(self.theme, 12)
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    let title = if is_error {
                        self.t("result.failed")
                    } else {
                        self.t("result.done")
                    };
                    let color = if is_error { self.tc().pink } else { self.tc().green };
                    ui.label(egui::RichText::new(title).size(18.0).color(color));
                });
                ui.add_space(8.0);
                ui.label(egui::RichText::new(result).color(self.tc().text_primary).size(13.0));

                if !is_error {
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui.button(self.t("result.open_folder")).clicked() {
                            if let Some(ref path) = self.last_output_path {
                                reveal_in_explorer(path);
                            }
                        }
                        if ui.button(self.t("result.copy_path")).clicked() {
                            if let Some(ref path) = self.last_output_path {
                                copy_to_clipboard(&path.display().to_string());
                            }
                        }
                    });
                }

                ui.add_space(12.0);
                if ui.button(self.t("btn.reset")).clicked() {
                    self.reset();
                }
            });
    }

    fn error_card(&mut self, ui: &mut egui::Ui, message: &str) {
        glass::card_frame(self.theme, 12)
            .fill(Color32::from_rgba_unmultiplied(225, 29, 72, 30))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(225, 29, 72, 80)))
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.label(egui::RichText::new(self.t("common.error")).color(self.tc().pink).size(14.0).strong());
                ui.add_space(4.0);
                ui.label(egui::RichText::new(message).color(self.tc().text_primary).size(13.0));
            });
    }

    fn settings_section(app: &BearCompressApp, ui: &mut egui::Ui, label: &str) {
        ui.label(
            egui::RichText::new(label)
                .size(10.0)
                .color(app.tc().text_secondary)
                .small(),
        );
        ui.add_space(2.0);
    }

    fn crypto_panel(&mut self, ui: &mut egui::Ui, file: &FileState) {
        let label_enable = self.t("crypto.enable");
        let hint_lossless = self.t("crypto.hint_lossless");
        let label_encrypted = self.t("info.encrypted");
        let hint_archive_password = self.t("crypto.archive_password_hint");
        let label_password = self.t("crypto.password");
        let hint_password = self.t("crypto.password_hint");
        let label_key = self.t("crypto.key_file");
        let btn_pick = self.t("crypto.key_file_pick");
        let key_none = self.t("crypto.key_file_none");
        let hint_key = self.t("crypto.hint_key_file");

        glass::card_frame(self.theme, 10)
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                fill_available_width(ui);
                if !file.is_archive {
                    ui.checkbox(&mut self.crypto_enable, label_enable);
                    ui.label(
                        egui::RichText::new(&hint_lossless)
                            .color(self.tc().text_secondary)
                            .size(11.0),
                    );
                    ui.add_space(6.0);
                } else if file.is_encrypted {
                    ui.label(
                        egui::RichText::new(&label_encrypted)
                            .color(self.tc().cyan)
                            .size(12.0)
                            .strong(),
                    );
                    ui.add_space(4.0);
                } else if file.supports_password {
                    ui.label(
                        egui::RichText::new(&hint_archive_password)
                            .color(self.tc().text_secondary)
                            .size(11.0),
                    );
                    ui.add_space(4.0);
                }

                let show_fields = file.is_encrypted
                    || (file.is_archive && file.supports_password)
                    || (!file.is_archive && self.crypto_enable);
                if show_fields {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(&label_password)
                                .color(self.tc().text_secondary)
                                .size(12.0),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut self.crypto_password)
                                .password(true)
                                .hint_text(&hint_password)
                                .desired_width(ui.available_width() - 60.0),
                        );
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(&label_key)
                                .color(self.tc().text_secondary)
                                .size(12.0),
                        );
                        let key_label = self
                            .crypto_key_file
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .and_then(|n| n.to_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| key_none.clone());
                        ui.label(egui::RichText::new(key_label).size(12.0).color(self.tc().text_primary));
                        if ui.button(&btn_pick).clicked() {
                            if let Some(path) = rfd::FileDialog::new().pick_file() {
                                self.crypto_key_file = Some(path);
                            }
                        }
                        if self.crypto_key_file.is_some()
                            && ui.small_button("✕").on_hover_text("Clear").clicked()
                        {
                            self.crypto_key_file = None;
                        }
                    });
                    ui.label(
                        egui::RichText::new(&hint_key)
                            .color(self.tc().text_secondary)
                            .size(11.0),
                    );
                }
            });
    }

    fn crypto_modal(&mut self, ctx: egui::Context) {
        let title = self.t("crypto.modal_title");
        let label_password = self.t("crypto.password");
        let label_key = self.t("crypto.key_file");
        let hint_key = self.t("crypto.hint_key_file");
        let btn_pick = self.t("crypto.key_file_pick");
        let btn_cancel = self.t("btn.cancel");
        let btn_ok = self.t("crypto.confirm");
        let key_none = self.t("crypto.key_file_none");

        let mut open = self.show_crypto_modal;
        let mut confirmed = false;
        let mut cancelled = false;

        egui::Window::new(title)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .collapsible(false)
            .resizable(false)
            .movable(false)
            .open(&mut open)
            .default_width(320.0)
            .frame(
                glass::card_frame(self.theme, 12).inner_margin(egui::Margin::symmetric(16, 12)),
            )
            .show(&ctx, |ui| {
                ui.label(label_password);
                ui.add(
                    egui::TextEdit::singleline(&mut self.crypto_modal_password)
                        .password(true)
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(6.0);
                ui.label(label_key);
                ui.horizontal(|ui| {
                    let name = self
                        .crypto_modal_key_file
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or(&key_none);
                    ui.label(name);
                    if ui.button(btn_pick).clicked() {
                        if let Some(path) = rfd::FileDialog::new().pick_file() {
                            self.crypto_modal_key_file = Some(path);
                        }
                    }
                });
                ui.label(
                    egui::RichText::new(hint_key)
                        .color(self.tc().text_secondary)
                        .size(11.0),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(btn_cancel).clicked() {
                        cancelled = true;
                    }
                    if ui.button(btn_ok).clicked() {
                        confirmed = true;
                    }
                });
            });

        if cancelled {
            open = false;
        }
        if confirmed {
            if self.crypto_from_modal().is_enabled() {
                self.apply_crypto_modal();
                open = false;
                match self.crypto_modal_action {
                    CryptoModalAction::Compress => self.start_compress(),
                    CryptoModalAction::Decompress => self.start_decompress(),
                }
            }
        }
        self.show_crypto_modal = open;
    }

    fn settings_modal(&mut self, ctx: egui::Context) {
        if self.settings_lang_backup.is_none() {
            self.settings_lang_backup = Some(self.language);
        }

        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::unique("settings_backdrop"))
            .order(egui::Order::Background)
            .fixed_pos(screen.left_top())
            .interactable(false)
            .show(&ctx, |ui| {
                glass::paint_modal_backdrop(
                    self.theme,
                    ui.painter(),
                    egui::Rect::from_min_size(screen.left_top(), screen.size()),
                );
            });

        let mut open = self.show_settings;
        let mut close_requested = false;
        let mut save_requested = false;
        let title = self.t("settings.title");
        let tier_auto = self.t("settings.tier_auto");
        let tier_fast = self.t("settings.tier_fast");
        let tier_normal = self.t("settings.tier_normal");
        let tier_extreme = self.t("settings.tier_extreme");
        let format_hint = self.t("settings.format_hint");
        let fmt_zstd = i18n::format_label(self.language, ArchiveFormat::Zstd);
        let fmt_7z = i18n::format_label(self.language, ArchiveFormat::SevenZ);
        let fmt_zip = i18n::format_label(self.language, ArchiveFormat::Zip);
        let fmt_tgz = i18n::format_label(self.language, ArchiveFormat::TarGz);
        let fmt_txz = i18n::format_label(self.language, ArchiveFormat::TarXz);
        let selected_format = i18n::format_label(self.language, self.format);
        let label_language = self.t("settings.language");
        let label_tier = self.t("settings.compression_tier");
        let label_format = self.t("settings.default_format");
        let label_shell = self.t("settings.shell");
        let label_exclude_junk = self.t("settings.exclude_junk");
        let hint_exclude_junk = self.t("settings.exclude_junk_hint");
        let btn_context = self.t("settings.context_menu");
        let btn_context_rm = self.t("settings.context_menu_remove");
        let btn_assoc = self.t("settings.file_assoc");
        let btn_assoc_rm = self.t("settings.file_assoc_remove");
        let btn_shell_rm = self.t("settings.shell_remove_all");
        let btn_cancel = self.t("settings.cancel");
        let btn_save = self.t("settings.save");
        let notice_success = self.t("settings.success");
        let notice_unregister = self.t("settings.unregister_success");

        let max_modal_h = screen.height() - 24.0;

        egui::Window::new(title)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .collapsible(false)
            .resizable(false)
            .movable(false)
            .open(&mut open)
            .default_width(340.0)
            .max_width(360.0)
            .max_height(max_modal_h)
            .frame(
                glass::card_frame(self.theme, 12)
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(&ctx, |ui| {
                ui.set_width(312.0);
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                ui.spacing_mut().button_padding = Vec2::new(10.0, 4.0);

                Self::settings_section(self, ui, &label_language);
                egui::ComboBox::from_id_salt("settings_language")
                    .width(ui.available_width())
                    .selected_text(self.language.native_name())
                    .show_ui(ui, |ui| {
                        for lang in Language::ALL {
                            ui.selectable_value(
                                &mut self.language,
                                lang,
                                lang.native_name(),
                            );
                        }
                    });
                ui.add_space(6.0);

                let label_theme = self.t("settings.theme");
                let label_dark = self.t("settings.theme_dark");
                let label_light = self.t("settings.theme_light");
                Self::settings_section(self, ui, &label_theme);
                ui.horizontal(|ui| {
                    let half_w = (ui.available_width() - 4.0) / 2.0;
                    let dark_btn = egui::Button::new(
                        egui::RichText::new(format!("◉  {label_dark}"))
                            .color(if self.theme == Theme::Dark { self.tc().cyan } else { self.tc().text_secondary })
                    ).min_size(Vec2::new(half_w, 28.0));
                    let light_btn = egui::Button::new(
                        egui::RichText::new(format!("☀  {label_light}"))
                            .color(if self.theme == Theme::Light { self.tc().cyan } else { self.tc().text_secondary })
                    ).min_size(Vec2::new(half_w, 28.0));
                    if ui.add(dark_btn).clicked() && self.theme != Theme::Dark {
                        self.theme = Theme::Dark;
                        self.colors = glass::theme_colors(Theme::Dark);
                        setup_theme(&ctx, Theme::Dark);
                    }
                    if ui.add(light_btn).clicked() && self.theme != Theme::Light {
                        self.theme = Theme::Light;
                        self.colors = glass::theme_colors(Theme::Light);
                        setup_theme(&ctx, Theme::Light);
                    }
                });
                ui.add_space(6.0);

                Self::settings_section(self, ui, &label_format);
                egui::ComboBox::from_id_salt("settings_format")
                    .width(ui.available_width())
                    .selected_text(&selected_format)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.format,
                            ArchiveFormat::Zstd,
                            &fmt_zstd,
                        );
                        ui.selectable_value(&mut self.format, ArchiveFormat::SevenZ, &fmt_7z);
                        ui.selectable_value(&mut self.format, ArchiveFormat::Zip, &fmt_zip);
                        ui.selectable_value(
                            &mut self.format,
                            ArchiveFormat::TarGz,
                            &fmt_tgz,
                        );
                        ui.selectable_value(
                            &mut self.format,
                            ArchiveFormat::TarXz,
                            &fmt_txz,
                        );
                    });
                ui.label(
                    egui::RichText::new(&format_hint)
                        .color(self.tc().text_secondary)
                        .size(10.0),
                );
                ui.add_space(6.0);

                Self::settings_section(self, ui, &label_tier);
                egui::ComboBox::from_id_salt("settings_tier")
                    .width(ui.available_width())
                    .selected_text(match self.tier {
                        TierPreference::Auto => &tier_auto,
                        TierPreference::Fast => &tier_fast,
                        TierPreference::Normal => &tier_normal,
                        TierPreference::Extreme => &tier_extreme,
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.tier,
                            TierPreference::Auto,
                            &tier_auto,
                        );
                        ui.selectable_value(
                            &mut self.tier,
                            TierPreference::Fast,
                            &tier_fast,
                        );
                        ui.selectable_value(
                            &mut self.tier,
                            TierPreference::Normal,
                            &tier_normal,
                        );
                        ui.selectable_value(
                            &mut self.tier,
                            TierPreference::Extreme,
                            &tier_extreme,
                        );
                    });

                ui.add_space(6.0);
                Self::settings_section(self, ui, &label_exclude_junk);
                ui.checkbox(&mut self.exclude_junk, &hint_exclude_junk);

                #[cfg(windows)]
                {
                    ui.add_space(6.0);
                    Self::settings_section(self, ui, &label_shell);
                    let shell_w = ui.available_width();
                    let shell_button = |ui: &mut egui::Ui, label: &str| -> egui::Response {
                        ui.add_sized([shell_w, 26.0], egui::Button::new(label))
                    };
                    if shell_button(ui, &btn_context).clicked() {
                        let label = self.t("shell.context_menu_label");
                        self.settings_notice = match win_registry::register_context_menu(&label) {
                            Ok(()) => notice_success.clone(),
                            Err(e) => e,
                        };
                    }
                    if shell_button(ui, &btn_context_rm).clicked() {
                        self.settings_notice = match win_registry::unregister_context_menu() {
                            Ok(()) => notice_unregister.clone(),
                            Err(e) => e,
                        };
                    }
                    if shell_button(ui, &btn_assoc).clicked() {
                        let label = self.t("shell.file_type_label");
                        self.settings_notice =
                            match win_registry::register_file_associations(&label) {
                                Ok(()) => notice_success.clone(),
                                Err(e) => e,
                            };
                    }
                    if shell_button(ui, &btn_assoc_rm).clicked() {
                        self.settings_notice =
                            match win_registry::unregister_file_associations() {
                                Ok(()) => notice_unregister.clone(),
                                Err(e) => e,
                            };
                    }
                    if shell_button(ui, &btn_shell_rm).clicked() {
                        self.settings_notice =
                            match win_registry::unregister_shell_integration() {
                                Ok(()) => notice_unregister.clone(),
                                Err(e) => e,
                            };
                    }
                }

                if !self.settings_notice.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(&self.settings_notice)
                            .color(self.tc().cyan)
                            .size(11.0),
                    );
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let btn_w = (ui.available_width() - 6.0) / 2.0;
                    if ui
                        .add_sized([btn_w, 30.0], egui::Button::new(btn_cancel))
                        .clicked()
                    {
                        close_requested = true;
                    }
                    if ui
                        .add_sized([btn_w, 30.0], egui::Button::new(btn_save))
                        .clicked()
                    {
                        close_requested = true;
                        save_requested = true;
                    }
                });
            });
        if close_requested {
            open = false;
        }
        if save_requested {
            self.save_config();
            if let Some(ref tray) = self.tray {
                tray.set_language(self.language);
            }
        } else if close_requested {
            if let Some(backup) = self.settings_lang_backup {
                self.language = backup;
            }
        }
        if !open {
            self.settings_lang_backup = None;
        }
        self.show_settings = open;
        ctx.request_repaint();
    }

    fn analyze(&mut self, path: PathBuf) {
        self.error = None;
        self.result = None;
        self.last_output_path = None;

        match analyze_path(&path) {
            Ok(analysis) => {
                let archive_type = detect_archive_type(&path);
                let is_archive = archive_type.is_some();
                let is_encrypted = if is_archive {
                    detect_archive_encryption(&path).unwrap_or(false)
                } else {
                    false
                };
                let supports_password = is_archive && archive_supports_password(&path);
                let strategy_report = generate_strategy_report(
                    &analysis,
                    &self.hw,
                    !is_archive,
                    self.tier,
                );
                self.file = Some(FileState {
                    path,
                    analysis,
                    is_archive,
                    is_encrypted,
                    supports_password,
                    archive_type,
                    strategy_report,
                });
            }
            Err(e) => {
                self.file = None;
                self.error = Some(format!(
                    "{}: {}",
                    self.t("error.analyze_prefix"),
                    format_error(self.language, &e)
                ));
            }
        }
    }

    fn start_compress(&mut self) {
        let Some(ref file) = self.file else {
            return;
        };
        if file.is_archive {
            return;
        }

        self.paused = false;
        self.progress_pct = 0.0;
        self.progress_indeterminate = false;
        self.progress_message = self.t("status.preparing");
        self.result = None;
        self.error = None;

        let source = file.path.clone();
        let analysis = file.analysis.clone();
        let strategy = determine_compression_strategy(&analysis, &self.hw, self.tier);
        let rage = strategy.tier == CompressionTier::Extreme;
        let format = self.format;
        let output =
            resolve_output_path(&source, None, true, Some(format)).expect("output path");
        let cancel = CancelToken::new();
        let cancel_clone = cancel.clone();
        let exclude_junk = self.exclude_junk;
        let entry_paths = if analysis.is_single_file {
            None
        } else {
            Some(collect_entries_filtered(&source, exclude_junk))
        };
        let crypto = if self.crypto_enable && self.encryption_format_ok() {
            Some(self.current_crypto())
        } else {
            None
        };

        let (tx, rx) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            let mut progress = FnProgress::new(move |p| {
                let _ = tx.send(p);
            });

            let result = compress(
                CompressRequest {
                    source: source.clone(),
                    output: output.clone(),
                    format,
                    strategy,
                    analysis: Some(analysis),
                    entry_paths,
                    cancel: Some(cancel_clone),
                    compute_output_sha256: false,
                    exclude_junk,
                    crypto,
                },
                &mut progress,
            );

            match result {
                Ok(r) => Ok((r.summary_message(), r.output_path)),
                Err(e) => Err(e.into_i18n()),
            }
        });

        self.job = Some(OperationJob {
            kind: OperationKind::Compress,
            rage,
            cancel,
            progress_rx: rx,
            handle: Some(handle),
        });
    }

    fn start_decompress(&mut self) {
        let Some(ref file) = self.file else {
            return;
        };
        if !file.is_archive {
            return;
        }

        self.paused = false;
        self.progress_pct = 0.0;
        self.progress_indeterminate = false;
        self.progress_message = self.t("status.preparing");
        self.result = None;
        self.error = None;

        let source = file.path.clone();
        let analysis = file.analysis.clone();
        let strategy = determine_decompression_strategy(&analysis, &self.hw);
        let output = resolve_output_path(&source, None, false, None).expect("output path");
        let cancel = CancelToken::new();
        let cancel_clone = cancel.clone();
        let crypto = {
            let c = self.current_crypto();
            if c.is_enabled() {
                Some(c)
            } else {
                None
            }
        };

        let (tx, rx) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            let mut progress = FnProgress::new(move |p| {
                let _ = tx.send(p);
            });

            let result = decompress(
                DecompressRequest {
                    source: source.clone(),
                    output: output.clone(),
                    strategy,
                    cancel: Some(cancel_clone),
                    crypto,
                },
                &mut progress,
            );

            match result {
                Ok(r) => Ok((r.summary_message(), r.output_path)),
                Err(e) => Err(e.into_i18n()),
            }
        });

        self.job = Some(OperationJob {
            kind: OperationKind::Decompress,
            rage: false,
            cancel,
            progress_rx: rx,
            handle: Some(handle),
        });
    }
}

fn info_cell(app: &BearCompressApp, ui: &mut egui::Ui, label: &str, value: &str) {
    ui.label(
        egui::RichText::new(label)
            .color(app.tc().text_secondary)
            .size(12.0),
    );
    ui.label(
        egui::RichText::new(value)
            .color(app.tc().text_primary)
            .size(13.0),
    );
    ui.end_row();
}

fn format_chip_label(fmt: ArchiveFormat) -> &'static str {
    match fmt {
        ArchiveFormat::Zstd => ".tar.zst",
        ArchiveFormat::SevenZ => ".7z",
        ArchiveFormat::Zip => ".zip",
        ArchiveFormat::TarGz => ".tar.gz",
        ArchiveFormat::TarXz => ".tar.xz",
        ArchiveFormat::Tar => ".tar",
        ArchiveFormat::Bzip2 => ".bz2",
    }
}

fn file_type_label(lang: Language, file: &FileState) -> String {
    if file.is_archive {
        file.archive_type
            .as_ref()
            .map(|t| format!("{}{}", t.to_uppercase(), i18n::t(lang, "type.archive_suffix", &[])))
            .unwrap_or_else(|| i18n::t(lang, "type.archive", &[]))
    } else if file.analysis.is_single_file {
        i18n::t(lang, "type.file", &[])
    } else {
        i18n::t(lang, "type.folder", &[])
    }
}

fn reveal_in_explorer(path: &Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn();
    }
    #[cfg(not(windows))]
    {
        if let Some(parent) = path.parent() {
            let _ = open::that(parent);
        }
    }
}

fn copy_to_clipboard(text: &str) {
    if let Ok(mut clipboard) = arboard::Clipboard::new() {
        let _ = clipboard.set_text(text);
    }
}

fn point_on_rect_perimeter(rect: &egui::Rect, dist: f32) -> egui::Pos2 {
    let w = rect.width();
    let h = rect.height();
    let mut d = dist;
    if d < w {
        return rect.left_top() + Vec2::new(d, 0.0);
    }
    d -= w;
    if d < h {
        return rect.right_top() + Vec2::new(0.0, d);
    }
    d -= h;
    if d < w {
        return rect.right_bottom() + Vec2::new(-d, 0.0);
    }
    d -= w;
    if d < h {
        return rect.left_bottom() + Vec2::new(0.0, -d);
    }
    rect.left_top()
}
