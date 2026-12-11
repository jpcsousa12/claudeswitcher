//! Title bar, tab strip and status bar. Icons are Phosphor (MIT licence,
//! phosphoricons.com).

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use egui_phosphor::regular as ph;

use super::widgets::{font, hit, icon_at, name};
use super::{PAD, STATUS_H, TABS_H, TITLE_H};
use crate::theme::{self, Palette};
use crate::{App, Dialog, Tab, APP_TITLE};

impl App {
    pub(super) fn title_bar(&mut self, root: &mut egui::Ui, p: &Palette) {
        let ctx = root.ctx().clone();
        let ctx = &ctx;
        egui::Panel::top("title")
            .exact_size(TITLE_H)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(p.chrome))
            .show(root, |ui| {
                let bar = ui.max_rect();

                // Everything in this bar shares one centre line.
                let mid = bar.center().y;

                // The app's logo, then its name.
                let mark = Rect::from_center_size(Pos2::new(bar.left() + 28.0, mid), Vec2::splat(36.0));
                {
                    let painter = ui.painter();
                    if let Some(tex) = &self.logo {
                        painter.image(
                            tex.id(),
                            mark,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        painter.rect_filled(mark, CornerRadius::same(6), p.accent);
                        icon_at(
                            painter,
                            mark.center(),
                            ph::STACK,
                            FontId::new(16.0, egui::FontFamily::Name(theme::FILL_FAMILY.into())),
                            p.on_accent,
                        );
                    }
                    painter.text(
                        Pos2::new(bar.left() + 50.0, mid),
                        Align2::LEFT_CENTER,
                        APP_TITLE,
                        FontId::proportional(14.5),
                        p.title,
                    );
                }

                // Window buttons, the full height of the bar on the right.
                let bw = 46.0;
                let bh = bar.height();
                for (slot, glyph) in [(0usize, ph::MINUS), (1, ph::SQUARE), (2, ph::X)] {
                    let rect = Rect::from_min_size(
                        Pos2::new(bar.right() - bw * (3.0 - slot as f32), bar.top()),
                        Vec2::new(bw, bh),
                    );
                    let danger = slot == 2;
                    let r = name(
                        hit(ui, rect, glyph),
                        ["Minimize", "Maximize", "Close"][slot],
                    );
                    if r.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::ZERO,
                            if danger {
                                Color32::from_rgb(0xC4, 0x2B, 0x1C)
                            } else {
                                p.card
                            },
                        );
                    }
                    icon_at(
                        ui.painter(),
                        rect.center(),
                        glyph,
                        font(14.0),
                        if r.hovered() && danger {
                            Color32::WHITE
                        } else if r.hovered() {
                            p.fg
                        } else {
                            p.muted
                        },
                    );
                    if r.clicked() {
                        match slot {
                            0 => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                            1 => {
                                let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                            }
                            _ => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                        }
                    }
                }

                // "Help" sits just left of the window buttons, on the bar's
                // centre line.
                let buttons_left = bar.right() - bw * 3.0;
                let help_rect = Rect::from_min_size(
                    Pos2::new(buttons_left - 8.0 - 76.0, mid - 15.0),
                    Vec2::new(76.0, 30.0),
                );
                let rh = name(hit(ui, help_rect, "helpbtn"), "Help");
                if rh.hovered() {
                    ui.painter()
                        .rect_filled(help_rect, CornerRadius::same(5), p.card);
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().text(
                    help_rect.center(),
                    Align2::CENTER_CENTER,
                    format!("{}  Help", ph::QUESTION),
                    font(12.5),
                    if rh.hovered() { p.fg } else { p.muted },
                );
                if rh.clicked() {
                    self.dialog = Dialog::Help;
                }

                // The usage widget's switch, left of Help.
                let gauge_rect = Rect::from_min_size(
                    Pos2::new(help_rect.left() - 4.0 - 34.0, mid - 15.0),
                    Vec2::new(34.0, 30.0),
                );
                let widget_on = self.store.settings.usage_widget;
                let rg = name(hit(ui, gauge_rect, "gaugebtn"), "Usage widget");
                if rg.hovered() || widget_on {
                    ui.painter()
                        .rect_filled(gauge_rect, CornerRadius::same(5), p.card);
                }
                if rg.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().text(
                    gauge_rect.center(),
                    Align2::CENTER_CENTER,
                    ph::GAUGE,
                    font(15.0),
                    if rg.hovered() || widget_on { p.fg } else { p.muted },
                );
                let rg = rg.on_hover_text(if widget_on {
                    "Hide the usage widget"
                } else {
                    "Keep the usage bars on screen"
                });
                if rg.clicked() {
                    self.store.settings.usage_widget = !widget_on;
                    self.persist();
                }

                // Dragging the empty part of the bar moves the window.
                let drag_rect = Rect::from_min_max(
                    Pos2::new(bar.left(), bar.top()),
                    Pos2::new(gauge_rect.left() - 4.0, bar.bottom()),
                );
                let d = ui.interact(
                    drag_rect,
                    ui.make_persistent_id("dragbar"),
                    // Drag and double-click only: Tab should skip this empty area.
                    Sense::CLICK | Sense::DRAG,
                );
                if d.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if d.double_clicked() {
                    let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                }
            });
    }

    pub(super) fn tab_bar(&mut self, root: &mut egui::Ui, p: &Palette) {
        egui::Panel::top("tabs")
            .exact_size(TABS_H)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(p.chrome))
            .show(root, |ui| {
                let bar = ui.max_rect();
                let items = [
                    (Tab::Profiles, format!("{}  Profiles", ph::USERS)),
                    (Tab::NewProfile, format!("{}  New profile", ph::PLUS)),
                    (Tab::Settings, format!("{}  Settings", ph::GEAR_SIX)),
                ];
                let mut x = bar.left() + PAD;
                for (tab, label) in items {
                    let w = ui
                        .painter()
                        .layout_no_wrap(label.clone(), font(13.0), p.fg)
                        .size()
                        .x;
                    let rect = Rect::from_min_size(
                        Pos2::new(x - 6.0, bar.top() + 2.0),
                        Vec2::new(w + 12.0, TABS_H - 4.0),
                    );
                    let r = name(hit(ui, rect, &label), &label);
                    let selected = self.tab == tab;
                    let col = if selected || r.hovered() { p.fg } else { p.muted };
                    ui.painter().text(
                        Pos2::new(x, bar.center().y - 1.0),
                        Align2::LEFT_CENTER,
                        &label,
                        font(13.0),
                        col,
                    );
                    if selected {
                        ui.painter().rect_filled(
                            Rect::from_min_size(
                                Pos2::new(x - 2.0, bar.bottom() - 3.5),
                                Vec2::new(w + 4.0, 2.5),
                            ),
                            CornerRadius::same(2),
                            p.accent,
                        );
                    }
                    if r.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if r.clicked() {
                        self.tab = tab;
                        if tab == Tab::Settings {
                            self.refresh_scan();
                        }
                    }
                    x += w + 26.0;
                }
                ui.painter().line_segment(
                    [
                        Pos2::new(bar.left(), bar.bottom() - 0.5),
                        Pos2::new(bar.right(), bar.bottom() - 0.5),
                    ],
                    Stroke::new(1.0, p.line),
                );
            });
    }

    pub(super) fn status_bar(&mut self, root: &mut egui::Ui, p: &Palette) {
        egui::Panel::bottom("status")
            .exact_size(STATUS_H)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(p.chrome))
            .show(root, |ui| {
                let bar = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(bar.left(), bar.top() + 0.5),
                        Pos2::new(bar.right(), bar.top() + 0.5),
                    ],
                    Stroke::new(1.0, p.border),
                );
                let (icon, left, col) = if self.launcher.usable() {
                    (ph::CHECK_CIRCLE, "Claude detected", p.muted)
                } else if self.launcher.found() {
                    (ph::WARNING, "Claude install unfinished", p.err)
                } else {
                    (ph::X_CIRCLE, "Claude Desktop not found", p.err)
                };
                ui.painter().text(
                    Pos2::new(bar.left() + PAD, bar.center().y + 1.0),
                    Align2::LEFT_CENTER,
                    format!("{icon}  {left}"),
                    font(12.0),
                    col,
                );
                let n = self.launcher.active_count();
                let mut right = match n {
                    0 => "No active instance".to_string(),
                    1 => "1 active instance".to_string(),
                    _ => format!("{n} active instances"),
                };
                if self.backup_rx.is_some() {
                    right = format!("{}  Backing up…  ·  {right}", ph::CLOUD_ARROW_UP);
                }
                ui.painter().text(
                    Pos2::new(bar.right() - PAD, bar.center().y + 1.0),
                    Align2::RIGHT_CENTER,
                    right,
                    font(12.0),
                    p.muted,
                );
            });
    }
}
