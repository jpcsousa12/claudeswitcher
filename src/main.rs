#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! A manager for several Claude Desktop profiles.
//!
//! Rebuilt from `MultiDeskClaude.exe` / `MultiDeskClaude.dll` 2.4.49.0 with
//! every paid limit taken out: no licence tiers, no cap on how many profiles
//! can be open at once, no 15-minute countdown, no watchdog that closes the
//! extra ones, and automatic backup on for everyone.

mod backup;
mod hotkeys;
mod launcher;
mod model;
mod startup;
mod theme;
mod ui;

use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use eframe::egui;

use launcher::Launcher;
use model::{Profile, Store};

pub const APP_TITLE: &str = "ClaudeSwitcher";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO_URL: &str = "https://github.com/jpcsousa12/claudeswitcher";
/// From the picture of the running original (579 × 527), evidence ev_d96f9006.
pub const WINDOW_SIZE: [f32; 2] = [579.0, 527.0];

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
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, shot: Option<PathBuf>) -> Self {
        let mut store = model::load_store();
        if store.profiles.is_empty() {
            // First run: the account already signed in to Claude on this PC is
            // the default profile, exactly as the original describes it.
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

        // Taking a picture must not start anything.
        if app.shot.is_none() {
            // "Launch at startup": open the profiles that asked for it.
            let ids: Vec<String> = app
                .store
                .profiles
                .iter()
                .filter(|p| p.auto_launch)
                .map(|p| p.id.clone())
                .collect();
            for id in ids {
                app.launch(&id);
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
        // No cap is checked here, on purpose: the original compared the number
        // of open profiles with the licence tier at this very point
        // (MainViewModel::CheckParallelLimit, token 0x0600053d).
        //
        // The profile's MCP servers go into the file Claude reads at start,
        // so a change made here is live on the next launch.
        if let Err(e) = p.write_mcp_config() {
            self.note(format!("MCP servers for \"{}\" not written: {e}", p.name));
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
        s.push_str("licence tiers: none — every feature is on for everyone\n");
        s.push_str(&format!(
            "max simultaneous profiles: unlimited (original Free {}, Standard {}, Pro {})\n",
            model::removed_limits::FREE_MAX_PARALLEL,
            model::removed_limits::STANDARD_MAX_PARALLEL,
            model::removed_limits::PRO_MAX_PARALLEL
        ));
        s.push_str(&format!(
            "parallel countdown: none (original {} min, warning {} min before)\n",
            model::removed_limits::GRACE_MINUTES,
            model::removed_limits::WARNING_MINUTES
        ));
        s.push_str(&format!(
            "claude detected: {}\n",
            launcher::install_state(self.launcher.claude_path.as_deref())
        ));
        s.push_str(&format!("profiles file: {}\n", model::store_path().display()));
        s.push_str(&format!("profiles: {}\n", self.store.profiles.len()));
        s.push_str(&format!(
            "open now: {} / unlimited\n",
            self.launcher.active_count()
        ));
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
            1.0,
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
            self.tick_backup();
        }

        self.draw(ui);

        // `--screenshot <file.png>`: draw about 120 frames, ask the backend for
        // the window's pixels, write the PNG and quit.
        if let Some(shot) = self.shot.as_mut() {
            ctx.request_repaint();
            shot.frames += 1;
            if shot.frames >= 120 && !shot.asked {
                shot.asked = true;
                let path = shot.path.clone();
                let done = self.shot_done.clone();
                ctx.request_screenshot(move |img| {
                    save_png(&path, &img);
                    done.store(true, std::sync::atomic::Ordering::SeqCst);
                });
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
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" => {
                if let Some(p) = args.get(i + 1) {
                    shot = Some(PathBuf::from(p));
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
        Box::new(move |cc| Ok(Box::new(App::new(cc, shot)))),
    )
}
