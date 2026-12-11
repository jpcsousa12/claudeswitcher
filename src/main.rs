#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! A manager for several Claude Desktop profiles: each one is a separate
//! Claude Desktop with its own data folder, and any number can be open at
//! once.

mod backup;
mod hotkeys;
mod launcher;
mod model;
mod startup;
mod theme;
mod ui;
mod update;
mod usage;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use eframe::egui;

use launcher::Launcher;
use model::{Profile, Store};

pub const APP_TITLE: &str = "ClaudeSwitcher";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO_URL: &str = "https://github.com/jpcsousa12/claudeswitcher";
pub const WINDOW_SIZE: [f32; 2] = [579.0, 527.0];
/// The usage widget's window.
pub const USAGE_WIDGET_ID: &str = "usage-widget";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Profiles,
    NewProfile,
    Settings,
}

/// Which modal is up, if any.
#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    None,
    Rename { id: String, text: String },
    ConfirmDelete { id: String },
    ConfirmDeleteDir { path: String },
    HotKey { id: String, text: String, error: String },
    Mcp { id: String, text: String, error: String },
    Edit { id: String, color: usize, icon: usize },
    AdoptOrphan { path: String, text: String },
    LaunchFailed { title: String, body: String },
    Help,
    Diagnostics { text: String },
    ImportExport { text: String, note: String },
}

#[derive(Clone, Debug, Default)]
pub struct NewProfileForm {
    pub name: String,
    pub color: usize,
    pub icon: usize,
    pub data_dir: String,
    pub seed_from: Option<String>,
}

pub struct Shot {
    pub path: PathBuf,
    pub frames: u32,
    pub asked: bool,
    /// For checking drop-downs in a picture: `DESK_SHOT_OPEN=menu` opens the
    /// first profile's "…" menu; `light` previews the light appearance.
    pub open: Option<String>,
}

impl App {
    /// True when taking a picture with the named drop-down asked to be open.
    pub fn shot_wants(&self, what: &str) -> bool {
        self.shot
            .as_ref()
            .and_then(|s| s.open.as_deref())
            .map(|o| o == what)
            .unwrap_or(false)
    }
}

pub struct App {
    pub store: Store,
    pub launcher: Launcher,
    pub hotkeys: hotkeys::Hotkeys,
    pub tab: Tab,
    pub dialog: Dialog,
    pub form: NewProfileForm,
    pub toast: Option<(String, Instant)>,
    pub shot: Option<Shot>,
    pub shot_done: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub scan: Vec<backup::ScanResult>,
    pub last_reap: Instant,
    pub orphans: Vec<PathBuf>,
    /// A backup running on its own thread, until its result arrives.
    pub backup_rx: Option<Receiver<Vec<backup::RunResult>>>,
    /// The logo, drawn once and kept on the graphics card.
    pub logo: Option<egui::TextureHandle>,
    /// Light or dark, following the system.
    pub mode: theme::Mode,
    /// The latest plan usage of each profile, by profile id.
    pub usage: HashMap<String, usage::Reading>,
    /// Sign-ins read while each profile was closed, kept in memory so the
    /// usage can still be asked while Claude holds its cookie store shut.
    pub sign_ins: HashMap<String, usage::SignIn>,
    pub usage_rx: Option<Receiver<Vec<usage::Answer>>>,
    pub usage_next: Instant,
    /// The highest warning already sent for each profile and limit.
    pub usage_alerted: HashMap<(String, String), u8>,
    /// Where "Check for updates" stands, and the job working on it.
    pub update: update::Status,
    pub update_rx: Option<Receiver<update::Message>>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, shot: Option<PathBuf>, updated: bool) -> Self {
        let (mut store, unreadable) = model::load_store_reporting();
        if store.profiles.is_empty() {
            // First run: start with one profile to fill in.
            let mut p = Profile::new("Claude Personal", 0, 0);
            p.is_default_profile = true;
            store.profiles.push(p);
        }
        if store.settings.backup_destination.trim().is_empty() {
            store.settings.backup_destination =
                backup::default_destination().display().to_string();
        }
        theme::install_fonts(&cc.egui_ctx);
        let mode = theme::system_mode(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx, mode);

        let launcher = Launcher::new(&store.settings.claude_path);
        if let Some(p) = launcher.claude_path.clone() {
            store.settings.claude_path = p.display().to_string();
        }
        let orphans = model::orphan_data_dirs(&store.profiles);

        let taking_shot = shot.is_some();
        let mut app = Self {
            store,
            launcher,
            hotkeys: hotkeys::Hotkeys::new(),
            tab: Tab::Profiles,
            dialog: Dialog::None,
            form: NewProfileForm {
                color: 1,
                icon: 1,
                ..Default::default()
            },
            toast: None,
            shot: shot.map(|path| Shot {
                path,
                frames: 0,
                asked: false,
                open: std::env::var("DESK_SHOT_OPEN").ok(),
            }),
            shot_done: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            scan: Vec::new(),
            last_reap: Instant::now(),
            orphans,
            backup_rx: None,
            usage: HashMap::new(),
            sign_ins: if taking_shot {
                HashMap::new()
            } else {
                usage::load_sign_ins()
            },
            usage_rx: None,
            usage_next: Instant::now(),
            usage_alerted: HashMap::new(),
            update: update::Status::Idle,
            update_rx: None,
            mode,
            logo: theme::logo_rgba(96).map(|rgba| {
                cc.egui_ctx.load_texture(
                    "logo",
                    egui::ColorImage::from_rgba_unmultiplied([96, 96], &rgba),
                    egui::TextureOptions::LINEAR,
                )
            }),
        };
        app.sync_hotkeys();
        app.persist();
        if let Some(aside) = unreadable {
            app.note(format!(
                "The profiles file could not be read, so it was set aside, not overwritten: {}",
                aside.display()
            ));
        }

        // Screenshots show made-up usage, never the person's own.
        if app.shot.is_some() {
            let now = chrono::Local::now();
            let ids: Vec<String> = app.store.profiles.iter().map(|p| p.id.clone()).collect();
            for (i, id) in ids.into_iter().enumerate() {
                let u = match i {
                    0 => usage::demo(now, 42.0, 17.0, Some(7.0)),
                    _ => usage::demo(now, 81.0, 93.0, None),
                };
                app.usage.insert(id, usage::Reading::Usage(u));
            }
        }

        // `DESK_SHOT_OPEN=updates`: Settings, with a made-up newer release.
        if app.shot_wants("updates") {
            app.tab = Tab::Settings;
            app.update = update::Status::Available(update::demo("9.9.9"));
        }

        // Taking a picture must not start anything.
        if app.shot.is_none() {
            // So notifications carry this app's name and logo.
            std::thread::spawn(usage::register_notifications);
            update::clean_up();
            // Profiles still open from before a restart or an update.
            app.find_open(None);
            // "Launch at startup": open the profiles that asked for it.
            let ids: Vec<String> = app
                .store
                .profiles
                .iter()
                .filter(|p| p.auto_launch)
                .map(|p| p.id.clone())
                .collect();
            // After an update the profiles opened before it are still running.
            if updated {
                app.note(format!("Updated to version {APP_VERSION}."));
            } else {
                for id in ids {
                    app.launch(&id);
                }
            }
        }
        app
    }

    pub fn persist(&self) {
        model::save_store(&self.store);
    }

    pub fn note(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.store.profiles.iter().find(|p| p.id == id)
    }

    pub fn profile_mut(&mut self, id: &str) -> Option<&mut Profile> {
        self.store.profiles.iter_mut().find(|p| p.id == id)
    }

    pub fn existing_names(&self, except: Option<&str>) -> Vec<String> {
        self.store
            .profiles
            .iter()
            .filter(|p| Some(p.id.as_str()) != except)
            .map(|p| p.name.clone())
            .collect()
    }

    // ------------------------------------------------------------ actions

    pub fn launch(&mut self, id: &str) {
        let Some(p) = self.profile(id).cloned() else {
            return;
        };
        // Already open, though not by this copy of the app (left open across a
        // restart or an update): take it on and bring it forward, since a
        // second start would only hand over to it and close.
        if !self.launcher.is_running(id) && !self.find_open(Some(id)).is_empty() {
            self.focus(id);
            return;
        }
        // The profile's MCP servers go into the file Claude reads at start,
        // so a change made here is live on the next launch.
        if let Err(e) = p.write_mcp_config() {
            self.note(format!("MCP servers for \"{}\" not written: {e}", p.name));
        }
        // Once Claude runs, Windows keeps its cookie store shut to other
        // programs, so the sign-in for the usage bars is read now.
        if self.store.settings.show_usage && !self.launcher.is_running(id) {
            // Right after Stop, Claude's last processes may still be letting
            // go of the file: try again for up to two seconds.
            let dir = p.user_data_dir();
            let mut found = usage::sign_in(&dir);
            for _ in 0..10 {
                if !matches!(found, usage::Found::Locked) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
                found = usage::sign_in(&dir);
            }
            if let usage::Found::SignIn(s) = found {
                if self.sign_ins.get(id) != Some(&s) {
                    self.sign_ins.insert(id.to_string(), s);
                    usage::save_sign_ins(&self.sign_ins);
                }
            }
            self.refresh_usage();
        }
        match self.launcher.launch(id, &p.user_data_dir()) {
            Ok(_) => self.note(format!("\"{}\" is starting.", p.name)),
            Err(f) => {
                self.dialog = Dialog::LaunchFailed {
                    title: "Can't open this profile".into(),
                    body: f.kind.message().to_string(),
                };
            }
        }
    }

    /// Take on the Claudes already running with a profile's data folder,
    /// for one profile or all of them. Returns the profiles taken on.
    pub fn find_open(&mut self, only: Option<&str>) -> Vec<String> {
        let found = launcher::claudes_with_data_dirs();
        if found.is_empty() {
            return Vec::new();
        }
        let mut taken = Vec::new();
        for p in &self.store.profiles {
            if only.is_some_and(|o| o != p.id) || self.launcher.is_running(&p.id) {
                continue;
            }
            let dir = p.user_data_dir();
            if let Some((pid, _)) = found.iter().find(|(_, cmd)| launcher::uses_dir(cmd, &dir)) {
                self.launcher.adopt(&p.id, *pid);
                taken.push(p.id.clone());
            }
        }
        taken
    }

    pub fn redetect_claude(&mut self) {
        match self.launcher.redetect() {
            Some(path) => {
                self.store.settings.claude_path = path.display().to_string();
                self.persist();
                self.note("Claude Desktop has just been found. Try Launch again.");
            }
            None => self.note("Still nothing. Install Claude Desktop, then try again."),
        }
    }

    pub fn stop(&mut self, id: &str) {
        let name = self.profile(id).map(|p| p.name.clone()).unwrap_or_default();
        self.launcher.stop(id);
        self.note(format!("\"{name}\" stopped."));
        // Its cookie store opens up again in a moment: read the sign-in then.
        self.usage_next = Instant::now() + std::time::Duration::from_secs(3);
    }

    pub fn relaunch(&mut self, id: &str) {
        self.stop(id);
        self.launch(id);
    }

    /// Bring a profile's window up. When its window was closed, Claude is
    /// still running in the notification area, and starting it again on the
    /// same data folder makes it show the window again (measured).
    pub fn focus(&mut self, id: &str) {
        let Some(p) = self.profile(id).cloned() else {
            return;
        };
        if !self.launcher.is_running(id) {
            self.note(format!("\"{}\" is not running. Open it first.", p.name));
            return;
        }
        if !self.launcher.reveal(id, &p.user_data_dir()) {
            self.note(format!("Couldn't bring \"{}\" back.", p.name));
        }
    }

    /// What a profile's hotkey does: raise it when it is running, open it
    /// when it is not.
    pub fn hotkey_pressed(&mut self, id: &str) {
        if self.launcher.is_running(id) {
            self.focus(id);
        } else {
            self.launch(id);
        }
    }

    /// Register every profile's hotkey with the system and say what could
    /// not be registered.
    pub fn sync_hotkeys(&mut self) {
        let problems = self.hotkeys.sync(&self.store.profiles);
        if let Some(first) = problems.first() {
            self.note(format!("Hotkey not registered: {first}"));
        }
    }

    pub fn create_profile(&mut self) -> bool {
        let names = self.existing_names(None);
        if model::check_name(&self.form.name, &names) != model::NameCheck::Ok {
            return false;
        }
        let mut p = Profile::new(self.form.name.trim(), self.form.color, self.form.icon);
        p.custom_data_dir = self.form.data_dir.trim().to_string();
        if let Some(seed) = self.form.seed_from.clone() {
            // "Copies MCP servers from the chosen profile. Authentication is
            // not copied — the new profile starts signed out."
            if let Some(src) = self.profile(&seed) {
                p.mcp_servers_json = src.mcp_servers_json.clone();
            }
        }
        let name = p.name.clone();
        self.store.profiles.push(p);
        self.persist();
        self.form = NewProfileForm {
            color: (self.store.profiles.len()) % theme::COLOR_PRESETS.len(),
            icon: (self.store.profiles.len()) % theme::ICON_LABELS.len(),
            ..Default::default()
        };
        self.tab = Tab::Profiles;
        self.note(format!("Profile \"{name}\" created."));
        true
    }

    pub fn delete_profile(&mut self, id: &str) {
        self.launcher.stop(id);
        self.store.profiles.retain(|p| p.id != id);
        if self.sign_ins.remove(id).is_some() {
            usage::save_sign_ins(&self.sign_ins);
        }
        self.usage.remove(id);
        self.persist();
        self.sync_hotkeys();
        self.orphans = model::orphan_data_dirs(&self.store.profiles);
        self.note("Profile removed. Its Claude data stays in its folder.");
    }

    /// Start a backup on its own thread, unless one is already going.
    pub fn run_backup(&mut self) {
        if self.backup_rx.is_some() {
            self.note("A backup is already running.");
            return;
        }
        let dest = PathBuf::from(self.store.settings.backup_destination.clone());
        self.backup_rx = Some(backup::spawn(self.store.profiles.clone(), dest));
        self.note("Backing up…");
    }

    /// Collect a finished backup, and start the daily one when it is due.
    fn tick_backup(&mut self) {
        let finished = match self.backup_rx.as_ref() {
            Some(rx) => match rx.try_recv() {
                Ok(results) => Some(results),
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Vec::new()),
            },
            None => None,
        };
        if let Some(results) = finished {
            self.backup_rx = None;
            let failed = results.is_empty() || results.iter().any(|r| r.failed);
            self.store.settings.backup_last_summary = if results.is_empty() {
                "The backup did not finish.".to_string()
            } else {
                backup::summarise(&results)
            };
            self.store.settings.backup_last_failed = failed;
            self.store.settings.backup_last_run = backup::now_secs().to_string();
            self.persist();
            let msg = self.store.settings.backup_last_summary.clone();
            self.note(msg);
            return;
        }
        if self.store.settings.backup_enabled
            && self.shot.is_none()
            && backup::is_due(&self.store.settings.backup_last_run)
        {
            let dest = PathBuf::from(self.store.settings.backup_destination.clone());
            self.backup_rx = Some(backup::spawn(self.store.profiles.clone(), dest));
        }
    }

    /// Collect the usage when it arrives, and ask again every few minutes.
    fn tick_usage(&mut self) {
        if let Some(rx) = self.usage_rx.as_ref() {
            match rx.try_recv() {
                Ok(answers) => {
                    self.usage_rx = None;
                    let before = self.sign_ins.clone();
                    for (id, sign, reading) in answers {
                        match sign {
                            Some(s) => {
                                self.sign_ins.insert(id.clone(), s);
                            }
                            // "Locked" says nothing new about the sign-in, and
                            // one may have been read at launch meanwhile.
                            None if reading == usage::Reading::Locked => {}
                            None => {
                                self.sign_ins.remove(&id);
                            }
                        }
                        if let usage::Reading::Usage(u) = &reading {
                            self.alert_usage(&id, u);
                        }
                        self.usage.insert(id, reading);
                    }
                    if self.sign_ins != before {
                        usage::save_sign_ins(&self.sign_ins);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.usage_rx = None,
            }
        }
        if !self.store.settings.show_usage || self.shot.is_some() {
            return;
        }
        if Instant::now() < self.usage_next {
            return;
        }
        self.usage_next = Instant::now() + usage::REFRESH;
        let jobs = self
            .store
            .profiles
            .iter()
            .map(|p| (p.id.clone(), p.user_data_dir(), self.sign_ins.get(&p.id).cloned()))
            .collect();
        self.usage_rx = Some(usage::spawn(jobs));
    }

    /// "Check for updates" and "Update now", run on their own threads.
    pub fn check_update(&mut self) {
        self.update = update::Status::Checking;
        self.update_rx = Some(update::check());
    }

    pub fn install_update(&mut self, r: update::Release) {
        self.update = update::Status::Installing(format!("Downloading {}…", r.version));
        self.update_rx = Some(update::install(r));
    }

    fn tick_update(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.update_rx.as_ref() else {
            return;
        };
        loop {
            match rx.try_recv() {
                Ok(status) => self.update = status,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.update_rx = None;
                    break;
                }
            }
        }
        if self.update == update::Status::Restarting {
            // The new copy waits for this one to close before it opens.
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Ask for the usage again on the next tick.
    pub fn refresh_usage(&mut self) {
        self.usage_next = Instant::now();
    }

    /// A notification each time a limit passes claude.ai's warning mark, its
    /// critical mark, or runs out. A limit that starts again is quiet until
    /// it climbs back.
    fn alert_usage(&mut self, id: &str, u: &usage::Usage) {
        let name = self.profile(id).map(|p| p.name.clone()).unwrap_or_default();
        let now = chrono::Local::now();
        for w in &u.windows {
            let level = u.level(w.percent);
            let sent = self
                .usage_alerted
                .entry((id.to_string(), w.key.clone()))
                .or_insert(0);
            if level <= *sent {
                *sent = level;
                continue;
            }
            *sent = level;
            if !self.store.settings.usage_notify {
                continue;
            }
            let reset = w.reset_text(now);
            let when = if reset.is_empty() {
                String::new()
            } else {
                format!(" It {reset}.")
            };
            let (title, body) = match level {
                3 => (
                    format!("{name}: {} limit reached", w.label),
                    format!("Claude will wait until it starts again.{when}"),
                ),
                2 => (
                    format!("{name}: {} at {:.0}%", w.label, w.percent),
                    format!("Almost used up.{when}"),
                ),
                _ => (
                    format!("{name}: {} at {:.0}%", w.label, w.percent),
                    format!("Getting close to the limit.{when}"),
                ),
            };
            usage::notify(title, body);
        }
    }

    pub fn refresh_scan(&mut self) {
        self.scan = backup::scan(&self.store.profiles);
    }

    pub fn diagnostics(&self) -> String {
        let mut s = String::new();
        s.push_str(&format!("{APP_TITLE} {APP_VERSION}\n"));
        s.push_str(&format!(
            "system: {} {}\n",
            std::env::consts::OS,
            std::env::consts::ARCH
        ));
        s.push_str(&format!(
            "claude detected: {}\n",
            launcher::install_state(self.launcher.claude_path.as_deref())
        ));
        s.push_str(&format!("profiles file: {}\n", model::store_path().display()));
        s.push_str(&format!("profiles: {}\n", self.store.profiles.len()));
        s.push_str(&format!("open now: {}\n", self.launcher.active_count()));
        for p in &self.store.profiles {
            s.push_str(&format!(
                "  {} [{}]{} dir={}{}\n",
                p.name,
                if self.launcher.is_running(&p.id) {
                    format!("running, pid {}", self.launcher.pid(&p.id).unwrap_or(0))
                } else {
                    "stopped".to_string()
                },
                if p.is_default_profile { " (default)" } else { "" },
                p.user_data_dir().display(),
                if p.hotkey.trim().is_empty() {
                    String::new()
                } else {
                    format!(" hotkey={}", p.hotkey)
                }
            ));
            if let Some(code) = self.launcher.last_exit.get(&p.id) {
                s.push_str(&format!("    last exit: 0x{:X}\n", *code as u32));
            }
        }
        if !self.launcher.degraded.is_empty() {
            s.push_str(&format!(
                "started through the shell instead of directly: {}\n",
                self.launcher.degraded.join(", ")
            ));
        }
        s.push_str(&format!(
            "global hotkeys: {}\n",
            if self.hotkeys.available() {
                "available"
            } else {
                "not available on this system"
            }
        ));
        s.push_str(&format!(
            "{}: {}\n",
            startup::label().to_lowercase(),
            if self.store.settings.start_with_system { "on" } else { "off" }
        ));
        s.push_str(&format!(
            "backup: {} → {}\n",
            if self.store.settings.backup_enabled {
                "automatic, every 24 h"
            } else {
                "off"
            },
            self.store.settings.backup_destination
        ));
        if !self.store.settings.backup_last_summary.is_empty() {
            s.push_str(&format!(
                "last backup: {}{}\n",
                self.store.settings.backup_last_summary,
                if self.store.settings.backup_last_failed {
                    " (failed)"
                } else {
                    ""
                }
            ));
        }
        s.push_str(&format!(
            "plan usage: {}, notifications {}, widget {}\n",
            if self.store.settings.show_usage { "on" } else { "off" },
            if self.store.settings.usage_notify { "on" } else { "off" },
            if self.store.settings.usage_widget { "on" } else { "off" },
        ));
        for p in &self.store.profiles {
            let state = match self.usage.get(&p.id) {
                Some(usage::Reading::Usage(u)) => u
                    .windows
                    .iter()
                    .map(|w| format!("{} {:.0}%", w.label, w.percent))
                    .collect::<Vec<_>>()
                    .join(", "),
                Some(usage::Reading::SignedOut) => "not signed in".into(),
                Some(usage::Reading::Locked) => {
                    "waiting: the sign-in is read once this profile has been closed".into()
                }
                Some(usage::Reading::Failed(e)) => format!("failed: {e}"),
                None => "not asked yet".into(),
            };
            s.push_str(&format!("  {}: {state}\n", p.name));
        }
        s.push_str(&format!("issues: {REPO_URL}/issues\n"));
        s
    }

    pub fn export_profiles(&self) -> String {
        serde_json::to_string_pretty(&self.store.profiles).unwrap_or_default()
    }

    pub fn import_profiles(&mut self, json: &str) -> Result<usize, String> {
        let incoming: Vec<Profile> =
            serde_json::from_str(json).map_err(|e| format!("Invalid JSON: {e}"))?;
        let mut added = 0;
        for mut p in incoming {
            let names = self.existing_names(None);
            if model::check_name(&p.name, &names) != model::NameCheck::Ok {
                continue;
            }
            p.id = model::new_id();
            p.is_default_profile = false;
            self.store.profiles.push(p);
            added += 1;
        }
        self.persist();
        self.sync_hotkeys();
        Ok(added)
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let p = theme::palette(self.mode);
        let [r, g, b, _] = p.bg.to_array();
        [
            r as f32 / 255.0,
            g as f32 / 255.0,
            b as f32 / 255.0,
            0.0,
        ]
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let _ = frame;
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        // Keep drawing even when the window has no focus, so a hotkey press
        // and a finished backup are noticed while the person is elsewhere.
        ctx.request_repaint_after(std::time::Duration::from_millis(250));

        for id in self.hotkeys.pressed() {
            self.hotkey_pressed(&id);
        }

        if self.last_reap.elapsed().as_millis() > 700 {
            self.last_reap = Instant::now();
            let gone = self.launcher.reap();
            let gone_empty = gone.is_empty();
            for id in gone {
                let name = self
                    .profile(&id)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| "A profile".into());
                let crashed = self
                    .launcher
                    .last_exit
                    .get(&id)
                    .map(|c| *c != 0)
                    .unwrap_or(false);
                if let Some(msg) = self.launcher.exit_message(&id) {
                    self.note(format!("{name}: {msg}"));
                }
                // "Restart on crash": reopen the profile by itself, but only
                // after a crash, never after the person quit it.
                let restart = self
                    .profile(&id)
                    .map(|p| p.auto_restart)
                    .unwrap_or(false);
                if restart && crashed {
                    self.launch(&id);
                }
            }
            if !gone_empty {
                // A closed profile's cookie store can be read again.
                self.refresh_usage();
            }
            self.tick_backup();
            self.tick_usage();
        }
        self.tick_update(ctx);

        self.draw(ui);

        // `--screenshot <file.png>`: draw about 120 frames, ask the backend for
        // the window's pixels, write the PNG and quit.
        // `DESK_SHOT_OPEN=widget` pictures the usage widget instead.
        let widget_shot = self.shot_wants("widget");
        if let Some(shot) = self.shot.as_mut() {
            ctx.request_repaint();
            shot.frames += 1;
            if shot.frames >= 120 && !shot.asked {
                shot.asked = true;
                let path = shot.path.clone();
                let done = self.shot_done.clone();
                let target = if widget_shot {
                    egui::ViewportId::from_hash_of(USAGE_WIDGET_ID)
                } else {
                    ctx.viewport_id()
                };
                ctx.send_viewport_cmd_to(
                    target,
                    egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                        save_png(&path, &img);
                        done.store(true, std::sync::atomic::Ordering::SeqCst);
                    })),
                );
            }
            if self.shot_done.load(std::sync::atomic::Ordering::SeqCst) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn on_exit(&mut self) {
        self.persist();
    }
}

fn save_png(path: &std::path::Path, img: &egui::ColorImage) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let w = img.width() as u32;
    let h = img.height() as u32;
    let mut raw = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for px in img.pixels().iter() {
        let [r, g, b, a] = px.to_array();
        raw.extend_from_slice(&[r, g, b, a]);
    }
    match image::save_buffer(path, &raw, w, h, image::ExtendedColorType::Rgba8) {
        Ok(()) => eprintln!("screenshot saved to {}", path.display()),
        Err(e) => eprintln!("could not save screenshot: {e}"),
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut shot: Option<PathBuf> = None;
    let mut updated = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" => {
                if let Some(p) = args.get(i + 1) {
                    shot = Some(PathBuf::from(p));
                    i += 1;
                }
            }
            update::UPDATED_FLAG => {
                if let Some(pid) = args.get(i + 1).and_then(|p| p.parse().ok()) {
                    update::wait_for(pid);
                    updated = true;
                    i += 1;
                }
            }
            "--version" | "-V" => {
                println!("{APP_TITLE} {APP_VERSION}");
                return Ok(());
            }
            "--help" | "-h" => {
                println!(
                    "{APP_TITLE} {APP_VERSION}\n\nUsage: ClaudeSwitcher [--screenshot <file.png>] [--version]\n\n  --screenshot <file.png>  Open the window in the background, draw it,\n                           save a PNG and exit.\n\n{REPO_URL}"
                );
                return Ok(());
            }
            _ => {}
        }
        i += 1;
    }
    let taking_shot = shot.is_some();

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size([480.0, 420.0])
        .with_title(APP_TITLE)
        .with_decorations(false)
        .with_transparent(false);
    // The person's own logo, for the taskbar and Alt+Tab.
    if let Some(rgba) = theme::logo_rgba(256) {
        viewport = viewport.with_icon(egui::IconData {
            rgba,
            width: 256,
            height: 256,
        });
    }

    if taking_shot {
        // Open without stealing focus, and on Windows behind everything else:
        // a covered window still draws there, so the picture still arrives.
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        APP_TITLE,
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, shot, updated)))),
    )
}
