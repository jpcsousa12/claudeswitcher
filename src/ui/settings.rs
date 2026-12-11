//! The Settings page: backup, Claude Desktop location, startup, profiles
//! file, diagnostics, contact.

use eframe::egui::{self, Align2, CornerRadius, FontId, Pos2, Sense, Stroke, StrokeKind, Vec2};

use super::widgets::{font, hint, pill, section};
use super::CARD_R;
use crate::theme::Palette;
use crate::{launcher, model, startup, App, Dialog, APP_VERSION, REPO_URL};
use crate::update::Status;

/// What a button on this page asked for. Collected while drawing, carried out
/// afterwards, so the settings being edited stay borrowed only once.
#[derive(Default)]
struct Intents {
    backup_now: bool,
    scan_now: bool,
    open_backup_folder: bool,
    export: bool,
    import: bool,
    redetect: bool,
    copy_diag: bool,
    open_diag: bool,
    contact: bool,
    startup_changed: bool,
    refresh_usage: bool,
    test_notify: bool,
    check_update: bool,
    install_update: Option<crate::update::Release>,
    open_release: Option<String>,
}

impl App {
    pub(super) fn settings_page(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let w = ui.available_width();
        let mut it = Intents::default();

        // --- what this app is -----------------------------------------------
        let (_, card) = ui.allocate_space(Vec2::new(w, 78.0));
        ui.painter()
            .rect_filled(card, CornerRadius::same(CARD_R), p.card);
        ui.painter().rect_stroke(
            card,
            CornerRadius::same(CARD_R),
            Stroke::new(1.0, p.accent.gamma_multiply(0.6)),
            StrokeKind::Inside,
        );
        ui.painter().text(
            Pos2::new(card.left() + 14.0, card.top() + 11.0),
            Align2::LEFT_TOP,
            "Free and open source",
            FontId::proportional(14.0),
            p.accent,
        );
        ui.painter().text(
            Pos2::new(card.left() + 14.0, card.top() + 33.0),
            Align2::LEFT_TOP,
            "As many profiles open at once as you like, with no time limit and no key to enter.",
            font(11.5),
            p.fg,
        );
        ui.painter().text(
            Pos2::new(card.left() + 14.0, card.top() + 52.0),
            Align2::LEFT_TOP,
            "Licensed under the EUPL-1.2. Automatic backup included.",
            font(11.5),
            p.dim,
        );
        ui.add_space(16.0);

        let mut s = self.store.settings.clone();
        let mut changed = false;

        // --- Backup ---------------------------------------------------------
        section(ui, p, "Backup and export");
        changed |= ui
            .checkbox(
                &mut s.backup_enabled,
                egui::RichText::new("Back up automatically, once a day").size(12.5),
            )
            .changed();
        hint(
            ui,
            p,
            "What is copied: Claude Code conversations and memory, Cowork sessions with the files you dropped in and the files they produced, and the profile's settings (MCP servers). Nothing in Claude is ever changed or deleted, and a copy is never deleted when Claude deletes the file it came from. Nothing used to sign in is ever copied.",
        );
        hint(
            ui,
            p,
            &format!(
                "Claude Code deletes sessions inactive for {} days by default.",
                model::CLAUDE_CODE_RETENTION_DAYS
            ),
        );
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Folder").size(12.0).color(p.muted));
            let avail = (ui.available_width() - 10.0).max(80.0);
            changed |= ui
                .add(egui::TextEdit::singleline(&mut s.backup_destination).desired_width(avail))
                .changed();
        });
        hint(
            ui,
            p,
            "Preferably an external drive or a synced folder: a copy on the same drive does not protect you from a computer failure.",
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let (r1, _) = ui.allocate_exact_size(Vec2::new(110.0, 30.0), Sense::hover());
            it.backup_now |=
                pill(ui, r1, "Back up now", Some(p.accent), None, p.on_accent, 12.5).clicked();
            let (r2, _) = ui.allocate_exact_size(Vec2::new(130.0, 30.0), Sense::hover());
            it.scan_now |=
                pill(ui, r2, "Check what's there", None, Some(p.border), p.fg, 12.5).clicked();
            let (r3, _) = ui.allocate_exact_size(Vec2::new(96.0, 30.0), Sense::hover());
            it.open_backup_folder |=
                pill(ui, r3, "Open folder", None, Some(p.border), p.fg, 12.5).clicked();
        });
        ui.add_space(4.0);
        if self.backup_rx.is_some() {
            ui.label(egui::RichText::new("Backing up…").size(11.5).color(p.muted));
        } else if self.store.settings.backup_last_summary.is_empty() {
            ui.label(egui::RichText::new("No backup yet.").size(11.5).color(p.dim));
        } else {
            let failed = self.store.settings.backup_last_failed;
            let text = format!("Last backup: {}", self.store.settings.backup_last_summary);
            ui.label(
                egui::RichText::new(text)
                    .size(11.5)
                    .color(if failed { p.err } else { p.muted }),
            );
        }
        for sc in self.scan.clone() {
            ui.label(
                egui::RichText::new(format!(
                    "{}: {} files exist only on this computer ({})",
                    sc.profile_name,
                    sc.files,
                    model::human_bytes(sc.bytes)
                ))
                .size(11.0)
                .color(p.dim),
            );
        }

        // --- Claude Desktop location -------------------------------------------
        ui.add_space(12.0);
        section(ui, p, "Claude Desktop");
        let found = self
            .launcher
            .claude_path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "Not found on this computer.".into());
        ui.label(egui::RichText::new(found).size(11.5).color(p.muted));
        hint(
            ui,
            p,
            "Looked up again each time the app starts, so a Claude update is picked up by itself.",
        );
        ui.add_space(4.0);
        let (rd, _) = ui.allocate_exact_size(Vec2::new(92.0, 30.0), Sense::hover());
        it.redetect |= pill(ui, rd, "Re-detect", None, Some(p.border), p.fg, 12.5).clicked();

        // --- Startup ----------------------------------------------------------
        ui.add_space(12.0);
        section(ui, p, "General");
        if ui
            .checkbox(
                &mut s.start_with_system,
                egui::RichText::new(startup::label()).size(12.5),
            )
            .changed()
        {
            changed = true;
            it.startup_changed = true;
        }
        hint(ui, p, "Starts the app when your session opens. Profiles marked \"Launch at startup\" then open with it.");
        // No appearance switch here: the window follows the system's light or
        // dark setting. No statistics switch either: the app reports nothing
        // about itself to anyone.

        // --- Updates -------------------------------------------------------------
        ui.add_space(12.0);
        section(ui, p, "Updates");
        let (line, col) = match &self.update {
            Status::Idle => (format!("This is version {APP_VERSION}."), p.dim),
            Status::Checking => ("Asking GitHub for the latest version…".into(), p.dim),
            Status::UpToDate => (format!("Version {APP_VERSION} is the latest."), p.dim),
            Status::Available(r) => (
                format!("Version {} is out. You have {APP_VERSION}.", r.version),
                p.accent,
            ),
            Status::Installing(what) => (what.clone(), p.accent),
            Status::Restarting => ("Restarting on the new version…".into(), p.accent),
            Status::Failed(e) => (format!("Could not update: {e}."), p.fg),
        };
        ui.label(egui::RichText::new(line).size(12.5).color(col));
        ui.add_space(4.0);
        let busy = matches!(
            self.update,
            Status::Checking | Status::Installing(_) | Status::Restarting
        );
        ui.horizontal(|ui| match &self.update {
            Status::Available(r) => {
                let label = format!("Update to {}", r.version);
                let (r1, _) = ui.allocate_exact_size(Vec2::new(130.0, 30.0), Sense::hover());
                if pill(ui, r1, &label, Some(p.accent), None, p.on_accent, 12.5).clicked() {
                    it.install_update = Some(r.clone());
                }
                let (r2, _) = ui.allocate_exact_size(Vec2::new(120.0, 30.0), Sense::hover());
                if pill(ui, r2, "What's new", None, Some(p.border), p.fg, 12.5).clicked() {
                    it.open_release = Some(r.page.clone());
                }
            }
            _ => {
                let (r1, _) = ui.allocate_exact_size(Vec2::new(150.0, 30.0), Sense::hover());
                let text_col = if busy { p.dim } else { p.fg };
                it.check_update |=
                    pill(ui, r1, "Check for updates", None, Some(p.border), text_col, 12.5)
                        .clicked()
                        && !busy;
            }
        });
        hint(
            ui,
            p,
            "Asks GitHub for the latest release only when you press the button. The download is checked against the release's checksums, then the app restarts on it. Open profiles stay open.",
        );

        // --- Plan usage ---------------------------------------------------------
        ui.add_space(12.0);
        section(ui, p, "Plan usage");
        if ui
            .checkbox(
                &mut s.show_usage,
                egui::RichText::new("Show each profile's usage and reset times").size(12.5),
            )
            .changed()
        {
            changed = true;
            it.refresh_usage = true;
        }
        if ui
            .checkbox(
                &mut s.usage_notify,
                egui::RichText::new("Notify me when a limit gets close").size(12.5),
            )
            .changed()
        {
            changed = true;
        }
        if ui
            .checkbox(
                &mut s.usage_widget,
                egui::RichText::new("Keep the usage bars on screen, above other windows").size(12.5),
            )
            .changed()
        {
            changed = true;
        }
        hint(
            ui,
            p,
            "Every 5 minutes, each signed-in profile asks claude.ai for its session, weekly and per-model limits, using that profile's own sign-in. Nothing else is sent, and nothing goes anywhere but claude.ai. Notifications come when claude.ai's own warning marks are passed.",
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let (r1, _) = ui.allocate_exact_size(Vec2::new(110.0, 30.0), Sense::hover());
            it.refresh_usage |=
                pill(ui, r1, "Refresh now", None, Some(p.border), p.fg, 12.5).clicked();
            let (r2, _) = ui.allocate_exact_size(Vec2::new(140.0, 30.0), Sense::hover());
            it.test_notify |=
                pill(ui, r2, "Test notification", None, Some(p.border), p.fg, 12.5).clicked();
        });

        // --- Profiles file -------------------------------------------------------
        ui.add_space(12.0);
        section(ui, p, "Profiles file");
        ui.horizontal(|ui| {
            let (r1, _) = ui.allocate_exact_size(Vec2::new(122.0, 30.0), Sense::hover());
            it.export |=
                pill(ui, r1, "Export profiles", None, Some(p.border), p.fg, 12.5).clicked();
            let (r2, _) = ui.allocate_exact_size(Vec2::new(122.0, 30.0), Sense::hover());
            it.import |=
                pill(ui, r2, "Import profiles", None, Some(p.border), p.fg, 12.5).clicked();
        });
        hint(
            ui,
            p,
            "Saves your profiles as text, and loads them back from it. Data folders and sign-ins are not part of it.",
        );

        // --- Diagnostics ---------------------------------------------------------
        ui.add_space(12.0);
        section(ui, p, "Diagnostics");
        ui.horizontal(|ui| {
            let (r1, _) = ui.allocate_exact_size(Vec2::new(132.0, 30.0), Sense::hover());
            it.copy_diag |=
                pill(ui, r1, "Copy diagnostics", None, Some(p.border), p.fg, 12.5).clicked();
            let (r2, _) = ui.allocate_exact_size(Vec2::new(130.0, 30.0), Sense::hover());
            it.open_diag |= pill(ui, r2, "Show diagnostics", None, Some(p.border), p.fg, 12.5).clicked();
        });
        hint(
            ui,
            p,
            "Version, Claude detection, profiles and their state. No passwords, no conversation content.",
        );

        // --- Contact -------------------------------------------------------------
        ui.add_space(10.0);
        let (rc, _) = ui.allocate_exact_size(Vec2::new(150.0, 30.0), Sense::hover());
        it.contact |= pill(ui, rc, "Report a problem", None, Some(p.border), p.fg, 12.5).clicked();
        hint(ui, p, "Opens the project's issues page on GitHub.");

        // --- Legal note ----------------------------------------------------------
        ui.add_space(14.0);
        ui.label(
            egui::RichText::new(format!(
                "ClaudeSwitcher {APP_VERSION}. An independent manager; not created, approved or sponsored by Anthropic."
            ))
            .size(10.5)
            .color(p.dim),
        );
        ui.add_space(8.0);

        // Settings first, then anything a button asked for.
        self.store.settings = s;
        if changed {
            self.persist();
        }

        if it.startup_changed {
            let on = self.store.settings.start_with_system;
            match startup::set(on) {
                Ok(()) => self.note(if on {
                    "The app will start when you sign in."
                } else {
                    "The app will no longer start when you sign in."
                }),
                Err(e) => {
                    self.store.settings.start_with_system = !on;
                    self.persist();
                    self.note(format!("Could not change that: {e}"));
                }
            }
        }
        if it.backup_now {
            self.run_backup();
        }
        if it.scan_now {
            self.refresh_scan();
        }
        if it.open_backup_folder {
            let dest = self.store.settings.backup_destination.clone();
            launcher::open_folder(std::path::Path::new(&dest));
        }
        if it.export {
            self.dialog = Dialog::ImportExport {
                text: self.export_profiles(),
                note: "Copy this text somewhere safe. Pasting it back here restores the profiles."
                    .into(),
            };
        }
        if it.import {
            self.dialog = Dialog::ImportExport {
                text: String::new(),
                note: "Paste an exported profiles file here, then press Import.".into(),
            };
        }
        if it.refresh_usage {
            self.refresh_usage();
            if !self.store.settings.show_usage {
                self.usage.clear();
            }
        }
        if it.test_notify {
            crate::usage::notify(
                "ClaudeSwitcher".into(),
                "Notifications work. You will see one like this when a limit gets close.".into(),
            );
        }
        if it.check_update {
            self.check_update();
        }
        if let Some(r) = it.install_update {
            self.install_update(r);
        }
        if let Some(url) = it.open_release {
            launcher::open_url(&url);
        }
        if it.redetect {
            self.redetect_claude();
        }
        if it.copy_diag {
            let text = self.diagnostics();
            ui.ctx().copy_text(text);
            self.note("Diagnostics copied.");
        }
        if it.open_diag {
            self.dialog = Dialog::Diagnostics {
                text: self.diagnostics(),
            };
        }
        if it.contact {
            launcher::open_url(&format!("{REPO_URL}/issues"));
        }
    }
}
