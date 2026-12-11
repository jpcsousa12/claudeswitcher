//! The pages: Profiles and New profile. Settings has a file of its own.

use eframe::egui::{self, Align2, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use egui_phosphor::regular as ph;

use super::widgets::{font, hint, hit, menu_frame, name, pill, shorten};
use super::CARD_R;
use crate::launcher::{self, InstanceState};
use crate::model::{self, NameCheck};
use crate::theme::{self, Palette};
use crate::{App, Dialog, Tab};

impl App {
    // ---------------------------------------------------------- profiles

    pub(super) fn profiles_page(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let w = ui.available_width();

        if !self.launcher.usable() {
            // Two different troubles share this bar: nothing installed at all,
            // and an install that was left unfinished — the program file is
            // there but the application beside it is not, so it stops itself
            // the instant it starts. Saying which one it is saves a lot of
            // guessing.
            let (title, body) = if self.launcher.found() {
                (
                    "Claude installation unfinished",
                    "Claude Desktop is here but incomplete, so it closes the moment it opens. Install it again to repair it.",
                )
            } else {
                (
                    "Claude not found",
                    "Claude Desktop does not appear to be installed. Download it to get started.",
                )
            };
            let (_, rect) = ui.allocate_space(Vec2::new(w, 92.0));
            ui.painter()
                .rect_filled(rect, CornerRadius::same(CARD_R), p.card);
            ui.painter().text(
                Pos2::new(rect.left() + 14.0, rect.top() + 14.0),
                Align2::LEFT_TOP,
                title,
                FontId::proportional(14.0),
                p.fg,
            );
            ui.painter().text(
                Pos2::new(rect.left() + 14.0, rect.top() + 36.0),
                Align2::LEFT_TOP,
                body,
                font(12.0),
                p.muted,
            );
            let redetect = Rect::from_min_size(
                Pos2::new(rect.left() + 14.0, rect.bottom() - 36.0),
                Vec2::new(92.0, 28.0),
            );
            if pill(ui, redetect, "Re-detect", None, Some(p.border), p.fg, 12.5).clicked() {
                self.redetect_claude();
            }
            let dl = Rect::from_min_size(
                Pos2::new(rect.left() + 116.0, rect.bottom() - 36.0),
                Vec2::new(126.0, 28.0),
            );
            if pill(ui, dl, "Download Claude", Some(p.accent), None, p.on_accent, 12.5).clicked() {
                launcher::open_url("https://claude.ai/download");
            }
            ui.add_space(12.0);
        }

        if self.store.profiles.is_empty() {
            ui.add_space(28.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("No profile yet.").size(14.0).color(p.fg));
                ui.label(
                    egui::RichText::new("Create your first profile to get started.")
                        .size(12.0)
                        .color(p.muted),
                );
            });
            ui.add_space(10.0);
        }

        let ids: Vec<String> = self.store.profiles.iter().map(|x| x.id.clone()).collect();
        for id in ids {
            self.profile_card(ui, p, &id);
            ui.add_space(8.0);
        }

        // After the profile list: the unlinked folders, then "Add a profile".
        if !self.orphans.is_empty() {
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Unlinked session folders")
                    .size(13.0)
                    .color(p.fg),
            );
            hint(
                ui,
                p,
                "These session folders are not linked to any active profile. Adopt them to manage them here, or delete them to free up space.",
            );
            ui.add_space(6.0);
            for path in self.orphans.clone() {
                let (_, rect) = ui.allocate_space(Vec2::new(w, 36.0));
                ui.painter().rect_filled(rect, CornerRadius::same(8), p.card);
                let label = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                ui.painter().text(
                    Pos2::new(rect.left() + 12.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    shorten(&label, 36),
                    font(12.0),
                    p.muted,
                );
                let del = Rect::from_min_size(
                    Pos2::new(rect.right() - 78.0, rect.top() + 5.0),
                    Vec2::new(66.0, 26.0),
                );
                if pill(ui, del, "Delete", None, Some(p.border), p.fg, 12.0).clicked() {
                    self.dialog = Dialog::ConfirmDeleteDir {
                        path: path.display().to_string(),
                    };
                }
                let adopt = Rect::from_min_size(
                    Pos2::new(rect.right() - 152.0, rect.top() + 5.0),
                    Vec2::new(68.0, 26.0),
                );
                if pill(ui, adopt, "Adopt", None, Some(p.border), p.fg, 12.0).clicked() {
                    self.dialog = Dialog::AdoptOrphan {
                        path: path.display().to_string(),
                        text: String::new(),
                    };
                }
                ui.add_space(6.0);
            }
            ui.add_space(8.0);
        }

        // "Add a profile" row.
        let (_, rect) = ui.allocate_space(Vec2::new(w, 38.0));
        let r = hit(ui, rect, "addrow");
        if r.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(CARD_R), p.card);
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            format!("{}  Add a profile", ph::PLUS),
            font(13.0),
            if r.hovered() { p.fg } else { p.muted },
        );
        if r.clicked() {
            self.form.color = self.store.profiles.len() % theme::COLOR_PRESETS.len();
            self.form.icon = self.store.profiles.len() % theme::ICON_LABELS.len();
            self.tab = Tab::NewProfile;
        }

        ui.add_space(14.0);

        // Past a handful of parallel instances, a warning. Never a block.
        let open = self.launcher.active_count();
        if open > 4 {
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(format!(
                    "{open} Claude instances are running in parallel. Beyond a few, performance and stability may degrade."
                ))
                .size(11.5)
                .color(p.err),
            );
        }
        ui.add_space(8.0);
    }

    fn profile_card(&mut self, ui: &mut egui::Ui, p: &Palette, id: &str) {
        let Some(prof) = self.profile(id).cloned() else {
            return;
        };
        let w = ui.available_width();
        let extra = self.usage_height(id);
        let (_, rect) = ui.allocate_space(Vec2::new(w, 60.0 + extra));
        ui.painter()
            .rect_filled(rect, CornerRadius::same(CARD_R), p.card);
        // The top 60 points hold what the card always had; the usage, when
        // known, sits underneath.
        let top = Rect::from_min_size(rect.min, Vec2::new(w, 60.0));
        if extra > 0.0 {
            let strip = Rect::from_min_max(
                Pos2::new(rect.left() + 14.0, top.bottom() - 2.0),
                Pos2::new(rect.right() - 14.0, rect.bottom() - 6.0),
            );
            self.usage_strip(ui, p, id, strip);
        }

        let running = self.launcher.is_running(id);
        let state = self.launcher.state(id);

        let tile = Rect::from_min_size(
            Pos2::new(rect.left() + 14.0, top.center().y - 19.0),
            Vec2::splat(38.0),
        );
        ui.painter().rect_filled(
            tile,
            CornerRadius::same(9),
            theme::preset_bg(prof.color_index),
        );
        theme::draw_icon(
            ui.painter(),
            tile.shrink(9.0),
            prof.icon_index,
            theme::preset_fg(prof.color_index),
        );
        if running {
            let dot = Pos2::new(tile.right() - 3.0, tile.bottom() - 3.0);
            ui.painter()
                .circle_filled(dot, 5.5, theme::frame_tint(prof.color_index));
            ui.painter()
                .circle_stroke(dot, 5.5, Stroke::new(1.5, p.card));
        }

        let name_x = tile.right() + 14.0;
        let name_galley =
            ui.painter()
                .layout_no_wrap(prof.name.clone(), FontId::proportional(14.0), p.fg);
        let name_w = name_galley.size().x;
        let name_pos = Pos2::new(name_x, top.center().y - 17.0);
        let name_mid_y = name_pos.y + name_galley.mesh_bounds.center().y;
        ui.painter().galley(name_pos, name_galley, p.fg);

        // The hotkey, when there is one, beside the name.
        if !prof.hotkey.trim().is_empty() {
            ui.painter().text(
                Pos2::new(name_x + name_w + 10.0, name_mid_y),
                Align2::LEFT_CENTER,
                format!("{}  {}", ph::KEYBOARD, prof.hotkey.trim()),
                font(11.0),
                p.dim,
            );
        }

        // The status line follows what Claude is really doing. Its close
        // button only hides the window (measured), so a closed window reads
        // as "in the background" rather than pretending it stopped.
        let (status, status_col) = match state {
            InstanceState::Open => (format!("{}  Running", ph::CIRCLE), p.fg),
            InstanceState::Background => {
                (format!("{}  Hidden, still running", ph::EYE_SLASH), p.muted)
            }
            InstanceState::Stopped => ("Stopped".to_string(), p.muted),
        };
        ui.painter().text(
            Pos2::new(name_x, top.center().y + 5.0),
            Align2::LEFT_TOP,
            status,
            font(12.0),
            status_col,
        );

        // "…" opens the options as a real pop-up menu, anchored under the
        // button, drawn above everything and closed by a click outside it.
        let more = Rect::from_min_size(
            Pos2::new(rect.right() - 14.0 - 36.0, top.center().y - 16.0),
            Vec2::new(36.0, 32.0),
        );
        let more_r = pill(ui, more, ph::DOTS_THREE, Some(p.bg), Some(p.border), p.fg, 18.0);
        let more_r = name(more_r, &format!("More options for {}", prof.name)).on_hover_text("More options");
        let mut popup = egui::Popup::menu(&more_r);
        if self.shot_wants("menu") && self.store.profiles.first().map(|f| f.id == id).unwrap_or(false) {
            popup = popup.open_memory(egui::SetOpenCommand::Bool(true));
        }
        popup
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .align(egui::RectAlign::BOTTOM_END)
            .gap(4.0)
            .frame(menu_frame(p))
            .width(248.0)
            .show(|ui| {
                if self.profile_menu(ui, p, id) {
                    ui.close();
                }
            });

        if running {
            let stop = Rect::from_min_size(
                Pos2::new(more.left() - 8.0 - 86.0, top.center().y - 16.0),
                Vec2::new(86.0, 32.0),
            );
            if pill(ui, stop, &format!("{}  Stop", ph::STOP), Some(p.bg), Some(p.border), p.fg, 13.0)
                .on_hover_text("Quit this Claude completely")
                .clicked()
            {
                self.stop(id);
            }
            let label = if state == InstanceState::Background {
                format!("{}  Show window", ph::APP_WINDOW)
            } else {
                format!("{}  Bring to front", ph::ARROW_SQUARE_OUT)
            };
            let front = Rect::from_min_size(
                Pos2::new(stop.left() - 8.0 - 136.0, top.center().y - 16.0),
                Vec2::new(136.0, 32.0),
            );
            if pill(ui, front, &label, Some(p.accent), None, p.on_accent, 13.0).clicked() {
                self.focus(id);
            }
        } else {
            let launch = Rect::from_min_size(
                Pos2::new(more.left() - 8.0 - 136.0, top.center().y - 16.0),
                Vec2::new(136.0, 32.0),
            );
            if pill(
                ui,
                launch,
                &format!("{}  Open an instance", ph::PLAY),
                Some(p.accent),
                None,
                p.on_accent,
                13.0,
            )
            .clicked()
            {
                self.launch(id);
            }
        }
    }

    // ------------------------------------------------------- new profile

    pub(super) fn new_profile_page(&mut self, ui: &mut egui::Ui, p: &Palette) {
        ui.label(egui::RichText::new("Create a profile").size(15.0).color(p.fg));
        ui.add_space(2.0);
        hint(
            ui,
            p,
            "Each profile is its own Claude Desktop, with its own account and its own data folder.",
        );
        ui.add_space(12.0);

        ui.label(egui::RichText::new("Profile name").size(12.5).color(p.muted));
        ui.add_space(3.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.form.name)
                .hint_text("e.g. Work, Personal, Client A")
                .desired_width(f32::INFINITY),
        );
        let names = self.existing_names(None);
        let check = model::check_name(&self.form.name, &names);
        let col = match check {
            NameCheck::Ok => theme::rgb(0x4CAF50),
            NameCheck::Empty => p.dim,
            _ => p.err,
        };
        ui.add_space(3.0);
        ui.label(
            egui::RichText::new(model::name_message(check))
                .size(11.5)
                .color(col),
        );
        ui.add_space(3.0);
        hint(
            ui,
            p,
            "Only letters, numbers, spaces and dashes. 2 to 30 characters.",
        );

        ui.add_space(14.0);
        ui.label(egui::RichText::new("Colour").size(12.5).color(p.muted));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for i in 0..theme::COLOR_PRESETS.len() {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                let r = hit(ui, rect, "swatch");
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(7), theme::preset_bg(i));
                ui.painter()
                    .rect_filled(rect.shrink(8.0), CornerRadius::same(4), theme::preset_fg(i));
                if self.form.color == i {
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(7),
                        Stroke::new(2.0, p.accent),
                        StrokeKind::Inside,
                    );
                }
                if r.clicked() {
                    self.form.color = i;
                }
                if r.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
        });

        ui.add_space(12.0);
        ui.label(egui::RichText::new("Mark").size(12.5).color(p.muted));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for i in 0..theme::ICON_LABELS.len() {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                let r = hit(ui, rect, "iconpick");
                ui.painter().rect_filled(rect, CornerRadius::same(7), p.card);
                theme::draw_icon(ui.painter(), rect.shrink(7.0), i, p.fg);
                if self.form.icon == i {
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(7),
                        Stroke::new(2.0, p.accent),
                        StrokeKind::Inside,
                    );
                }
                if r.clicked() {
                    self.form.icon = i;
                }
                if r.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
        });

        ui.add_space(14.0);
        ui.label(
            egui::RichText::new("Existing data folder (optional)")
                .size(12.5)
                .color(p.muted),
        );
        ui.add_space(3.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.form.data_dir)
                .hint_text("Leave empty to use a new folder")
                .desired_width(f32::INFINITY),
        );

        ui.add_space(12.0);
        ui.label(egui::RichText::new("Copy settings from").size(12.5).color(p.muted));
        ui.add_space(3.0);
        let current = self
            .form
            .seed_from
            .as_ref()
            .and_then(|id| self.profile(id).map(|x| x.name.clone()))
            .unwrap_or_else(|| "None (blank profile)".to_string());
        let choices: Vec<(String, String)> = self
            .store
            .profiles
            .iter()
            .map(|x| (x.id.clone(), x.name.clone()))
            .collect();
        let combo_w = (ui.available_width() - 8.0).max(120.0);
        egui::ComboBox::from_id_salt("seedfrom")
            .selected_text(current)
            .width(combo_w)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(self.form.seed_from.is_none(), "None (blank profile)")
                    .clicked()
                {
                    self.form.seed_from = None;
                }
                for (id, name) in choices {
                    if ui
                        .selectable_label(self.form.seed_from.as_deref() == Some(&id), name)
                        .clicked()
                    {
                        self.form.seed_from = Some(id);
                    }
                }
            });
        ui.add_space(3.0);
        hint(
            ui,
            p,
            "Copies the MCP servers to the new profile. The account and conversations are never copied: the new profile starts signed out.",
        );

        ui.add_space(16.0);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(122.0, 32.0), Sense::hover());
            let enabled = check == NameCheck::Ok;
            let fill = if enabled { p.accent } else { p.border };
            let text_col = if enabled { p.on_accent } else { p.dim };
            if pill(ui, rect, "Create profile", Some(fill), None, text_col, 13.0).clicked() && enabled
            {
                self.create_profile();
            }
            let (rect2, _) = ui.allocate_exact_size(Vec2::new(90.0, 32.0), Sense::hover());
            if pill(ui, rect2, "Cancel", None, Some(p.border), p.fg, 13.0).clicked() {
                self.form = Default::default();
                self.tab = Tab::Profiles;
            }
        });
        ui.add_space(8.0);
    }
}
