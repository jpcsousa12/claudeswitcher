//! The per-profile options menu, the modal dialogs and the little note that
//! slides in after an action. Icons are Phosphor (MIT, phosphoricons.com).

use eframe::egui::{self, Align2, Color32, CornerRadius, Pos2, Sense, Stroke, StrokeKind, Vec2};
use egui_phosphor::regular as ph;

use super::widgets::{hit, menu_row, menu_separator, menu_toggle};
use super::{PAD, STATUS_H};
use crate::model::{self, NameCheck};
use crate::theme::{self, Palette};
use crate::{hotkeys, launcher, App, Dialog, REPO_URL};

impl App {
    /// The contents of a profile's "…" menu. Returns true when an item was
    /// chosen and the menu should close; the switches leave it open so several
    /// can be flipped in a row.
    pub(super) fn profile_menu(&mut self, ui: &mut egui::Ui, p: &Palette, id: &str) -> bool {
        let Some(prof) = self.profile(id).cloned() else {
            return true;
        };
        // Rows sit flush; each one carries its own padding.
        ui.spacing_mut().item_spacing.y = 0.0;
        let running = self.launcher.is_running(id);
        let mut action: Option<&'static str> = None;

        if running {
            if menu_row(ui, p, ph::ARROW_SQUARE_OUT, "Bring to front", p.fg).clicked() {
                action = Some("focus");
            }
            if menu_row(ui, p, ph::ARROWS_CLOCKWISE, "Close and relaunch", p.fg).clicked() {
                action = Some("relaunch");
            }
            if menu_row(ui, p, ph::STOP, "Stop instance", p.fg).clicked() {
                action = Some("stop");
            }
        } else if menu_row(ui, p, ph::PLAY, "Open an instance", p.fg).clicked() {
            action = Some("launch");
        }
        menu_separator(ui, p);
        if menu_row(ui, p, ph::PENCIL_SIMPLE, "Rename…", p.fg).clicked() {
            action = Some("rename");
        }
        if menu_row(ui, p, ph::PALETTE, "Colour and mark…", p.fg).clicked() {
            action = Some("edit");
        }
        if menu_row(ui, p, ph::KEYBOARD, "Global hotkey…", p.fg).clicked() {
            action = Some("hotkey");
        }
        if menu_row(ui, p, ph::PLUGS, "MCP servers…", p.fg).clicked() {
            action = Some("mcp");
        }
        menu_separator(ui, p);

        let mut p2 = prof.clone();
        let mut any = false;
        any |= menu_toggle(ui, p, ph::POWER, "Launch at startup", &mut p2.auto_launch);
        any |= menu_toggle(ui, p, ph::ARROW_CLOCKWISE, "Restart on crash", &mut p2.auto_restart);
        if any {
            if let Some(target) = self.profile_mut(id) {
                *target = p2;
            }
            self.persist();
        }

        menu_separator(ui, p);
        if menu_row(ui, p, ph::TERMINAL_WINDOW, "Open terminal here", p.fg).clicked() {
            action = Some("terminal");
        }
        if menu_row(ui, p, ph::FOLDER_OPEN, "Data folder", p.fg).clicked() {
            action = Some("folder");
        }
        menu_separator(ui, p);
        if menu_row(ui, p, ph::TRASH, "Delete profile", p.err).clicked() {
            action = Some("delete");
        }

        let Some(a) = action else {
            return false;
        };
        let id = id.to_string();
        match a {
            "focus" => self.focus(&id),
            "relaunch" => self.relaunch(&id),
            "stop" => self.stop(&id),
            "launch" => self.launch(&id),
            "rename" => {
                self.dialog = Dialog::Rename {
                    id,
                    text: prof.name.clone(),
                }
            }
            "edit" => {
                self.dialog = Dialog::Edit {
                    id,
                    color: prof.color_index,
                    icon: prof.icon_index,
                }
            }
            "hotkey" => {
                self.dialog = Dialog::HotKey {
                    id,
                    text: prof.hotkey.clone(),
                    error: String::new(),
                }
            }
            "mcp" => {
                self.dialog = Dialog::Mcp {
                    id,
                    text: prof.mcp_servers_json.clone(),
                    error: String::new(),
                }
            }
            "terminal" => launcher::open_terminal(&prof.user_data_dir()),
            "folder" => launcher::open_folder(&prof.user_data_dir()),
            "delete" => self.dialog = Dialog::ConfirmDelete { id },
            _ => {}
        }
        true
    }

    pub(super) fn modals(&mut self, ctx: &egui::Context, p: &Palette) {
        let dialog = self.dialog.clone();
        if dialog == Dialog::None {
            return;
        }

        egui::Area::new(egui::Id::unique("dim"))
            .order(egui::Order::Middle)
            .fixed_pos(Pos2::ZERO)
            .show(ctx, |ui| {
                let screen = ui.ctx().input(|i| i.viewport_rect());
                ui.painter()
                    .rect_filled(screen, CornerRadius::ZERO, Color32::from_black_alpha(130));
            });

        let mut next = dialog.clone();
        let mut close = false;

        let title = match &dialog {
            Dialog::Rename { .. } => "Rename profile",
            Dialog::ConfirmDelete { .. } => "Delete this profile?",
            Dialog::ConfirmDeleteDir { .. } => "Delete this folder?",
            Dialog::HotKey { .. } => "Global hotkey",
            Dialog::Mcp { .. } => "MCP servers",
            Dialog::Edit { .. } => "Colour and mark",
            Dialog::AdoptOrphan { .. } => "Create a profile for this folder",
            Dialog::LaunchFailed { title, .. } => title.as_str(),
            Dialog::Help => "Help",
            Dialog::Diagnostics { .. } => "Diagnostics",
            Dialog::ImportExport { .. } => "Profiles file",
            Dialog::None => "",
        };

        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                egui::Frame::new()
                    .fill(p.card)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(ctx, |ui| {
                ui.set_width(400.0);
                match &mut next {
                    Dialog::Rename { id, text } => {
                        ui.add(egui::TextEdit::singleline(text).desired_width(f32::INFINITY));
                        let names = self.existing_names(Some(id));
                        let check = model::check_name(text, &names);
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(model::name_message(check))
                                .size(11.5)
                                .color(if check == NameCheck::Ok { p.dim } else { p.err }),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Save").clicked() && check == NameCheck::Ok {
                                let newname = text.trim().to_string();
                                if let Some(pr) = self.profile_mut(id) {
                                    pr.name = newname;
                                }
                                self.persist();
                                close = true;
                            }
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::ConfirmDelete { id } => {
                        let name = self.profile(id).map(|x| x.name.clone()).unwrap_or_default();
                        ui.label(
                            egui::RichText::new(format!(
                                "Profile \"{name}\" will be removed. Claude data remains in its folder."
                            ))
                            .size(12.5)
                            .color(p.fg),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Delete").clicked() {
                                let id = id.clone();
                                self.delete_profile(&id);
                                close = true;
                            }
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::ConfirmDeleteDir { path } => {
                        ui.label(
                            egui::RichText::new(format!(
                                "The folder \"{path}\" and all its data will be permanently deleted. This action cannot be undone."
                            ))
                            .size(12.5)
                            .color(p.fg),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Delete").clicked() {
                                match std::fs::remove_dir_all(std::path::Path::new(path)) {
                                    Ok(()) => self.note("Folder deleted."),
                                    Err(e) => self.note(format!("Could not delete the folder: {e}")),
                                }
                                self.orphans = model::orphan_data_dirs(&self.store.profiles);
                                close = true;
                            }
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::HotKey { id, text, error } => {
                        ui.label(
                            egui::RichText::new(
                                "A key combination that opens this profile, or brings it to the front, from any application.",
                            )
                            .size(11.5)
                            .color(p.dim),
                        );
                        ui.add_space(6.0);
                        ui.add(
                            egui::TextEdit::singleline(text)
                                .hint_text(if cfg!(target_os = "macos") { "Cmd+Alt+1" } else { "Ctrl+Alt+1" })
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(if cfg!(target_os = "macos") {
                                "Modifiers: Cmd, Ctrl, Alt (Option), Shift. Keys: A-Z, 0-9, F1-F12."
                            } else {
                                "Modifiers: Ctrl, Alt, Shift, Win. Keys: A-Z, 0-9, F1-F12."
                            })
                            .size(11.0)
                            .color(p.dim),
                        );
                        if !self.hotkeys.available() {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new("Global hotkeys are not available on this system.")
                                    .size(11.0)
                                    .color(p.err),
                            );
                        }
                        if !error.is_empty() {
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(error.clone()).size(11.5).color(p.err));
                        }
                        ui.add_space(10.0);
                        let mut save_now = false;
                        let mut clear_now = false;
                        ui.horizontal(|ui| {
                            if ui.button("Save").clicked() {
                                save_now = true;
                            }
                            if ui.button("Clear").clicked() {
                                clear_now = true;
                            }
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                        });
                        if clear_now {
                            if let Some(pr) = self.profile_mut(id) {
                                pr.hotkey.clear();
                            }
                            self.persist();
                            self.sync_hotkeys();
                            close = true;
                        } else if save_now {
                            let v = text.trim().to_string();
                            match hotkeys::parse(&v) {
                                Ok(_) => {
                                    let clash = self
                                        .store
                                        .profiles
                                        .iter()
                                        .any(|o| o.id != *id && o.hotkey.trim().eq_ignore_ascii_case(&v));
                                    if clash {
                                        *error = "Another profile already uses that combination.".into();
                                    } else {
                                        if let Some(pr) = self.profile_mut(id) {
                                            pr.hotkey = v;
                                        }
                                        self.persist();
                                        let problems = self.hotkeys.sync(&self.store.profiles);
                                        if let Some(first) = problems.first() {
                                            self.note(format!("Hotkey not registered: {first}"));
                                        }
                                        close = true;
                                    }
                                }
                                Err(e) => *error = e,
                            }
                        }
                    }
                    Dialog::Mcp { id, text, error } => {
                        ui.label(
                            egui::RichText::new(
                                "Edit this profile's MCP servers (JSON). Only the \"mcpServers\" block of its claude_desktop_config.json is changed; the rest of the file is kept. Claude reads it the next time the profile opens.",
                            )
                            .size(11.5)
                            .color(p.dim),
                        );
                        ui.add_space(6.0);
                        ui.add(
                            egui::TextEdit::multiline(text)
                                .desired_rows(8)
                                .code_editor()
                                .desired_width(f32::INFINITY),
                        );
                        if !error.is_empty() {
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(error.clone()).size(11.5).color(p.err));
                        }
                        ui.add_space(10.0);
                        let mut save_now = false;
                        ui.horizontal(|ui| {
                            if ui.button("Save").clicked() {
                                save_now = true;
                            }
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                        });
                        if save_now {
                            match serde_json::from_str::<serde_json::Value>(text) {
                                Ok(v) if v.is_object() && v.get("mcpServers").map(|m| m.is_object()).unwrap_or(false) => {
                                    let body = text.clone();
                                    if let Some(pr) = self.profile_mut(id) {
                                        pr.mcp_servers_json = body;
                                    }
                                    self.persist();
                                    let written = self.profile(id).map(|pr| pr.write_mcp_config());
                                    match written {
                                        Some(Err(e)) => *error = format!("Saved here, but not written to Claude's config: {e}"),
                                        _ => {
                                            let running = self.launcher.is_running(id);
                                            self.note(if running {
                                                "MCP servers saved. Close and relaunch the profile to apply them."
                                            } else {
                                                "MCP servers saved."
                                            });
                                            close = true;
                                        }
                                    }
                                }
                                Ok(_) => *error = "The JSON must be an object with an \"mcpServers\" object inside it.".into(),
                                Err(e) => *error = format!("Invalid JSON: {e}"),
                            }
                        }
                    }
                    Dialog::Edit { id, color, icon } => {
                        ui.label(egui::RichText::new("Colour").size(12.0).color(p.muted));
                        ui.horizontal(|ui| {
                            for i in 0..theme::COLOR_PRESETS.len() {
                                let (rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                                let r = hit(ui, rect, "ec");
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(6),
                                    theme::preset_bg(i),
                                );
                                ui.painter().rect_filled(
                                    rect.shrink(8.0),
                                    CornerRadius::same(3),
                                    theme::preset_fg(i),
                                );
                                if *color == i {
                                    ui.painter().rect_stroke(
                                        rect,
                                        CornerRadius::same(6),
                                        Stroke::new(2.0, p.accent),
                                        StrokeKind::Inside,
                                    );
                                }
                                if r.clicked() {
                                    *color = i;
                                }
                            }
                        });
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Mark").size(12.0).color(p.muted));
                        ui.horizontal_wrapped(|ui| {
                            for i in 0..theme::ICON_LABELS.len() {
                                let (rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                                let r = hit(ui, rect, "ei");
                                ui.painter()
                                    .rect_filled(rect, CornerRadius::same(6), p.bubble);
                                theme::draw_icon(ui.painter(), rect.shrink(7.0), i, p.fg);
                                if *icon == i {
                                    ui.painter().rect_stroke(
                                        rect,
                                        CornerRadius::same(6),
                                        Stroke::new(2.0, p.accent),
                                        StrokeKind::Inside,
                                    );
                                }
                                if r.clicked() {
                                    *icon = i;
                                }
                            }
                        });
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Save").clicked() {
                                let (c, ic) = (*color, *icon);
                                if let Some(pr) = self.profile_mut(id) {
                                    pr.color_index = c;
                                    pr.icon_index = ic;
                                }
                                self.persist();
                                close = true;
                            }
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::AdoptOrphan { path, text } => {
                        ui.label(
                            egui::RichText::new(format!("Folder: {path}"))
                                .size(11.5)
                                .color(p.dim),
                        );
                        ui.add_space(6.0);
                        ui.add(
                            egui::TextEdit::singleline(text)
                                .hint_text("Profile name")
                                .desired_width(f32::INFINITY),
                        );
                        let names = self.existing_names(None);
                        let check = model::check_name(text, &names);
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(model::name_message(check))
                                .size(11.5)
                                .color(if check == NameCheck::Ok { p.dim } else { p.err }),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Create").clicked() && check == NameCheck::Ok {
                                let n = self.store.profiles.len();
                                let mut pr = model::Profile::new(
                                    text.trim(),
                                    n % theme::COLOR_PRESETS.len(),
                                    n % theme::ICON_LABELS.len(),
                                );
                                pr.custom_data_dir = path.clone();
                                self.store.profiles.push(pr);
                                self.persist();
                                self.orphans = model::orphan_data_dirs(&self.store.profiles);
                                close = true;
                            }
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::LaunchFailed { body, .. } => {
                        ui.label(egui::RichText::new(body.clone()).size(12.5).color(p.fg));
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Close").clicked() {
                                close = true;
                            }
                            if ui.button("Copy diagnostics").clicked() {
                                let text = self.diagnostics();
                                ui.ctx().copy_text(text);
                                self.note("Diagnostics copied.");
                            }
                        });
                    }
                    Dialog::Help => {
                        ui.label(
                            egui::RichText::new("What this manager does")
                                .size(13.0)
                                .color(p.fg),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(
                                "Each profile opens Claude Desktop with its own data folder, so several accounts can be signed in at the same time. Use Stop to close one: Claude's own close button often just hides the window.",
                            )
                            .size(12.0)
                            .color(p.muted),
                        );
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("What changed from the paid original")
                                .size(13.0)
                                .color(p.fg),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "The original kept {} profile open at a time for free and closed the extra ones after {} minutes; {} profiles needed the $10 tier and unlimited needed $30. Here there is no cap, no countdown and no key, and automatic backup, which was part of the top tier, is included.",
                                model::removed_limits::FREE_MAX_PARALLEL,
                                model::removed_limits::GRACE_MINUTES,
                                model::removed_limits::STANDARD_MAX_PARALLEL
                            ))
                            .size(12.0)
                            .color(p.muted),
                        );
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("Questions, problems, ideas")
                                .size(13.0)
                                .color(p.fg),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(
                                "Open an issue on GitHub. Paste the diagnostics from the Settings page: they hold no passwords and no conversation content.",
                            )
                            .size(12.0)
                            .color(p.muted),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Open GitHub").clicked() {
                                launcher::open_url(&format!("{REPO_URL}/issues"));
                            }
                            if ui.button("Close").clicked() {
                                close = true;
                            }
                        });
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(
                                "An independent project. Not made, approved or sponsored by Anthropic.",
                            )
                            .size(10.5)
                            .color(p.dim),
                        );
                    }
                    Dialog::Diagnostics { text } => {
                        ui.add(
                            egui::TextEdit::multiline(text)
                                .desired_rows(12)
                                .code_editor()
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button("Copy").clicked() {
                                ui.ctx().copy_text(text.clone());
                                self.note("Diagnostics copied.");
                            }
                            if ui.button("Close").clicked() {
                                close = true;
                            }
                        });
                    }
                    Dialog::ImportExport { text, note } => {
                        ui.label(egui::RichText::new(note.clone()).size(11.5).color(p.dim));
                        ui.add_space(6.0);
                        ui.add(
                            egui::TextEdit::multiline(text)
                                .desired_rows(10)
                                .code_editor()
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(8.0);
                        let mut do_import = false;
                        ui.horizontal(|ui| {
                            if ui.button("Copy").clicked() {
                                ui.ctx().copy_text(text.clone());
                                self.note("Copied.");
                            }
                            if ui.button("Import").clicked() {
                                do_import = true;
                            }
                            if ui.button("Close").clicked() {
                                close = true;
                            }
                        });
                        if do_import {
                            match self.import_profiles(text) {
                                Ok(0) => *note = "No new profile to import.".into(),
                                Ok(n) => {
                                    self.note(format!("{n} profile(s) imported."));
                                    close = true;
                                }
                                Err(e) => *note = e,
                            }
                        }
                    }
                    Dialog::None => {}
                }
            });

        self.dialog = if close { Dialog::None } else { next };
    }

    pub(super) fn toast_layer(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some((text, at)) = self.toast.clone() else {
            return;
        };
        if at.elapsed().as_secs_f32() > 4.0 {
            self.toast = None;
            return;
        }
        let screen = ctx.input(|i| i.viewport_rect());
        egui::Area::new(egui::Id::unique("toast"))
            .order(egui::Order::Tooltip)
            .fixed_pos(Pos2::new(
                screen.left() + PAD,
                screen.bottom() - STATUS_H - 46.0,
            ))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(p.card)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new(text).size(12.0).color(p.fg));
                    });
            });
    }
}
