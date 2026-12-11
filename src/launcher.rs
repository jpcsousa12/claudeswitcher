//! Finding Claude Desktop and running one instance per profile.
//!
//! Each profile gets Claude Desktop started with `--user-data-dir="…"`. On
//! Windows two routes are tried in order: starting the programme directly,
//! then asking the shell to open it. On macOS the programme inside the bundle
//! is started directly.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LaunchRoute {
    CreateProcess,
    Shell,
    Aumid,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LaunchFailureKind {
    ClaudeNotFound,
    DataDirFailed,
    ProcessStartFailed,
    PackageUpdating,
    PackageNeedsRepair,
    PackageLockedNeedsReboot,
    PackageNotRegistered,
    /// The folder is there and the `.exe` is there, but the application bundle
    /// beside it is not, so the programme stops itself as soon as it starts.
    InstallIncomplete,
}

impl LaunchFailureKind {
    /// The shipped English explanation for each failure.
    pub fn message(self) -> &'static str {
        match self {
            LaunchFailureKind::ClaudeNotFound => {
                "Claude Desktop wasn't found on this computer. Install it, then click \"Re-detect\" above the profile list."
            }
            LaunchFailureKind::DataDirFailed => {
                "This profile's data folder could not be created. Check that the drive exists and has room."
            }
            LaunchFailureKind::ProcessStartFailed => {
                "Claude Desktop was found, but the system refused to start it. Copy the diagnostics and send them on."
            }
            LaunchFailureKind::PackageUpdating => {
                "Windows is updating Claude Desktop: its program file is locked, so no launch can succeed right now. The profile will start on its own as soon as the update finishes."
            }
            LaunchFailureKind::PackageNeedsRepair => {
                "Windows considers the Claude Desktop package damaged and refuses to start it. Open Settings → Apps → Installed apps, find Claude, then Advanced options → Repair."
            }
            LaunchFailureKind::PackageLockedNeedsReboot => {
                "The system has kept Claude Desktop locked since its update. Restart your computer."
            }
            LaunchFailureKind::PackageNotRegistered => {
                "Claude Desktop is no longer installed for your account: only leftover files remain. Reinstall Claude from claude.ai/download, then launch this profile again. Your profiles are kept."
            }
            LaunchFailureKind::InstallIncomplete => {
                "Claude Desktop is on this computer but its installation is unfinished: the program file is there, the application itself is not. Nothing this app does can start it. Reinstall Claude from claude.ai/download, then launch this profile again. Your profiles are kept."
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct LaunchFailure {
    pub kind: LaunchFailureKind,
    pub detail: String,
}

/// Where Claude Desktop normally lives, checked newest-looking first.
pub fn detect_claude() -> Option<PathBuf> {
    let candidates = candidate_paths();
    let present: Vec<PathBuf> = candidates.into_iter().filter(|p| p.is_file()).collect();
    // A leftover from an older install can sit beside a working one. Always
    // prefer one that can actually start; only fall back to a broken one so
    // that the app can say what is wrong with it.
    present
        .iter()
        .find(|p| install_is_complete(p))
        .cloned()
        .or_else(|| present.into_iter().next())
}

#[cfg(windows)]
fn candidate_paths() -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        // The Store build comes first. Windows gives a packaged app a small
        // stand-in under Microsoft\WindowsApps; starting that stand-in starts
        // the real thing with its package identity, passes the switches
        // straight through and keeps the process it returns, which is what
        // this manager needs to follow a profile. The current Claude Desktop
        // names its stand-in `claude-desktop.exe`.
        let aliases = local.join("Microsoft").join("WindowsApps");
        candidates.push(aliases.join("claude-desktop.exe"));
        candidates.push(aliases.join("claude.exe"));
        candidates.push(aliases.join("Claude.exe"));

        candidates.push(local.join("AnthropicClaude").join("claude.exe"));
        candidates.push(local.join("Programs").join("Claude").join("Claude.exe"));
        candidates.push(local.join("Claude").join("Claude.exe"));
        // Squirrel-style installs keep the current build under app-<version>.
        let base = local.join("AnthropicClaude");
        if let Ok(entries) = std::fs::read_dir(&base) {
            let mut versioned: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_dir()
                        && p.file_name()
                            .map(|n| n.to_string_lossy().starts_with("app-"))
                            .unwrap_or(false)
                })
                .collect();
            versioned.sort();
            versioned.reverse();
            for v in versioned {
                candidates.push(v.join("claude.exe"));
            }
        }
    }
    for key in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(pf) = std::env::var_os(key).map(PathBuf::from) {
            candidates.push(pf.join("Claude").join("Claude.exe"));
            candidates.push(pf.join("Anthropic").join("Claude").join("Claude.exe"));
        }
    }
    candidates
}

#[cfg(target_os = "macos")]
fn candidate_paths() -> Vec<PathBuf> {
    // The programme inside the bundle, so that the process handed back is the
    // one that owns the window and can be followed and stopped.
    let mut candidates = vec![PathBuf::from("/Applications/Claude.app/Contents/MacOS/Claude")];
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        candidates.push(home.join("Applications/Claude.app/Contents/MacOS/Claude"));
    }
    candidates
}

#[cfg(all(unix, not(target_os = "macos")))]
fn candidate_paths() -> Vec<PathBuf> {
    let mut candidates = vec![
        PathBuf::from("/opt/Claude/claude-desktop"),
        PathBuf::from("/usr/lib/claude-desktop/claude-desktop"),
    ];
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            candidates.push(dir.join("claude-desktop"));
        }
    }
    candidates
}

/// Whether this is a Store (packaged) build rather than a plain folder install:
/// either the stand-in Windows puts under `Microsoft\WindowsApps`, or the real
/// file inside the protected `WindowsApps` package folder.
pub fn is_packaged_app(exe: &Path) -> bool {
    if !cfg!(windows) {
        return false;
    }
    let lower = exe.to_string_lossy().to_lowercase().replace('/', "\\");
    lower.contains("\\microsoft\\windowsapps\\") || lower.contains("\\windowsapps\\")
}

/// Whether a Claude Desktop install is actually complete enough to run.
///
/// Claude Desktop is an Electron programme: beside its `.exe` there must be a
/// `resources` folder holding the application bundle (`app.asar`, or an `app`
/// folder when it is unpacked). On macOS the same bundle sits in
/// `Contents/Resources`. An interrupted install or a half-removed one leaves
/// the programme file behind without the bundle, and then it stops itself the
/// instant it starts, with no window and nothing but a line in its own log.
/// Checking first means saying so plainly instead of starting something that
/// cannot work.
pub fn install_is_complete(exe: &Path) -> bool {
    let Some(dir) = exe.parent() else {
        return false;
    };
    // A Store build is a different shape and Windows looks after it: its files
    // live under a protected folder this app is not allowed to read, and what
    // we hold is only a stand-in. There is nothing to check and nothing that
    // can be half-installed, so take it as sound.
    if is_packaged_app(exe) {
        return true;
    }
    let resources = if cfg!(target_os = "macos") {
        // …/Claude.app/Contents/MacOS/Claude → …/Claude.app/Contents/Resources
        match dir.parent() {
            Some(contents) => contents.join("Resources"),
            None => return false,
        }
    } else {
        dir.join("resources")
    };
    if !resources.is_dir() {
        return false;
    }
    if resources.join("app.asar").is_file() {
        return true;
    }
    // An unpacked build keeps the code in resources/app instead.
    let app = resources.join("app");
    app.is_dir() && app.join("package.json").is_file()
}

/// A one-line description of what was found, for the diagnostics text.
pub fn install_state(exe: Option<&Path>) -> String {
    match exe {
        None => "not found".to_string(),
        Some(p) if is_packaged_app(p) => format!("{} (Store build)", p.display()),
        Some(p) if install_is_complete(p) => format!("{} (complete)", p.display()),
        Some(p) => format!("{} (unfinished: no application bundle beside it)", p.display()),
    }
}

/// A running Claude: one this app started, or one found already running
/// with a profile's data folder (left open across a restart or an update).
pub enum Proc {
    Child(Child),
    Found(u32),
}

impl Proc {
    pub fn id(&self) -> u32 {
        match self {
            Proc::Child(c) => c.id(),
            Proc::Found(pid) => *pid,
        }
    }

    /// `Some(code)` once it has ended; the code is unknown for a found one.
    fn ended(&mut self) -> Option<Option<i32>> {
        match self {
            Proc::Child(c) => match c.try_wait() {
                Ok(Some(status)) => Some(status.code()),
                Ok(None) => None,
                Err(_) => Some(None),
            },
            Proc::Found(pid) => (!alive(*pid)).then_some(None),
        }
    }

    fn kill(&mut self) {
        match self {
            Proc::Child(c) => {
                let _ = c.kill();
                let _ = c.wait();
            }
            Proc::Found(pid) => terminate(*pid),
        }
    }
}

/// One running instance: its process plus what we know about it.
pub struct Instance {
    pub child: Proc,
    pub route: LaunchRoute,
    pub started: std::time::Instant,
    /// Whether its window is on screen. Measured on Windows: Claude's close
    /// button only hides the window; the process stays alive in the
    /// notification area until it is quit or stopped. Only Windows can tell
    /// the two apart from outside; elsewhere a running profile is shown as
    /// running.
    pub window_visible: bool,
    /// When the window was last asked to appear (launch or reveal); until a
    /// few seconds after that, a missing window is not yet called hidden.
    pub shown_at: std::time::Instant,
}

/// What a profile is doing, as shown on its card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InstanceState {
    Stopped,
    /// Running with its window on screen.
    Open,
    /// Running, but its window was closed: Claude keeps going in the
    /// notification area.
    Background,
}

/// Start a helper program without letting Windows flash a console window for
/// it, which is what made "Stop" look like it opened a terminal.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn quiet(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[derive(Default)]
pub struct Launcher {
    pub claude_path: Option<PathBuf>,
    running: HashMap<String, Instance>,
    /// Profiles whose launch produced a degraded route, for the diagnostics.
    pub degraded: Vec<String>,
    /// What each profile's process last exited with.
    pub last_exit: HashMap<String, i32>,
}

impl Launcher {
    pub fn new(remembered: &str) -> Self {
        // A remembered path is only trusted while it still works. An install
        // that has since been removed or left half-finished must not be kept
        // just because it was found once: look again instead.
        let remembered_ok = {
            let p = PathBuf::from(remembered);
            !remembered.trim().is_empty() && p.is_file() && install_is_complete(&p)
        };
        let claude_path = if remembered_ok {
            Some(PathBuf::from(remembered))
        } else {
            detect_claude()
        };
        Self {
            claude_path,
            running: HashMap::new(),
            degraded: Vec::new(),
            last_exit: HashMap::new(),
        }
    }

    pub fn redetect(&mut self) -> Option<PathBuf> {
        self.claude_path = detect_claude();
        self.claude_path.clone()
    }

    pub fn found(&self) -> bool {
        self.claude_path.is_some()
    }

    /// Found *and* complete enough to start. A leftover or interrupted install
    /// is found but not usable.
    pub fn usable(&self) -> bool {
        self.claude_path
            .as_ref()
            .map(|p| install_is_complete(p))
            .unwrap_or(false)
    }

    /// Drop instances whose process has exited, so the list stays honest.
    pub fn reap(&mut self) -> Vec<String> {
        let mut gone = Vec::new();
        let mut exits: Vec<(String, i32)> = Vec::new();
        self.running.retain(|id, inst| match inst.child.ended() {
            Some(code) => {
                if let Some(code) = code {
                    exits.push((id.clone(), code));
                }
                gone.push(id.clone());
                false
            }
            None => true,
        });
        for (id, code) in exits {
            self.last_exit.insert(id, code);
        }
        // Keep the window state current, so closing Claude's window shows up
        // on the card within a second.
        for inst in self.running.values_mut() {
            inst.window_visible = main_window(inst.child.id()).is_some();
        }
        gone
    }

    pub fn state(&self, profile_id: &str) -> InstanceState {
        match self.running.get(profile_id) {
            None => InstanceState::Stopped,
            // Only Windows can see whether the window is up (see `main_window`).
            _ if !cfg!(windows) => InstanceState::Open,
            Some(i) if i.window_visible => InstanceState::Open,
            // Give a fresh launch a few seconds to put its window up before
            // calling it hidden.
            Some(i) if i.shown_at.elapsed().as_secs() < 8 => InstanceState::Open,
            Some(_) => InstanceState::Background,
        }
    }

    /// Bring a profile's window back. When the window is only hidden there is
    /// nothing on screen to raise, so start Claude again on the same data
    /// folder: measured, that second start hands over to the running one
    /// (Electron's single-instance lock lives in the data folder), which shows
    /// its window again, and then exits by itself with code 0. Returns false
    /// when the profile is not running at all.
    pub fn reveal(&mut self, profile_id: &str, data_dir: &Path) -> bool {
        let Some(inst) = self.running.get(profile_id) else {
            return false;
        };
        if bring_to_front(inst.child.id()) {
            return true;
        }
        let Some(exe) = self.claude_path.clone() else {
            return false;
        };
        let started = Command::new(&exe)
            .arg(format!("--user-data-dir={}", data_dir.display()))
            .env("CLAUDE_CONFIG_DIR", data_dir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok();
        if started {
            if let Some(inst) = self.running.get_mut(profile_id) {
                // It is coming back; don't call it hidden in the meantime.
                inst.shown_at = std::time::Instant::now();
            }
        }
        started
    }

    /// The sentence to show when a profile's process stopped on its own;
    /// `None` when it simply closed normally.
    pub fn exit_message(&self, profile_id: &str) -> Option<String> {
        let code = *self.last_exit.get(profile_id)?;
        if code == 0 {
            return None;
        }
        if let Some(reason) = stop_reason(code as u32) {
            return Some(reason.to_string());
        }
        Some(format!(
            "Claude Desktop closed on its own (stop code 0x{:X}).",
            code as u32
        ))
    }

    pub fn is_running(&self, profile_id: &str) -> bool {
        self.running.contains_key(profile_id)
    }

    pub fn pid(&self, profile_id: &str) -> Option<u32> {
        self.running.get(profile_id).map(|i| i.child.id())
    }

    pub fn route_of(&self, profile_id: &str) -> Option<LaunchRoute> {
        self.running.get(profile_id).map(|i| i.route)
    }

    /// How many profiles are open right now. Only shown; nothing caps it.
    pub fn active_count(&self) -> usize {
        self.running.len()
    }

    pub fn running_ids(&self) -> Vec<String> {
        self.running.keys().cloned().collect()
    }

    pub fn launch(&mut self, profile_id: &str, data_dir: &Path) -> Result<LaunchRoute, LaunchFailure> {
        if self.running.contains_key(profile_id) {
            return Ok(self
                .route_of(profile_id)
                .unwrap_or(LaunchRoute::CreateProcess));
        }
        let Some(exe) = self.claude_path.clone() else {
            return Err(LaunchFailure {
                kind: LaunchFailureKind::ClaudeNotFound,
                detail: "no Claude Desktop executable on this machine".into(),
            });
        };
        // Refuse early when the install cannot work, rather than starting
        // something that stops itself a second later and leaves a bare number
        // behind. See `install_is_complete`.
        if !install_is_complete(&exe) {
            return Err(LaunchFailure {
                kind: LaunchFailureKind::InstallIncomplete,
                detail: format!(
                    "no application bundle beside {}: expected resources/app.asar or resources/app",
                    exe.display()
                ),
            });
        }
        if let Err(e) = std::fs::create_dir_all(data_dir) {
            return Err(LaunchFailure {
                kind: LaunchFailureKind::DataDirFailed,
                detail: e.to_string(),
            });
        }

        let args: Vec<String> = vec![format!("--user-data-dir={}", data_dir.display())];

        // Route 1: start the executable directly.
        // A windowed parent has no usable console handles of its own, so the
        // child is given empty ones rather than inheriting nothing useful.
        match Command::new(&exe)
            .args(&args)
            .env("CLAUDE_CONFIG_DIR", data_dir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            Ok(child) => {
                let now = std::time::Instant::now();
                self.running.insert(
                    profile_id.to_string(),
                    Instance {
                        child: Proc::Child(child),
                        route: LaunchRoute::CreateProcess,
                        started: now,
                        window_visible: false,
                        shown_at: now,
                    },
                );
                Ok(LaunchRoute::CreateProcess)
            }
            Err(first) => {
                // Route 2: ask the shell to open it.
                #[cfg(windows)]
                {
                    let joined = args.join(" ");
                    let shell = quiet(&mut Command::new("cmd"))
                        .args(["/C", "start", "", &exe.display().to_string(), &joined])
                        .spawn();
                    if let Ok(child) = shell {
                        self.degraded.push(profile_id.to_string());
                        let now = std::time::Instant::now();
                        self.running.insert(
                            profile_id.to_string(),
                            Instance {
                                child: Proc::Child(child),
                                route: LaunchRoute::Shell,
                                started: now,
                                window_visible: false,
                                shown_at: now,
                            },
                        );
                        return Ok(LaunchRoute::Shell);
                    }
                }
                let kind = if first.kind() == std::io::ErrorKind::PermissionDenied {
                    LaunchFailureKind::PackageLockedNeedsReboot
                } else if first.kind() == std::io::ErrorKind::NotFound {
                    LaunchFailureKind::PackageNotRegistered
                } else {
                    LaunchFailureKind::ProcessStartFailed
                };
                Err(LaunchFailure {
                    kind,
                    detail: first.to_string(),
                })
            }
        }
    }

    /// Stop one profile. Claude's own close button often only hides the
    /// window, so Stop really does end the process.
    pub fn stop(&mut self, profile_id: &str) {
        if let Some(mut inst) = self.running.remove(profile_id) {
            // Claude runs a family of helper processes under the main one.
            // Note them all before ending anything, then end them directly —
            // no helper program, so no console window flashes up.
            let family = descendants(inst.child.id());
            inst.child.kill();
            for pid in family {
                terminate(pid);
            }
            self.last_exit.remove(profile_id);
        }
    }

    /// Take on a Claude found already running with this profile's data
    /// folder, so its card says so and Stop and Bring to front work on it.
    pub fn adopt(&mut self, profile_id: &str, pid: u32) {
        if self.running.contains_key(profile_id) {
            return;
        }
        let now = std::time::Instant::now();
        self.running.insert(
            profile_id.to_string(),
            Instance {
                child: Proc::Found(pid),
                route: LaunchRoute::CreateProcess,
                started: now,
                window_visible: main_window(pid).is_some(),
                shown_at: now - std::time::Duration::from_secs(60),
            },
        );
    }

    pub fn stop_all(&mut self) {
        for id in self.running_ids() {
            self.stop(&id);
        }
    }

    pub fn uptime_secs(&self, profile_id: &str) -> u64 {
        self.running
            .get(profile_id)
            .map(|i| i.started.elapsed().as_secs())
            .unwrap_or(0)
    }
}

/// Stops that come from the system rather than from the programme.
///
/// These are the values Windows puts in the exit slot when it ends a programme
/// for it. A manager that watches other programmes needs to say them in words
/// rather than show raw numbers. On macOS a signal-killed process has no exit
/// code at all, so nothing is said there.
pub fn stop_reason(code: u32) -> Option<&'static str> {
    Some(match code {
        0x8000_0003 => {
            "Claude Desktop stopped itself right after starting. This is usually its graphics or language data failing to load."
        }
        0xC000_0005 => "Claude Desktop hit a memory fault and closed.",
        0xC000_0017 => "The system ran out of memory for Claude Desktop.",
        0xC000_0094 | 0xC000_008E => "Claude Desktop stopped on an arithmetic fault.",
        0xC000_00FD => "Claude Desktop ran out of stack space and closed.",
        0xC000_013A => "Claude Desktop was interrupted and closed.",
        0xC000_0142 => {
            "Claude Desktop could not start because one of the libraries it needs failed to load."
        }
        0xC000_0135 | 0xC000_0139 => {
            "Claude Desktop could not start because a library it needs is missing. Reinstalling it should put the file back."
        }
        0xC000_0409 => "Claude Desktop closed after a safety check failed.",
        _ => return None,
    })
}

/// The main window of a process, if one is on screen: visible, top-level, not
/// owned by another window, and titled. Measured on this machine: the main
/// Claude process owns its window, and after the close button the process is
/// still there but has no such window.
#[cfg(windows)]
pub fn main_window(pid: u32) -> Option<windows_sys::Win32::Foundation::HWND> {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible,
        GW_OWNER,
    };

    struct Hunt {
        pid: u32,
        hwnd: HWND,
    }

    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> i32 {
        unsafe {
            let hunt = &mut *(lparam as *mut Hunt);
            let mut owner: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut owner);
            if owner == hunt.pid
                && IsWindowVisible(hwnd) != 0
                && GetWindow(hwnd, GW_OWNER).is_null()
                && GetWindowTextLengthW(hwnd) > 0
            {
                hunt.hwnd = hwnd;
                return 0; // stop
            }
            1
        }
    }

    let mut hunt = Hunt {
        pid,
        hwnd: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(Some(cb), &mut hunt as *mut Hunt as LPARAM);
    }
    (!hunt.hwnd.is_null()).then_some(hunt.hwnd)
}

#[cfg(not(windows))]
pub fn main_window(_pid: u32) -> Option<()> {
    None
}

/// Bring a profile's window to the front. A minimised window is restored; a
/// maximised one stays maximised.
#[cfg(windows)]
pub fn bring_to_front(pid: u32) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };
    let Some(hwnd) = main_window(pid) else {
        return false;
    };
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        SetForegroundWindow(hwnd);
    }
    true
}

/// Elsewhere there is no window handle to raise from outside, so `reveal`
/// falls through to starting Claude again on the same data folder, which
/// makes the running one show and focus its window.
#[cfg(not(windows))]
pub fn bring_to_front(_pid: u32) -> bool {
    false
}

/// Claude's main processes that run with a `--user-data-dir`, as (pid,
/// command line). Its helpers carry `--type=` and are left out.
pub fn claudes_with_data_dirs() -> Vec<(u32, String)> {
    command_lines()
        .into_iter()
        .filter(|(_, cmd)| cmd.contains("--user-data-dir=") && !cmd.contains("--type="))
        .collect()
}

/// Whether a command line starts Claude on exactly `dir`.
pub fn uses_dir(cmd: &str, dir: &Path) -> bool {
    let fold = |s: &str| {
        if cfg!(windows) {
            s.to_lowercase().replace('/', "\\")
        } else {
            s.to_string()
        }
    };
    let cmd = fold(cmd);
    let needle = fold(&format!("--user-data-dir={}", dir.display()));
    let needle = needle.trim_end_matches(['\\', '/']);
    cmd.match_indices(needle).any(|(at, _)| {
        // The folder must end here, not run on into a longer name.
        let rest = cmd[at + needle.len()..].trim_start_matches(['\\', '/']);
        rest.is_empty() || rest.starts_with([' ', '"'])
    })
}

#[cfg(windows)]
fn command_lines() -> Vec<(u32, String)> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    let mut pids = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Vec::new();
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                if name.eq_ignore_ascii_case("claude.exe") {
                    pids.push(entry.th32ProcessID);
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    pids.into_iter()
        .filter_map(|pid| command_line(pid).map(|c| (pid, c)))
        .collect()
}

/// Another process's command line, read the way Task Manager does.
#[cfg(windows)]
fn command_line(pid: u32) -> Option<String> {
    use windows_sys::Wdk::System::Threading::NtQueryInformationProcess;
    use windows_sys::Win32::Foundation::{CloseHandle, UNICODE_STRING};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    const PROCESS_COMMAND_LINE_INFORMATION: i32 = 60;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut len = 0u32;
        NtQueryInformationProcess(h, PROCESS_COMMAND_LINE_INFORMATION, std::ptr::null_mut(), 0, &mut len);
        if len < std::mem::size_of::<UNICODE_STRING>() as u32 || len > 1 << 20 {
            CloseHandle(h);
            return None;
        }
        // u64s keep the buffer aligned for the UNICODE_STRING at its start.
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        let status = NtQueryInformationProcess(
            h,
            PROCESS_COMMAND_LINE_INFORMATION,
            buf.as_mut_ptr().cast(),
            len,
            &mut len,
        );
        CloseHandle(h);
        if status < 0 {
            return None;
        }
        let us = &*(buf.as_ptr() as *const UNICODE_STRING);
        if us.Buffer.is_null() {
            return None;
        }
        let text = std::slice::from_raw_parts(us.Buffer, us.Length as usize / 2);
        Some(String::from_utf16_lossy(text))
    }
}

#[cfg(unix)]
fn command_lines() -> Vec<(u32, String)> {
    let Ok(out) = Command::new("ps").args(["-axo", "pid=,command="]).output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let (pid, cmd) = l.split_once(' ')?;
            Some((pid.parse().ok()?, cmd.to_string()))
        })
        .filter(|(_, cmd)| cmd.contains("Claude"))
        .collect()
}

/// Whether a process is still running.
#[cfg(windows)]
fn alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code) != 0;
        CloseHandle(h);
        ok && code == STILL_ACTIVE as u32
    }
}

#[cfg(unix)]
fn alive(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Every process started, directly or not, by `root`.
#[cfg(windows)]
fn descendants(root: u32) -> Vec<u32> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    let mut pairs: Vec<(u32, u32)> = Vec::new(); // (pid, parent)
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Vec::new();
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                pairs.push((entry.th32ProcessID, entry.th32ParentProcessID));
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    family_of(root, &pairs)
}

/// Every process started, directly or not, by `root`, read from `ps`.
#[cfg(unix)]
fn descendants(root: u32) -> Vec<u32> {
    let out = Command::new("ps")
        .args(["-axo", "pid=,ppid="])
        .output()
        .ok();
    let Some(out) = out else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let pairs: Vec<(u32, u32)> = text
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let pid = it.next()?.parse().ok()?;
            let ppid = it.next()?.parse().ok()?;
            Some((pid, ppid))
        })
        .collect();
    family_of(root, &pairs)
}

/// Walk a (pid, parent) table down from `root`.
fn family_of(root: u32, pairs: &[(u32, u32)]) -> Vec<u32> {
    let mut out = Vec::new();
    let mut frontier = vec![root];
    while let Some(parent) = frontier.pop() {
        for &(pid, ppid) in pairs {
            if ppid == parent && pid != root && !out.contains(&pid) {
                out.push(pid);
                frontier.push(pid);
            }
        }
    }
    out
}

#[cfg(windows)]
fn terminate(pid: u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if !h.is_null() {
            TerminateProcess(h, 1);
            CloseHandle(h);
        }
    }
}

#[cfg(unix)]
fn terminate(pid: u32) {
    let _ = Command::new("kill")
        .args(["-9", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

/// Open a folder in the file manager ("Data folder" in the options menu).
pub fn open_folder(path: &Path) {
    let _ = std::fs::create_dir_all(path);
    #[cfg(windows)]
    let _ = Command::new("explorer").arg(path).spawn();
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = Command::new("xdg-open").arg(path).spawn();
}

/// Open a command window already set to a profile's folder, with
/// `CLAUDE_CONFIG_DIR` pointing at it, so Claude Code can be used with that
/// account ("Open terminal" in the options menu).
pub fn open_terminal(data_dir: &Path) {
    let _ = std::fs::create_dir_all(data_dir);
    #[cfg(windows)]
    {
        // The outer command only hands over to `start`, which opens the
        // terminal the person asked for; the outer one itself stays hidden.
        let _ = quiet(&mut Command::new("cmd"))
            .args(["/C", "start", "cmd", "/K"])
            .arg(format!(
                "cd /d \"{}\" && set CLAUDE_CONFIG_DIR={}",
                data_dir.display(),
                data_dir.display()
            ))
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        // Terminal opens any `.command` file in a new window and runs it. A
        // small one in the profile's folder sets things up and then hands
        // over to the person's own shell, so the window stays open.
        use std::os::unix::fs::PermissionsExt;
        let script = data_dir.join("open-terminal-here.command");
        let dir = data_dir.display().to_string().replace('\'', "'\\''");
        let body = format!(
            "#!/bin/bash\ncd '{dir}'\nexport CLAUDE_CONFIG_DIR='{dir}'\nclear\necho \"Claude profile folder: $CLAUDE_CONFIG_DIR\"\nexec \"${{SHELL:-/bin/zsh}}\" -l\n"
        );
        if std::fs::write(&script, body).is_ok() {
            let _ = std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755));
            let _ = Command::new("open").arg(&script).spawn();
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("x-terminal-emulator")
            .current_dir(data_dir)
            .env("CLAUDE_CONFIG_DIR", data_dir)
            .spawn();
    }
}

pub fn open_url(url: &str) {
    #[cfg(windows)]
    let _ = quiet(&mut Command::new("cmd")).args(["/C", "start", "", url]).spawn();
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = Command::new("xdg-open").arg(url).spawn();
}

#[cfg(test)]
mod tests {
    #[test]
    fn data_dir_is_matched_exactly() {
        use super::uses_dir;
        use std::path::Path;
        if cfg!(windows) {
            let dir = Path::new(r"C:\Users\a\AppData\Roaming\ClaudeProfile-12ab");
            let cmd = r#""C:\x\claude.exe" --user-data-dir=C:\Users\a\AppData\Roaming\ClaudeProfile-12ab"#;
            assert!(uses_dir(cmd, dir));
            assert!(uses_dir(&cmd.to_uppercase(), dir), "Windows paths ignore case");
            assert!(uses_dir(&format!("{cmd} --other"), dir));
            assert!(uses_dir(r#"x "--user-data-dir=C:\Users\a\AppData\Roaming\ClaudeProfile-12ab" y"#, dir));
            assert!(!uses_dir(&format!("{cmd}cd"), dir), "a longer name is another folder");
            assert!(!uses_dir(&format!("{cmd}\\sub"), dir));
            assert!(!uses_dir(r#""C:\x\claude.exe""#, dir));
        } else {
            let dir = Path::new("/Users/a/Library/Application Support/ClaudeProfile-12ab");
            let cmd = "/Applications/Claude.app/Contents/MacOS/Claude --user-data-dir=/Users/a/Library/Application Support/ClaudeProfile-12ab";
            assert!(uses_dir(cmd, dir));
            assert!(!uses_dir(&format!("{cmd}cd"), dir));
        }
    }

    /// Command lines are read from other processes (this test's own, here),
    /// and a found process can be watched and stopped like a started one.
    #[cfg(windows)]
    #[test]
    fn found_process_is_read_watched_and_stopped() {
        let me = super::command_line(std::process::id()).expect("own command line");
        assert!(me.contains("claudeswitcher") || me.contains("ClaudeSwitcher"), "{me}");
        let ping = std::path::PathBuf::from(std::env::var("SystemRoot").unwrap())
            .join("System32")
            .join("PING.EXE");
        let mut child = std::process::Command::new(&ping)
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let line = super::command_line(child.id()).expect("ping's command line");
        assert!(line.contains("-n 30 127.0.0.1"), "{line}");
        let mut l = super::Launcher::default();
        l.adopt("t", child.id());
        assert!(l.is_running("t"));
        assert!(l.reap().is_empty(), "still running");
        l.stop("t");
        let _ = child.wait();
        assert!(!super::alive(child.id()));
    }

    #[test]
    fn family_walks_down_the_tree() {
        // 1 → 10 → 100, 1 → 11; 2 is a stranger.
        let pairs = [(10, 1), (11, 1), (100, 10), (2, 0), (1, 0)];
        let mut fam = super::family_of(1, &pairs);
        fam.sort();
        assert_eq!(fam, vec![10, 11, 100]);
    }

    #[test]
    fn stop_reasons_are_sentences() {
        assert!(super::stop_reason(0xC000_0005).is_some());
        assert!(super::stop_reason(0).is_none());
    }

    #[test]
    fn missing_bundle_is_incomplete() {
        let dir = std::env::temp_dir().join(format!("cs-inst-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("claude.exe");
        std::fs::write(&exe, b"").unwrap();
        assert!(!super::install_is_complete(&exe));
        std::fs::create_dir_all(dir.join("resources")).unwrap();
        std::fs::write(dir.join("resources").join("app.asar"), b"").unwrap();
        assert!(cfg!(target_os = "macos") || super::install_is_complete(&exe));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Starts the real Claude Desktop on a throw-away data folder, checks it
    /// is followed, then stops it and checks nothing of it is left. Run with
    /// `cargo test --release real_launch -- --ignored --nocapture` on a
    /// computer that has Claude Desktop installed.
    #[test]
    #[ignore]
    fn real_launch_and_stop() {
        let mut l = super::Launcher::new("");
        println!("claude: {}", super::install_state(l.claude_path.as_deref()));
        assert!(l.usable(), "Claude Desktop is not installed here");
        let dir = std::env::temp_dir().join(format!("cs-real-{}", crate::model::new_id()));
        let route = l.launch("t", &dir).expect("launch");
        println!("route: {route:?}, pid {:?}", l.pid("t"));
        assert!(l.is_running("t"));
        // Give it time to put a window up and spawn its helpers.
        std::thread::sleep(std::time::Duration::from_secs(12));
        assert!(l.reap().is_empty(), "Claude exited by itself");
        let pid = l.pid("t").unwrap();
        let fam = super::descendants(pid);
        println!("helpers: {}, state: {:?}", fam.len(), l.state("t"));
        assert!(!fam.is_empty(), "no helper processes under Claude");
        if cfg!(windows) {
            assert_eq!(l.state("t"), super::InstanceState::Open, "no window on screen");
        }
        l.stop("t");
        assert!(!l.is_running("t"));
        std::thread::sleep(std::time::Duration::from_secs(2));
        let left: Vec<u32> = fam
            .iter()
            .copied()
            .filter(|p| !super::descendants(*p).is_empty() || super::main_window(*p).is_some())
            .collect();
        assert!(left.is_empty(), "helpers still alive: {left:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Read-only: point `DESK_CHECK_PID` at a running Claude main process.
    #[test]
    #[ignore]
    fn finds_family_and_window() {
        let pid: u32 = std::env::var("DESK_CHECK_PID").unwrap().parse().unwrap();
        let fam = super::descendants(pid);
        println!("helpers under {pid}: {}", fam.len());
        println!("window on screen: {}", super::main_window(pid).is_some());
        assert!(!fam.is_empty());
    }
}
