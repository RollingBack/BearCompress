//! Shared theme colors and assets.

use eframe::egui::{self, Color32, CornerRadius, Frame, Rect, Stroke};

pub const DARK_BG: Color32 = Color32::from_rgb(15, 23, 42);
pub const SURFACE: Color32 = Color32::from_rgb(30, 41, 59);
pub const BORDER: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 20);
pub const PURPLE: Color32 = Color32::from_rgb(168, 85, 247);
pub const CYAN: Color32 = Color32::from_rgb(6, 182, 212);

const LOGO_DEFAULT_BYTES: &[u8] = include_bytes!("../../../src-tauri/icons/128x128.png");
const LOGO_RAGE_BYTES: &[u8] = include_bytes!("../../../src-tauri/icons/icon-rage-128.png");
const ICON_DEFAULT_BYTES: &[u8] = include_bytes!("../../../src-tauri/icons/32x32.png");
const ICON_RAGE_BYTES: &[u8] = include_bytes!("../../../src-tauri/icons/icon-rage-32.png");

pub fn card_frame(radius: u8) -> Frame {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(radius))
}

pub fn load_logo_texture(ctx: &egui::Context, rage: bool) -> egui::TextureHandle {
    let id = if rage { "bear_logo_rage" } else { "bear_logo" };
    let rgba = image::load_from_memory(if rage {
        LOGO_RAGE_BYTES
    } else {
        LOGO_DEFAULT_BYTES
    })
    .expect("logo png")
    .to_rgba8();
    let [w, h] = [rgba.width() as usize, rgba.height() as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
    ctx.load_texture(id, image, egui::TextureOptions::LINEAR)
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

pub fn paint_modal_backdrop(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(
        rect,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(0, 0, 0, 140),
    );
}
