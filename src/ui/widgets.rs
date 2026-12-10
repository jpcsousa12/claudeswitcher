//! Small drawing helpers shared by every page.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke, StrokeKind};

use super::BTN_R;
use crate::theme::Palette;

pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Paint a single icon so its visible shape — not its text box — is centred
/// on `center`. Text centring leaves room for ascenders and descenders, which
/// pushes a lone glyph off-centre inside a small circle.
pub fn icon_at(painter: &egui::Painter, center: egui::Pos2, glyph: &str, font: FontId, color: Color32) {
    let galley = painter.layout_no_wrap(glyph.to_string(), font, color);
    let ink = galley.mesh_bounds;
    let pos = center - ink.center().to_vec2();
    painter.galley(pos, galley, color);
}

/// The words of a label without its icons, for screen readers. Icons live in
/// the private-use block (U+E000 to U+F8FF).
pub fn plain(label: &str) -> String {
    label
        .chars()
        .filter(|c| !('\u{E000}'..='\u{F8FF}').contains(c))
        .collect::<String>()
        .trim()
        .to_string()
}

/// A visible ring around whatever has keyboard focus, so the window can be
/// used with Tab and Enter alone. Drawn outside the control so its own fill
/// never covers it.
pub fn focus_ring(ui: &egui::Ui, r: &egui::Response, rect: Rect, radius: u8) {
    if r.has_focus() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(radius),
            Stroke::new(2.0, ui.visuals().hyperlink_color),
            StrokeKind::Outside,
        );
    }
}

/// A rectangle you can click, drawn yourself. It can take keyboard focus and
/// shows a ring when it has it.
pub fn hit(ui: &egui::Ui, rect: Rect, salt: &str) -> egui::Response {
    let id = ui.make_persistent_id((
        salt,
        (rect.min.x * 4.0) as i32,
        (rect.min.y * 4.0) as i32,
        (rect.width() * 4.0) as i32,
    ));
    let r = ui.interact(rect, id, Sense::click());
    focus_ring(ui, &r, rect, 5);
    r
}

/// Give a control the name a screen reader should announce.
pub fn name(r: egui::Response, label: &str) -> egui::Response {
    let label = plain(label);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
    r
}

/// A filled or outlined button drawn at an exact rectangle.
pub fn pill(
    ui: &mut egui::Ui,
    rect: Rect,
    label: &str,
    fill: Option<Color32>,
    border: Option<Color32>,
    text_col: Color32,
    size: f32,
) -> egui::Response {
    let r = name(hit(ui, rect, label), label);
    let painter = ui.painter();
    if let Some(f) = fill {
        let f = if r.is_pointer_button_down_on() {
            f.gamma_multiply(0.82)
        } else if r.hovered() {
            f.gamma_multiply(1.12)
        } else {
            f
        };
        painter.rect_filled(rect, CornerRadius::same(BTN_R), f);
    }
    if let Some(b) = border {
        let b = if r.hovered() { b.gamma_multiply(1.6) } else { b };
        painter.rect_stroke(
            rect,
            CornerRadius::same(BTN_R),
            Stroke::new(1.0, b),
            StrokeKind::Inside,
        );
    }
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font(size),
        text_col,
    );
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

/// One row of a drop-down menu: an icon, a label, and a highlight that follows
/// the pointer so it is obvious what a click will do.
pub fn menu_row(
    ui: &mut egui::Ui,
    p: &Palette,
    icon: &str,
    label: &str,
    color: Color32,
) -> egui::Response {
    let w = ui.available_width().max(180.0);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(w, 25.0), Sense::click());
    let r = name(r, label);
    if r.hovered() || r.has_focus() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), p.border);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().text(
        egui::pos2(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        icon,
        font(15.0),
        if r.hovered() { color } else { color.gamma_multiply(0.85) },
    );
    ui.painter().text(
        egui::pos2(rect.left() + 34.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font(12.5),
        color,
    );
    r
}

/// A switch row inside a menu: label on the left, a check on the right, and
/// the same pointer highlight as `menu_row`. Returns true when flipped.
pub fn menu_toggle(ui: &mut egui::Ui, p: &Palette, icon: &str, label: &str, on: &mut bool) -> bool {
    let check = if *on {
        egui_phosphor::regular::CHECK_SQUARE
    } else {
        egui_phosphor::regular::SQUARE
    };
    let w = ui.available_width().max(180.0);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(w, 25.0), Sense::click());
    let state = *on;
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, state, label));
    if r.hovered() || r.has_focus() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), p.border);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().text(
        egui::pos2(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        icon,
        font(15.0),
        p.muted,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 34.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font(12.5),
        p.fg,
    );
    ui.painter().text(
        egui::pos2(rect.right() - 10.0, rect.center().y),
        Align2::RIGHT_CENTER,
        check,
        font(16.0),
        if *on { p.accent } else { p.muted },
    );
    if r.clicked() {
        *on = !*on;
        return true;
    }
    false
}

/// The frame every drop-down uses.
pub fn menu_frame(p: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(5))
        .shadow(egui::Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: Color32::from_black_alpha(110),
        })
}

pub fn menu_separator(ui: &mut egui::Ui, p: &Palette) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 7.0), Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(rect.left() + 6.0, rect.center().y),
            egui::pos2(rect.right() - 6.0, rect.center().y),
        ],
        Stroke::new(1.0, p.line),
    );
}

pub fn section(ui: &mut egui::Ui, p: &Palette, title: &str) {
    ui.label(egui::RichText::new(title).size(13.0).color(p.accent));
    ui.add_space(4.0);
}

pub fn hint(ui: &mut egui::Ui, p: &Palette, text: &str) {
    ui.label(egui::RichText::new(text).size(11.0).color(p.dim));
}

pub fn shorten(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_string();
    }
    let tail: String = s.chars().skip(n - (max - 1)).collect();
    format!("...{tail}")
}
