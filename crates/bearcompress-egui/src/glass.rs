//! Shared theme colors and assets.
//!
//! Theme design follows the developer-tool convention (Linear / Raycast pattern):
//! - **Backgrounds are near-black in dark, near-white in light** — high contrast against card surfaces
//! - **Card surfaces step up in luminance** (each level visibly distinct)
//! - **Borders are 1px solid** (not semi-transparent overlays that look like noise)
//! - **Text uses near-white / near-black with a slight cool tint** (not pure #FFF / #000)
//! - **Accent purple is reserved for interactive surfaces only** (active, primary CTA, focus)
//!
//! All color values are defined as `const Color32` and assembled into a `ThemeColors`
//! struct by `theme_colors(theme)`. The egui widget palette is built from these
//! same values so every visual surface (panel/card/border/text/widget) is in sync.

use eframe::egui::{self, Color32, CornerRadius, Frame, Rect, Stroke};

// ════════════════════════════════════════════════════════════════════════════
// DARK THEME
// Source: Linear.app design system, adapted for BearCompress brand (purple).
// ════════════════════════════════════════════════════════════════════════════

/// Deepest canvas background — page behind everything.
pub const DARK_BG: Color32 = Color32::from_rgb(8, 9, 11);

/// Panel surface (one step up from BG).
const DARK_SURFACE_PANEL: Color32 = Color32::from_rgb(20, 22, 26);

/// Card / modal surface (one step up from panel).
const DARK_SURFACE_CARD: Color32 = Color32::from_rgb(31, 33, 38);

/// Title bar background.
const DARK_TITLEBAR: Color32 = Color32::from_rgb(13, 14, 17);

/// Solid 1px border.
const DARK_BORDER: Color32 = Color32::from_rgb(43, 46, 53);

/// Soft border for input fields, dividers, secondary containers.
const DARK_BORDER_SOFT: Color32 = Color32::from_rgb(33, 36, 41);

/// Primary text — near-white, slightly cool to reduce eye strain.
const DARK_TEXT_PRIMARY: Color32 = Color32::from_rgb(235, 238, 245);

/// Secondary text — silver gray.
const DARK_TEXT_SECONDARY: Color32 = Color32::from_rgb(155, 163, 178);

/// Tertiary / placeholder text.
const DARK_TEXT_TERTIARY: Color32 = Color32::from_rgb(110, 117, 130);

/// Inactive widget fill (e.g. idle button background, idle select).
const DARK_WIDGET_INACTIVE: Color32 = Color32::from_rgb(38, 41, 48);

/// Hovered widget fill.
const DARK_WIDGET_HOVERED: Color32 = Color32::from_rgb(55, 59, 68);

/// Title bar button hover.
const DARK_TITLEBAR_HOVER: Color32 = Color32::from_rgb(43, 46, 53);

/// Selection highlight.
const DARK_SELECTION_BG: Color32 = Color32::from_rgba_unmultiplied_const(124, 110, 255, 60);

/// Primary accent — BearCompress purple (brighter than #a855f7 for dark mode).
pub const DARK_PURPLE: Color32 = Color32::from_rgb(168, 132, 255);

/// Cyan accent (idle / info).
pub const DARK_CYAN: Color32 = Color32::from_rgb(94, 196, 232);

/// Error / pink.
const DARK_PINK: Color32 = Color32::from_rgb(240, 110, 130);

/// Success / green.
const DARK_GREEN: Color32 = Color32::from_rgb(72, 195, 130);

// ════════════════════════════════════════════════════════════════════════════
// LIGHT THEME
// Source: Linear/Vercel-style light mode — warm-tinted off-white background.
// ════════════════════════════════════════════════════════════════════════════

/// Light canvas — slightly warm off-white (not pure #FFF).
pub const LIGHT_BG: Color32 = Color32::from_rgb(246, 247, 250);

/// Panel surface (a hair darker than BG so panels register).
const LIGHT_SURFACE_PANEL: Color32 = Color32::from_rgb(255, 255, 255);

/// Card / modal surface — pure white pops on the off-white BG.
const LIGHT_SURFACE_CARD: Color32 = Color32::from_rgb(255, 255, 255);

/// Title bar background.
const LIGHT_TITLEBAR: Color32 = Color32::from_rgb(250, 251, 253);

/// Solid 1px border.
const LIGHT_BORDER: Color32 = Color32::from_rgb(225, 228, 234);

/// Soft border for inputs / dividers.
const LIGHT_BORDER_SOFT: Color32 = Color32::from_rgb(235, 238, 243);

/// Primary text — near-black with a slight cool tint.
const LIGHT_TEXT_PRIMARY: Color32 = Color32::from_rgb(15, 19, 28);

/// Secondary text.
const LIGHT_TEXT_SECONDARY: Color32 = Color32::from_rgb(85, 95, 110);

/// Tertiary / placeholder text.
const LIGHT_TEXT_TERTIARY: Color32 = Color32::from_rgb(130, 140, 155);

/// Inactive widget fill.
const LIGHT_WIDGET_INACTIVE: Color32 = Color32::from_rgb(238, 241, 246);

/// Hovered widget fill.
const LIGHT_WIDGET_HOVERED: Color32 = Color32::from_rgb(225, 230, 238);

/// Title bar button hover.
const LIGHT_TITLEBAR_HOVER: Color32 = Color32::from_rgb(228, 232, 240);

/// Selection highlight.
const LIGHT_SELECTION_BG: Color32 = Color32::from_rgba_unmultiplied_const(124, 110, 255, 50);

/// Primary accent — same hue, more saturated for visibility on light surfaces.
pub const LIGHT_PURPLE: Color32 = Color32::from_rgb(105, 80, 230);

/// Cyan accent.
pub const LIGHT_CYAN: Color32 = Color32::from_rgb(8, 145, 195);

/// Error / pink.
const LIGHT_PINK: Color32 = Color32::from_rgb(200, 50, 80);

/// Success / green.
const LIGHT_GREEN: Color32 = Color32::from_rgb(28, 150, 80);

// ════════════════════════════════════════════════════════════════════════════
// Backward-compat aliases — dark was the only theme; these keep old call sites
// compiling until they get migrated to `self.colors.*`.
// ════════════════════════════════════════════════════════════════════════════

pub const SURFACE: Color32 = DARK_SURFACE_CARD;
pub const BORDER: Color32 = DARK_BORDER;
pub const TEXT_PRIMARY: Color32 = DARK_TEXT_PRIMARY;
pub const TEXT_DIM: Color32 = DARK_TEXT_SECONDARY;
pub const PURPLE: Color32 = DARK_PURPLE;
pub const CYAN: Color32 = DARK_CYAN;
pub const PINK: Color32 = DARK_PINK;
pub const GREEN: Color32 = DARK_GREEN;

// ════════════════════════════════════════════════════════════════════════════
// Theme enum + color assembly
// ════════════════════════════════════════════════════════════════════════════

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
}

impl Theme {
    pub fn from_str(s: &str) -> Self {
        match s {
            "light" => Self::Light,
            _ => Self::Dark,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ThemeColors {
    /// Page background (behind everything).
    pub bg: Color32,
    /// Panel surface (one step up from bg).
    pub surface_panel: Color32,
    /// Card / modal surface (one step up from panel — the most common surface).
    pub surface_card: Color32,
    /// Title bar background.
    pub titlebar_bg: Color32,
    /// Solid 1px border for cards / panels.
    pub border: Color32,
    /// Softer border for inputs / dividers.
    pub border_soft: Color32,
    /// Primary text.
    pub text_primary: Color32,
    /// Secondary text.
    pub text_secondary: Color32,
    /// Tertiary / placeholder text.
    pub text_tertiary: Color32,
    /// Inactive widget fill.
    pub widget_inactive: Color32,
    /// Hovered widget fill.
    pub widget_hovered: Color32,
    /// Title bar button hover.
    pub titlebar_hover: Color32,
    /// Selection highlight.
    pub selection_bg: Color32,
    /// Modal backdrop.
    pub modal_backdrop: Color32,
    /// Primary accent (purple).
    pub purple: Color32,
    /// Cyan accent.
    pub cyan: Color32,
    /// Pink / error accent.
    pub pink: Color32,
    /// Green / success accent.
    pub green: Color32,
}

pub fn theme_colors(theme: Theme) -> ThemeColors {
    match theme {
        Theme::Dark => ThemeColors {
            bg: DARK_BG,
            surface_panel: DARK_SURFACE_PANEL,
            surface_card: DARK_SURFACE_CARD,
            titlebar_bg: DARK_TITLEBAR,
            border: DARK_BORDER,
            border_soft: DARK_BORDER_SOFT,
            text_primary: DARK_TEXT_PRIMARY,
            text_secondary: DARK_TEXT_SECONDARY,
            text_tertiary: DARK_TEXT_TERTIARY,
            widget_inactive: DARK_WIDGET_INACTIVE,
            widget_hovered: DARK_WIDGET_HOVERED,
            titlebar_hover: DARK_TITLEBAR_HOVER,
            selection_bg: DARK_SELECTION_BG,
            modal_backdrop: Color32::from_rgba_unmultiplied_const(0, 0, 0, 180),
            purple: DARK_PURPLE,
            cyan: DARK_CYAN,
            pink: DARK_PINK,
            green: DARK_GREEN,
        },
        Theme::Light => ThemeColors {
            bg: LIGHT_BG,
            surface_panel: LIGHT_SURFACE_PANEL,
            surface_card: LIGHT_SURFACE_CARD,
            titlebar_bg: LIGHT_TITLEBAR,
            border: LIGHT_BORDER,
            border_soft: LIGHT_BORDER_SOFT,
            text_primary: LIGHT_TEXT_PRIMARY,
            text_secondary: LIGHT_TEXT_SECONDARY,
            text_tertiary: LIGHT_TEXT_TERTIARY,
            widget_inactive: LIGHT_WIDGET_INACTIVE,
            widget_hovered: LIGHT_WIDGET_HOVERED,
            titlebar_hover: LIGHT_TITLEBAR_HOVER,
            selection_bg: LIGHT_SELECTION_BG,
            modal_backdrop: Color32::from_rgba_unmultiplied_const(20, 22, 30, 100),
            purple: LIGHT_PURPLE,
            cyan: LIGHT_CYAN,
            pink: LIGHT_PINK,
            green: LIGHT_GREEN,
        },
    }
}

// ════════════════════════════════════════════════════════════════════════════
// Theme-aware frame builders — used by every `glass::card_frame(...)` call site
// so cards/popovers/modals always match the active theme.
// ════════════════════════════════════════════════════════════════════════════

pub fn card_frame(theme: Theme, radius: u8) -> Frame {
    let c = theme_colors(theme);
    Frame::new()
        .fill(c.surface_card)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(CornerRadius::same(radius))
}

pub fn panel_frame(theme: Theme, radius: u8) -> Frame {
    let c = theme_colors(theme);
    Frame::new()
        .fill(c.surface_panel)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(CornerRadius::same(radius))
}

// ════════════════════════════════════════════════════════════════════════════
// Icon / logo texture loading (unchanged)
// ════════════════════════════════════════════════════════════════════════════

const LOGO_DEFAULT_BYTES: &[u8] = include_bytes!("../../../src-tauri/icons/128x128.png");
const LOGO_RAGE_BYTES: &[u8] = include_bytes!("../../../src-tauri/icons/icon-rage-128.png");
const ICON_DEFAULT_BYTES: &[u8] = include_bytes!("../../../src-tauri/icons/32x32.png");
const ICON_RAGE_BYTES: &[u8] = include_bytes!("../../../src-tauri/icons/icon-rage-32.png");

pub fn load_logo_texture(ctx: &egui::Context, rage: bool) -> egui::TextureHandle {
    let id = if rage { "bear_logo_rage" } else { "bear_logo" };
    let bytes = if rage {
        LOGO_RAGE_BYTES
    } else {
        LOGO_DEFAULT_BYTES
    };
    let image = match image::load_from_memory(bytes) {
        Ok(img) => {
            let rgba = img.to_rgba8();
            let [w, h] = [rgba.width() as usize, rgba.height() as usize];
            egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba)
        }
        Err(_) => fallback_logo_image(rage),
    };
    ctx.load_texture(id, image, egui::TextureOptions::LINEAR)
}

fn fallback_logo_image(rage: bool) -> egui::ColorImage {
    let size = 128;
    let color = if rage { PURPLE } else { CYAN };
    let pixel = color.to_srgba_unmultiplied();
    egui::ColorImage::from_rgba_unmultiplied([size, size], &pixel.repeat(size * size))
}

pub fn icon_rgba(rage: bool) -> Option<(Vec<u8>, u32, u32)> {
    let image = image::load_from_memory(if rage {
        ICON_RAGE_BYTES
    } else {
        ICON_DEFAULT_BYTES
    })
    .ok()?;
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some((rgba.into_raw(), width, height))
}

pub fn set_viewport_icon(ctx: &egui::Context, rage: bool) {
    let Some((rgba, width, height)) = icon_rgba(rage) else {
        return;
    };
    ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(std::sync::Arc::new(
        egui::IconData {
            rgba,
            width,
            height,
        },
    ))));
}

pub fn paint_modal_backdrop(theme: Theme, painter: &egui::Painter, rect: Rect) {
    let c = theme_colors(theme);
    painter.rect_filled(rect, CornerRadius::ZERO, c.modal_backdrop);
}
