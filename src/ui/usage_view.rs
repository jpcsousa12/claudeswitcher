//! Plan usage on screen: the bars under each profile and the small window
//! that keeps them in view, always on top.

use eframe::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use egui_phosphor::regular as ph;

use super::widgets::font;
use crate::theme::{self, Palette};
use crate::usage::{Reading, Usage, Window};
use crate::App;

/// Extra card height for the bars, and for the one-line note.
pub const STRIP_H: f32 = 44.0;
pub const NOTE_H: f32 = 20.0;

/// Green while there is room, yellow past claude.ai's warning mark, red past
/// its critical mark. Deeper shades on a light background, so they keep
/// their contrast there.
fn level_colour(p: &Palette, level: u8) -> Color32 {
    let [r, g, b, _] = p.bg.to_array();
    let light = (r as u32 + g as u32 + b as u32) > 3 * 160;
    match (level, light) {
        (0, false) => Color32::from_rgb(0x3F, 0xB9, 0x50),
        (1, false) => Color32::from_rgb(0xE3, 0xB3, 0x41),
        (_, false) => Color32::from_rgb(0xF8, 0x51, 0x49),
        (0, true) => Color32::from_rgb(0x1A, 0x7F, 0x37),
        (1, true) => Color32::from_rgb(0xB0, 0x80, 0x00),
        (_, true) => Color32::from_rgb(0xCF, 0x22, 0x2E),
    }
}

/// A rounded track with the used part filled in.
fn bar(painter: &egui::Painter, rect: Rect, percent: f32, fill: Color32, track: Color32) {
    let r = CornerRadius::same((rect.height() / 2.0) as u8);
    painter.rect_filled(rect, r, track);
    let frac = (percent / 100.0).clamp(0.0, 1.0);
    if frac > 0.0 {
        let w = (rect.width() * frac).max(rect.height());
        painter.rect_filled(Rect::from_min_size(rect.min, Vec2::new(w, rect.height())), r, fill);
    }
}

/// "resets 15:20 (2 h 14 min)" when it fits, "resets 15:20" when not.
fn fitted_reset(painter: &egui::Painter, w: &Window, width: f32, size: f32) -> String {
    let full = w.reset_text(chrono::Local::now());
    let fits = |s: &str| painter.layout_no_wrap(s.to_string(), font(size), Color32::WHITE).size().x <= width;
    if fits(&full) {
        return full;
    }
    let short = full.split(" (").next().unwrap_or("").to_string();
    if fits(&short) {
        short
    } else {
        String::new()
    }
}

/// One limit: label and percentage on a line, the bar, then the reset.
fn window_column(ui: &egui::Ui, p: &Palette, u: &Usage, w: &Window, rect: Rect) {
    let painter = ui.painter();
    let level = u.level(w.percent);
    painter.text(
        rect.left_top(),
        Align2::LEFT_TOP,
        &w.label,
        font(11.0),
        p.muted,
    );
    painter.text(
        rect.right_top(),
        Align2::RIGHT_TOP,
        format!("{:.0}%", w.percent),
        font(11.0),
        if level == 0 { p.fg } else { level_colour(p, level) },
    );
    let bar_rect = Rect::from_min_size(
        Pos2::new(rect.left(), rect.top() + 16.0),
        Vec2::new(rect.width(), 5.0),
    );
    bar(painter, bar_rect, w.percent, level_colour(p, level), p.line);
    let reset = fitted_reset(painter, w, rect.width(), 10.5);
    if !reset.is_empty() {
        painter.text(
            Pos2::new(rect.left(), rect.top() + 25.0),
            Align2::LEFT_TOP,
            reset,
            font(10.5),
            p.dim,
        );
    }
}

impl App {
    /// How much taller a profile's card gets for its usage.
    pub(super) fn usage_height(&self, id: &str) -> f32 {
        if !self.store.settings.show_usage {
            return 0.0;
        }
        match self.usage.get(id) {
            Some(Reading::Usage(_)) => STRIP_H,
            Some(Reading::Locked) => NOTE_H,
            _ => 0.0,
        }
    }

    /// The bars inside a profile's card, side by side.
    pub(super) fn usage_strip(&self, ui: &egui::Ui, p: &Palette, id: &str, rect: Rect) {
        match self.usage.get(id) {
            Some(Reading::Usage(u)) => {
                let n = u.windows.len().max(1) as f32;
                let gap = 16.0;
                let col_w = (rect.width() - gap * (n - 1.0)) / n;
                for (i, w) in u.windows.iter().enumerate() {
                    let col = Rect::from_min_size(
                        Pos2::new(rect.left() + i as f32 * (col_w + gap), rect.top()),
                        Vec2::new(col_w, rect.height()),
                    );
                    window_column(ui, p, u, w, col);
                    let hover = ui.interact(col, ui.scope_id().with(("usage", id, i)), Sense::hover());
                    hover.on_hover_text(format!(
                        "{}: {:.1}% used, {}",
                        w.label,
                        w.percent,
                        w.reset_text(chrono::Local::now())
                    ));
                }
            }
            Some(Reading::Locked) => {
                ui.painter().text(
                    rect.left_top(),
                    Align2::LEFT_TOP,
                    format!(
                        "{}  Usage shows once this profile has been closed or reopened.",
                        ph::GAUGE
                    ),
                    font(11.0),
                    p.dim,
                );
            }
            _ => {}
        }
    }

    /// The small window with every signed-in profile's limits, one line
    /// each. It is see-through, stays above other windows, has no frame,
    /// moves by dragging and closes with its own button.
    pub(super) fn usage_widget(&mut self, ctx: &egui::Context, p: &Palette) {
        // In a screenshot it shows only when asked for by name.
        let wanted = match self.shot {
            Some(_) => self.shot_wants("widget"),
            None => self.store.settings.usage_widget,
        };
        if !wanted {
            return;
        }
        let rows: Vec<(String, usize, Usage)> = self
            .store
            .profiles
            .iter()
            .filter_map(|prof| match self.usage.get(&prof.id) {
                Some(Reading::Usage(u)) => Some((prof.name.clone(), prof.color_index, u.clone())),
                _ => None,
            })
            .collect();

        const HEAD_H: f32 = 26.0;
        const NAME_H: f32 = 18.0;
        const LINE_H: f32 = 17.0;
        const GAP: f32 = 6.0;
        let body_h: f32 = if rows.is_empty() {
            34.0
        } else {
            rows.iter()
                .map(|(_, _, u)| NAME_H + u.windows.len() as f32 * LINE_H + GAP)
                .sum()
        };
        let size = [262.0, HEAD_H + body_h + 4.0];
        let builder = egui::ViewportBuilder::default()
            .with_title("ClaudeSwitcher usage")
            .with_inner_size(size)
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false);

        let mut close = false;
        let p = *p;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of(crate::USAGE_WIDGET_ID),
            builder,
            |ui, _class| {
                let vctx = ui.ctx().clone();
                if vctx.input(|i| i.viewport().close_requested()) {
                    close = true;
                }
                egui::CentralPanel::no_frame()
                    .frame(egui::Frame::new())
                    .show(ui, |ui| {
                        let full = ui.max_rect();
                        // Dragging anywhere moves the window.
                        let drag = ui.interact(full, ui.scope_id().with("widget-drag"), Sense::DRAG);
                        move_by_drag(&vctx, &drag, ui.scope_id().with("widget-grab"));
                        // See-through background: the bars stay readable,
                        // what is behind still shows.
                        let painter = ui.painter();
                        let [r, g, b, _] = p.bg.to_array();
                        painter.rect_filled(
                            full,
                            CornerRadius::same(10),
                            Color32::from_rgba_unmultiplied(r, g, b, 200),
                        );
                        painter.rect_stroke(
                            full,
                            CornerRadius::same(10),
                            Stroke::new(1.0, p.border.gamma_multiply(0.7)),
                            StrokeKind::Inside,
                        );
                        painter.text(
                            Pos2::new(full.left() + 10.0, full.top() + HEAD_H / 2.0),
                            Align2::LEFT_CENTER,
                            format!("{}  Claude usage", ph::GAUGE),
                            font(11.0),
                            p.muted,
                        );
                        let x_rect = Rect::from_center_size(
                            Pos2::new(full.right() - 15.0, full.top() + HEAD_H / 2.0),
                            Vec2::splat(20.0),
                        );
                        let x = ui.interact(x_rect, ui.scope_id().with("widget-close"), Sense::click());
                        ui.painter().text(
                            x_rect.center(),
                            Align2::CENTER_CENTER,
                            ph::X,
                            font(12.0),
                            if x.hovered() { p.fg } else { p.muted },
                        );
                        if x.on_hover_text("Hide the usage widget").clicked() {
                            close = true;
                        }

                        let left = full.left() + 10.0;
                        let right = full.right() - 10.0;
                        let mut y = full.top() + HEAD_H;
                        if rows.is_empty() {
                            ui.painter().text(
                                Pos2::new(left, y),
                                Align2::LEFT_TOP,
                                "No usage yet. Sign in to a profile\nand open it from ClaudeSwitcher.",
                                font(10.5),
                                p.dim,
                            );
                        }
                        let now = chrono::Local::now();
                        for (name, colour, u) in &rows {
                            ui.painter().circle_filled(
                                Pos2::new(left + 3.0, y + NAME_H / 2.0),
                                3.5,
                                theme::frame_tint(*colour),
                            );
                            ui.painter().text(
                                Pos2::new(left + 12.0, y + NAME_H / 2.0),
                                Align2::LEFT_CENTER,
                                name,
                                font(11.5),
                                p.fg,
                            );
                            y += NAME_H;
                            for (i, w) in u.windows.iter().enumerate() {
                                let line = Rect::from_min_max(Pos2::new(left, y), Pos2::new(right, y + LINE_H));
                                compact_line(ui, &p, u, w, line, now);
                                ui.interact(line, ui.scope_id().with(("widget-line", name, i)), Sense::hover())
                                    .on_hover_text(format!(
                                        "{}: {:.1}% used, {}",
                                        w.label,
                                        w.percent,
                                        w.reset_text(now)
                                    ));
                                y += LINE_H;
                            }
                            y += GAP;
                        }
                    });
            },
        );
        if close {
            self.store.settings.usage_widget = false;
            self.persist();
        }
    }
}

/// One limit on one line: short name, bar, percentage, reset time.
fn compact_line(
    ui: &egui::Ui,
    p: &Palette,
    u: &Usage,
    w: &Window,
    line: Rect,
    now: chrono::DateTime<chrono::Local>,
) {
    const NAME_W: f32 = 52.0;
    const PCT_W: f32 = 34.0;
    const WHEN_W: f32 = 62.0;
    let painter = ui.painter();
    let level = u.level(w.percent);
    let mid = line.center().y;
    // "Week · Fable" reads as "Fable" here: the line is short.
    let short = w.label.rsplit(" · ").next().unwrap_or(&w.label);
    painter.text(Pos2::new(line.left(), mid), Align2::LEFT_CENTER, short, font(10.5), p.muted);
    let bar_rect = Rect::from_min_max(
        Pos2::new(line.left() + NAME_W, mid - 2.5),
        Pos2::new(line.right() - PCT_W - WHEN_W, mid + 2.5),
    );
    bar(painter, bar_rect, w.percent, level_colour(p, level), p.line);
    painter.text(
        Pos2::new(line.right() - WHEN_W - 4.0, mid),
        Align2::RIGHT_CENTER,
        format!("{:.0}%", w.percent),
        font(10.5),
        if level == 0 { p.fg } else { level_colour(p, level) },
    );
    // "13:09" today, "Mon 15:55" later in the week.
    let when = w
        .reset_text(now)
        .trim_start_matches("resets ")
        .split(" (")
        .next()
        .unwrap_or("")
        .to_string();
    painter.text(Pos2::new(line.right(), mid), Align2::RIGHT_CENTER, when, font(10.5), p.dim);
}

/// Windows: the widget moves itself, keeping the spot that was grabbed
/// under the pointer. Handing the drag to Windows instead breaks when the
/// widget crosses onto a screen with a different scale: the release of the
/// button gets lost and the widget can't be dragged again.
#[cfg(windows)]
fn move_by_drag(ctx: &egui::Context, drag: &egui::Response, key: egui::Id) {
    if drag.drag_started() {
        if let Some(origin) = ctx.input(|i| i.pointer.press_origin()) {
            ctx.data_mut(|d| d.insert_temp(key, origin));
        }
    }
    if drag.dragged() {
        let grab: Option<Pos2> = ctx.data(|d| d.get_temp(key));
        let now = ctx.input(|i| i.pointer.latest_pos());
        let outer = ctx.input(|i| i.viewport().outer_rect);
        if let (Some(grab), Some(now), Some(outer)) = (grab, now, outer) {
            let delta = now - grab;
            if delta.length() > 0.5 {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(outer.min + delta));
            }
        }
        ctx.request_repaint();
    }
    if drag.drag_stopped() {
        ctx.data_mut(|d| d.remove::<Pos2>(key));
    }
}

/// macOS moves borderless windows well by itself.
#[cfg(not(windows))]
fn move_by_drag(ctx: &egui::Context, drag: &egui::Response, _key: egui::Id) {
    if drag.drag_started() {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
}
