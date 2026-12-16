//! Colours of the Edit tab, matching the rest of ReelNotes.
use eframe::egui::{self, Color32, CornerRadius, Stroke};

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
const fn argb(v: u32) -> Color32 {
    // #AARRGGBB, unmultiplied
    let a = (v >> 24) as u8;
    let r = ((v >> 16) & 0xff) as u16;
    let g = ((v >> 8) & 0xff) as u16;
    let b = (v & 0xff) as u16;
    Color32::from_rgba_premultiplied(
        (r * a as u16 / 255) as u8,
        (g * a as u16 / 255) as u8,
        (b * a as u16 / 255) as u8,
        a,
    )
}

// ReelNotes' own palette (BG, PANEL, PANEL_2, VIEWER_BG, ACCENT, TEXT_DIM in app.rs), so the
// Edit tab looks like the rest of the program.
// Same neutral dark greys and logo green as the rest of ReelNotes (see app.rs).
pub const GAP: Color32 = rgb(0x121316); // ReelNotes BG
pub const VIEWER: Color32 = rgb(0x0B0C0E); // ReelNotes VIEWER_BG (behind the picture)
pub const PANEL: Color32 = rgb(0x1B1C1F); // ReelNotes PANEL
pub const PANEL_DARK: Color32 = rgb(0x17181B); // between BG and PANEL
pub const PANEL_HEAD: Color32 = rgb(0x121316); // ReelNotes BG (header bars)
pub const CARD: Color32 = rgb(0x242527); // ReelNotes PANEL_2
pub const CARD_HOVER: Color32 = rgb(0x343436); // ReelNotes BORDER / hovered widget
pub const BUTTON: Color32 = rgb(0x2C2D30);
pub const BUTTON_HOVER: Color32 = rgb(0x3A3B3E);
pub const LINE: Color32 = argb(0x14FFFFFF);
pub const TEXT: Color32 = argb(0xDEFFFFFF);
pub const TEXT_STRONG: Color32 = rgb(0xFAFAFA);
pub const TEXT_DIM: Color32 = rgb(0x9A9BA0); // ReelNotes TEXT_DIM
pub const TEXT_FAINT: Color32 = rgb(0x7A7B80);
// Light grey accent (active tab, selection, main buttons) with dark text on it; green is kept
// only for the logo and for "approved".
pub const ACCENT: Color32 = rgb(0xC9CBD0);
pub const ACCENT_HOVER: Color32 = rgb(0xE0E2E6);
pub const ACCENT_SOFT: Color32 = argb(0x24C9CBD0);
/// Text and icons drawn on top of ACCENT.
pub const ON_ACCENT: Color32 = rgb(0x121316);

// timeline clip colours: neutral greys that still tell the tracks apart
pub const TRACK_VIDEO: Color32 = rgb(0x363940);
pub const TRACK_OVERLAY: Color32 = rgb(0x474B54);
pub const TRACK_AUDIO: Color32 = rgb(0x4A4540); // warm grey, so it stands apart from the video tracks
pub const TRACK_TEXT: Color32 = rgb(0x9C4937);
pub const TRACK_STICKER: Color32 = rgb(0xC9952F); // near ReelNotes READY yellow
pub const TRACK_EFFECT: Color32 = rgb(0x6B4F86);
pub const TRACK_ADJUST: Color32 = rgb(0xA8843A);
pub const TRACK_BLUE: Color32 = rgb(0x2E5297);
pub const DANGER: Color32 = rgb(0xFF7A73); // ReelNotes OPEN_RED
pub const WAVE: Color32 = rgb(0xC9CCD2);

/// The editor's look, for the part of the window it draws in (the rest of the app keeps its own).
pub fn apply_ui(ui: &mut egui::Ui) {
    *ui.visuals_mut() = visuals();
    let s = ui.spacing_mut();
    s.item_spacing = egui::vec2(8.0, 6.0);
    s.button_padding = egui::vec2(10.0, 4.0);
    s.slider_width = 150.0;
    s.interact_size.y = 24.0;
}

pub fn apply(ctx: &egui::Context) {
    ctx.set_visuals(visuals());
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 4.0);
        s.spacing.slider_width = 150.0;
        s.spacing.interact_size.y = 24.0;
    });
}

fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = PANEL_HEAD;
    v.extreme_bg_color = rgb(0x0F1012); // ReelNotes text fields
    v.faint_bg_color = CARD;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = rgb(0x4E5157);
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.hyperlink_color = ACCENT;
    v.window_stroke = Stroke::new(1.0, LINE);
    v.window_corner_radius = CornerRadius::same(8);
    let r = CornerRadius::same(4);
    v.widgets.noninteractive.bg_fill = PANEL;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.bg_fill = BUTTON;
    v.widgets.inactive.weak_bg_fill = BUTTON;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.corner_radius = r;
    v.widgets.hovered.bg_fill = BUTTON_HOVER;
    v.widgets.hovered.weak_bg_fill = BUTTON_HOVER;
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT_STRONG);
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.hovered.corner_radius = r;
    v.widgets.active.bg_fill = ACCENT;
    v.widgets.active.weak_bg_fill = BUTTON_HOVER;
    v.widgets.active.corner_radius = r;
    v.widgets.open.corner_radius = r;
    v.slider_trailing_fill = true;
    v
}
