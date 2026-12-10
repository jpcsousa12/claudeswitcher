//! Colours and shared drawing helpers.
//!
//! Every colour here was read out of the original program: the window palette
//! comes from the stylesheet the original writes when it exports a session
//! (evidence ev_c678e6e6), the profile presets come from
//! `ProfileViewModel::.cctor` (token 0x0600066b) and the accent comes from the
//! app's own icon plus the picture of the running window (ev_d96f9006).

use eframe::egui::{self, Color32, Rect, Stroke, Vec2};

pub const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb(
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    Dark,
    Light,
}

/// The full set of measured colours; a couple are kept for completeness
/// even where no control uses them yet.
#[derive(Clone, Copy)]
#[allow(dead_code)]
pub struct Palette {
    pub bg: Color32,
    pub fg: Color32,
    pub muted: Color32,
    pub dim: Color32,
    pub card: Color32,
    pub line: Color32,
    pub border: Color32,
    pub bubble: Color32,
    pub err: Color32,
    pub accent: Color32,
    pub accent_hot: Color32,
    pub accent_deep: Color32,
    pub on_accent: Color32,
    pub link: Color32,
    pub title: Color32,
    pub chrome: Color32,
}

/// Dark values measured off the picture of the running original
/// (ev_d96f9006, 579×527): window `#202020`, card `#2B2B2B`, separator
/// `#303030`, control border `#383838`, info strip `#1E1E1E`, accent
/// `#FF8539`, label on the accent `#291609`, title `#E18363`, links
/// `#FFB462`, body text `#FFFFFF`, secondary `#CACACA`.
pub const DARK: Palette = Palette {
    bg: rgb(0x202020),
    fg: rgb(0xF2F2F2),
    muted: rgb(0xCACACA),
    dim: rgb(0x9A9A9A),
    card: rgb(0x2B2B2B),
    line: rgb(0x303030),
    border: rgb(0x383838),
    bubble: rgb(0x1E1E1E),
    // 5.25:1 on the card (was #E06C60, 4.37:1, under the 4.5:1 floor).
    err: rgb(0xEC7E72),
    accent: rgb(0xFF8539),
    accent_hot: rgb(0xFF9A5C),
    accent_deep: rgb(0xD96A28),
    on_accent: rgb(0x291609),
    link: rgb(0xFFB462),
    // The name reads in body colour: orange is kept for the logo and the
    // primary action, so one colour keeps one meaning.
    title: rgb(0xF2F2F2),
    chrome: rgb(0x202020),
};

/// Light values from the stylesheet the original writes when it exports a
/// session (ev_c678e6e6: `--bg:#faf9f5; --card:#fff; --line:#e3e0d8;
/// --fg:#1f1e1d; --muted:#6b6a68`). No light-mode picture of the window was
/// captured, so these are the app's own light tokens rather than a measurement
/// (open unknown unk_fe04e5a9660c3076).
pub const LIGHT: Palette = Palette {
    bg: rgb(0xFAF9F5),
    fg: rgb(0x1F1E1D),
    muted: rgb(0x55534F),
    // 5.20:1 on the info strip (was #6B6A68, 4.47:1).
    dim: rgb(0x62605B),
    card: rgb(0xFFFFFF),
    line: rgb(0xE3E0D8),
    border: rgb(0xD5D1C6),
    bubble: rgb(0xEFE9DE),
    err: rgb(0xB3261E),
    // 5.11:1 as text on white and 4.85:1 on the window (was #E8732B, 3.04:1
    // and 2.88:1); white labels on it read at 5.11:1.
    accent: rgb(0xB35118),
    accent_hot: rgb(0xC45E3C),
    accent_deep: rgb(0x8F3F12),
    on_accent: rgb(0xFFFFFF),
    link: rgb(0xB35A12),
    title: rgb(0x1F1E1D),
    chrome: rgb(0xF2F0EA),
};

/// Follow the Windows light or dark setting. The app has no switch of its
/// own: the person already chose once, for the whole system.
pub fn system_mode(ctx: &egui::Context) -> Mode {
    match ctx.system_theme() {
        Some(egui::Theme::Light) => Mode::Light,
        _ => Mode::Dark,
    }
}

pub fn palette(mode: Mode) -> Palette {
    match mode {
        Mode::Dark => DARK,
        Mode::Light => LIGHT,
    }
}

/// `ColorPresets` from `ProfileViewModel::.cctor`, token 0x0600066b:
/// six (foreground, background) pairs.
pub const COLOR_PRESETS: [(u32, u32); 6] = [
    (0x185FA5, 0xE6F1FB),
    (0x854F0B, 0xFAEEDA),
    (0x0F6E56, 0xE1F5EE),
    (0x534AB7, 0xEEEDFE),
    (0x993556, 0xFBEAF0),
    (0x993C1D, 0xFAECE7),
];

/// `FrameTints` from the same static constructor: the colour painted around
/// that profile's Claude window.
pub const FRAME_TINTS: [u32; 6] = [0x1980E6, 0xB86D0F, 0x108E6E, 0x776CEF, 0xE93570, 0xE14B19];

pub fn preset_fg(i: usize) -> Color32 {
    rgb(COLOR_PRESETS[i % COLOR_PRESETS.len()].0)
}
pub fn preset_bg(i: usize) -> Color32 {
    rgb(COLOR_PRESETS[i % COLOR_PRESETS.len()].1)
}
pub fn frame_tint(i: usize) -> Color32 {
    rgb(FRAME_TINTS[i % FRAME_TINTS.len()])
}

/// `IconPresets` from token 0x0600066b: eight labelled marks. The original
/// uses Segoe Fluent glyphs, which may not be redistributed; the rebuild uses
/// the matching icons from Phosphor (MIT licence, phosphoricons.com).
pub const ICON_LABELS: [&str; 8] = [
    "Work", "Home", "Contact", "Star", "Globe", "Fun", "Lock", "Save",
];

/// The Phosphor glyph for each of the eight marks, in `ICON_LABELS` order.
pub const ICON_GLYPHS: [&str; 8] = [
    egui_phosphor::regular::BRIEFCASE,
    egui_phosphor::regular::HOUSE,
    egui_phosphor::regular::USER,
    egui_phosphor::regular::STAR,
    egui_phosphor::regular::GLOBE,
    egui_phosphor::regular::SMILEY,
    egui_phosphor::regular::LOCK_SIMPLE,
    egui_phosphor::regular::FLOPPY_DISK,
];

/// The family holding Phosphor's filled style, used for the profile marks.
pub const FILL_FAMILY: &str = "phosphor-fill";

/// Load the icon fonts. The regular style joins the ordinary text font, so an
/// icon can sit inside any label; the filled style gets a family of its own.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    egui_phosphor::add_font_bytes_as_family(
        &mut fonts,
        FILL_FAMILY,
        egui_phosphor::Variant::Fill.font_bytes(),
    );
    ctx.set_fonts(fonts);
}

/// Draw one of the eight profile marks, filled, centred in `rect`.
pub fn draw_icon(painter: &egui::Painter, rect: Rect, index: usize, color: Color32) {
    let size = rect.width().min(rect.height());
    // Centre the glyph's visible shape, not its text box.
    let galley = painter.layout_no_wrap(
        ICON_GLYPHS[index % ICON_GLYPHS.len()].to_string(),
        egui::FontId::new(size, egui::FontFamily::Name(FILL_FAMILY.into())),
        color,
    );
    let pos = rect.center() - galley.mesh_bounds.center().to_vec2();
    painter.galley(pos, galley, color);
}

/// The app's logo (assets/logo.svg, supplied by the person for this app),
/// drawn at `px` × `px` as straight RGBA bytes.
pub fn logo_rgba(px: u32) -> Option<Vec<u8>> {
    use resvg::{tiny_skia, usvg};
    let data = include_bytes!("../assets/logo.svg");
    let tree = usvg::Tree::from_data(data, &usvg::Options::default(), &Default::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(px, px)?;
    let size = tree.size();
    let scale = (px as f32 / size.width()).min(px as f32 / size.height());
    let dx = (px as f32 - size.width() * scale) / 2.0;
    let dy = (px as f32 - size.height() * scale) / 2.0;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy),
        &mut pixmap.as_mut(),
    );
    // tiny-skia keeps colours premultiplied; egui and Windows want them plain.
    let mut out = pixmap.take();
    for px in out.as_chunks_mut::<4>().0 {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut px[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Some(out)
}

/// Apply the palette to egui's own widget colours so stock widgets match.
pub fn apply(ctx: &egui::Context, mode: Mode) {
    let p = palette(mode);
    ctx.all_styles_mut(|style| apply_to_style(style, &p, mode));
}

fn apply_to_style(style: &mut egui::Style, p: &Palette, mode: Mode) {
    let v = &mut style.visuals;
    v.dark_mode = mode == Mode::Dark;
    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.extreme_bg_color = if mode == Mode::Dark { rgb(0x151413) } else { rgb(0xFFFFFF) };
    v.override_text_color = Some(p.fg);
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0, p.fg);

    v.widgets.noninteractive.bg_fill = p.card;
    v.widgets.noninteractive.weak_bg_fill = p.card;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.muted);

    v.widgets.inactive.bg_fill = p.card;
    v.widgets.inactive.weak_bg_fill = p.card;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.fg);

    v.widgets.hovered.bg_fill = p.border;
    v.widgets.hovered.weak_bg_fill = p.border;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.fg);

    v.widgets.active.bg_fill = p.accent_deep;
    v.widgets.active.weak_bg_fill = p.accent_deep;
    v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);

    v.widgets.open.bg_fill = p.bubble;
    v.widgets.open.weak_bg_fill = p.bubble;

    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(10.0, 6.0);
    style.spacing.interact_size.y = 26.0;
}

#[cfg(test)]
mod logo_check {
    #[test]
    fn logo_renders() {
        let rgba = super::logo_rgba(32).expect("logo renders");
        assert_eq!(rgba.len(), 32 * 32 * 4);
        assert!(rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 0), "the logo is not blank");
    }

    /// Writes the logo as a PNG: `DESK_LOGO_OUT=path.png`, and optionally
    /// `DESK_LOGO_PX=1024` for the size (256 by default). Used to make the
    /// icon files that go into the Windows .exe and the macOS bundle.
    #[test]
    #[ignore]
    fn write_logo_png() {
        let px: u32 = std::env::var("DESK_LOGO_PX")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(256);
        let rgba = super::logo_rgba(px).expect("logo renders");
        let out = std::env::var("DESK_LOGO_OUT").unwrap();
        image::save_buffer(out, &rgba, px, px, image::ExtendedColorType::Rgba8).unwrap();
    }
}
