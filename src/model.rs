//! The data the manager keeps: profiles and settings.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Folder this app keeps its own files in.
pub const APP_DIR: &str = "ClaudeDeskManagerFree";
/// Prefix of a profile's Claude data folder (`Profile::FlatDirPrefix`).
pub const DATA_DIR_PREFIX: &str = "ClaudeProfile-";
/// The file inside a profile's data folder that Claude Desktop reads its MCP
/// servers from.
pub const CLAUDE_CONFIG_FILE: &str = "claude_desktop_config.json";

// ---------------------------------------------------------------- profile

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub color_index: usize,
    pub icon_index: usize,
    pub created_at: String,
    pub is_default_profile: bool,
    pub custom_data_dir: String,
    /// Open this profile by itself when the manager starts.
    pub auto_launch: bool,
    /// Open it again when its process stops with an error.
    pub auto_restart: bool,
    /// A key combination that opens or raises this profile from anywhere,
    /// e.g. `Ctrl+Alt+1`. Empty means none.
    pub hotkey: String,
    /// The `mcpServers` block written into this profile's
    /// `claude_desktop_config.json`, as JSON text.
    pub mcp_servers_json: String,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            id: new_id(),
            name: String::new(),
            color_index: 0,
            icon_index: 0,
            created_at: now_stamp(),
            is_default_profile: false,
            custom_data_dir: String::new(),
            auto_launch: false,
            auto_restart: false,
            hotkey: String::new(),
            mcp_servers_json: default_mcp_json(),
        }
    }
}

pub fn default_mcp_json() -> String {
    "{\n  \"mcpServers\": {}\n}".to_string()
}

impl Profile {
    pub fn new(name: &str, color_index: usize, icon_index: usize) -> Self {
        Self {
            name: name.to_string(),
            color_index,
            icon_index,
            ..Default::default()
        }
    }

    /// `UserDataDir`: the folder handed to Claude Desktop as
    /// `--user-data-dir="…"`. A custom folder wins when one is set.
    pub fn user_data_dir(&self) -> PathBuf {
        if !self.custom_data_dir.trim().is_empty() {
            return PathBuf::from(self.custom_data_dir.trim());
        }
        appdata_roaming().join(format!("{DATA_DIR_PREFIX}{}", self.id))
    }

    /// Put this profile's MCP servers into the file Claude Desktop reads.
    /// Only the `mcpServers` key is replaced; every other setting in the file
    /// is kept as it was.
    pub fn write_mcp_config(&self) -> Result<(), String> {
        let servers: serde_json::Value = serde_json::from_str(&self.mcp_servers_json)
            .map_err(|e| format!("Invalid JSON: {e}"))?;
        let servers = servers
            .get("mcpServers")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));
        let dir = self.user_data_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(CLAUDE_CONFIG_FILE);
        let mut doc: serde_json::Value = match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|_| serde_json::json!({})),
            Err(_) => serde_json::json!({}),
        };
        if !doc.is_object() {
            doc = serde_json::json!({});
        }
        doc["mcpServers"] = servers;
        let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| e.to_string())
    }
}

// ------------------------------------------------------------- validation

/// A profile name: 2–30 characters, letters, digits, spaces and dashes only,
/// no Windows-reserved name, no duplicate.
#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum NameCheck {
    Empty,
    TooShort,
    TooLong,
    BadChars,
    Reserved,
    Taken,
    Ok,
}

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

pub const NAME_MIN: usize = 2;
pub const NAME_MAX: usize = 30;

pub fn check_name(raw: &str, existing: &[String]) -> NameCheck {
    let name = raw.trim();
    if name.is_empty() {
        return NameCheck::Empty;
    }
    if name.chars().count() < NAME_MIN {
        return NameCheck::TooShort;
    }
    if name.chars().count() > NAME_MAX {
        return NameCheck::TooLong;
    }
    if !name
        .chars()
        .all(|c| c.is_alphanumeric() || c == ' ' || c == '-')
    {
        return NameCheck::BadChars;
    }
    let upper = name.to_uppercase();
    if RESERVED.contains(&upper.as_str()) {
        return NameCheck::Reserved;
    }
    if existing.iter().any(|e| e.trim().eq_ignore_ascii_case(name)) {
        return NameCheck::Taken;
    }
    NameCheck::Ok
}

pub fn name_message(c: NameCheck) -> &'static str {
    match c {
        NameCheck::Empty => "Enter a name.",
        NameCheck::TooShort => "Minimum 2 characters.",
        NameCheck::TooLong => "Maximum 30 characters.",
        NameCheck::BadChars => "Only letters, numbers, spaces and dashes.",
        NameCheck::Reserved => "That name is reserved by Windows, pick another one.",
        NameCheck::Taken => "A profile with that name already exists.",
        NameCheck::Ok => "Name available",
    }
}

// --------------------------------------------------------------- settings

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Start the manager when the person signs in to their computer.
    #[serde(alias = "start_with_windows")]
    pub start_with_system: bool,
    pub backup_enabled: bool,
    pub backup_destination: String,
    /// Unix seconds of the last backup, as text; empty when there was none.
    pub backup_last_run: String,
    pub backup_last_summary: String,
    pub backup_last_failed: bool,
    pub claude_path: String,
    /// Show each profile's plan usage, asked of claude.ai.
    pub show_usage: bool,
    /// A system notification when a limit gets close or runs out.
    pub usage_notify: bool,
    /// A small window, always on top, with the usage bars.
    pub usage_widget: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            start_with_system: false,
            backup_enabled: true,
            backup_destination: String::new(),
            backup_last_run: String::new(),
            backup_last_summary: String::new(),
            backup_last_failed: false,
            claude_path: String::new(),
            show_usage: true,
            usage_notify: true,
            usage_widget: false,
        }
    }
}

/// How often the automatic backup runs.
pub const BACKUP_INTERVAL_HOURS: u64 = 24;
/// Claude Code's own retention default.
pub const CLAUDE_CODE_RETENTION_DAYS: u32 = 30;

// ---------------------------------------------------------------- storage

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Store {
    #[serde(default)]
    pub profiles: Vec<Profile>,
    #[serde(default)]
    pub settings: Settings,
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Where this app keeps its own files: `%LOCALAPPDATA%` on Windows,
/// `~/Library/Application Support` on macOS, `~/.local/share` elsewhere.
pub fn local_appdata() -> PathBuf {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join("AppData").join("Local"))
    }
    #[cfg(target_os = "macos")]
    {
        home().join("Library").join("Application Support")
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".local").join("share"))
    }
}

/// Where profile data folders go: `%APPDATA%` on Windows (where Claude keeps
/// its own data), `~/Library/Application Support` on macOS, `~/.config`
/// elsewhere.
pub fn appdata_roaming() -> PathBuf {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join("AppData").join("Roaming"))
    }
    #[cfg(target_os = "macos")]
    {
        home().join("Library").join("Application Support")
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".config"))
    }
}

pub fn store_dir() -> PathBuf {
    local_appdata().join(APP_DIR)
}

pub fn store_path() -> PathBuf {
    store_dir().join("profiles.json")
}

#[cfg(test)]
pub fn load_store() -> Store {
    load_store_reporting().0
}

/// The profiles file, and where it was put aside when it could not be read.
/// An unreadable file is never written over: it is renamed to
/// `profiles.unreadable-<time>.json` and the app starts empty, saying so.
pub fn load_store_reporting() -> (Store, Option<PathBuf>) {
    load_from(&store_path())
}

fn load_from(path: &Path) -> (Store, Option<PathBuf>) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return (Store::default(), None);
    };
    match serde_json::from_str(&text) {
        Ok(store) => (store, None),
        Err(_) if text.trim().is_empty() => (Store::default(), None),
        Err(_) => {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let aside = path.with_file_name(format!("profiles.unreadable-{stamp}.json"));
            let kept = std::fs::rename(path, &aside).is_ok();
            (Store::default(), kept.then_some(aside))
        }
    }
}

/// Written to a side file first and then renamed over the old one, so a
/// crash or a second copy of the app never leaves half a file behind.
pub fn save_store(store: &Store) {
    let dir = store_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(text) = serde_json::to_string_pretty(store) {
        let tmp = dir.join(format!("profiles.{}.tmp", std::process::id()));
        if std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, store_path()).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

/// Folders in the data place that look like profile data but have no profile
/// pointing at them: orphans, which the app offers to adopt or delete.
pub fn orphan_data_dirs(profiles: &[Profile]) -> Vec<PathBuf> {
    let known: Vec<PathBuf> = profiles.iter().map(|p| p.user_data_dir()).collect();
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(appdata_roaming()) {
        for e in entries.flatten() {
            let path = e.path();
            if !path.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with(DATA_DIR_PREFIX) && !known.iter().any(|k| k == &path) {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u + 1 < UNITS.len() {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{} {}", bytes, UNITS[0])
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

// ------------------------------------------------------------------ utils

fn now_stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

pub fn new_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let salt = std::process::id() as u128;
    format!("{:x}", nanos ^ (salt << 48))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreadable_file_is_set_aside_not_lost() {
        let dir = std::env::temp_dir().join(format!("cs-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("profiles.json");
        assert!(load_from(&path).0.profiles.is_empty(), "no file: empty");
        std::fs::write(&path, "{ \"profiles\": [ broken").unwrap();
        let (store, aside) = load_from(&path);
        assert!(store.profiles.is_empty());
        let aside = aside.expect("kept aside");
        assert_eq!(std::fs::read_to_string(&aside).unwrap(), "{ \"profiles\": [ broken");
        assert!(!path.exists());
        std::fs::write(&path, r#"{"profiles":[],"settings":{}}"#).unwrap();
        assert_eq!(load_from(&path).1, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_are_checked() {
        let taken = vec!["Work".to_string()];
        assert_eq!(check_name("", &taken), NameCheck::Empty);
        assert_eq!(check_name("A", &taken), NameCheck::TooShort);
        assert_eq!(check_name("a!b", &taken), NameCheck::BadChars);
        assert_eq!(check_name("con", &taken), NameCheck::Reserved);
        assert_eq!(check_name(" work ", &taken), NameCheck::Taken);
        assert_eq!(check_name("Client A", &taken), NameCheck::Ok);
    }

    #[test]
    fn old_profile_files_still_load() {
        // A profile saved by an earlier build carries fields this one no
        // longer has, and may miss ones it added; both must load.
        let json = r#"{"profiles":[{"id":"abc","name":"Old","color_index":1,"icon_index":2,
            "created_at":"1","is_default_profile":false,"custom_data_dir":"",
            "auto_launch":true,"auto_restart":false,"remember_window_position":true,
            "window_placement":"","hotkey":"Ctrl+Alt+1","quick_prompt":"x",
            "notify_claude_code_done":false,"track_claude_code":false,
            "mcp_servers_json":"{}"}],
            "settings":{"start_with_windows":true,"language":"EN","theme":"Dark",
            "backup_enabled":false,"claude_path":""}}"#;
        let store: Store = serde_json::from_str(json).unwrap();
        assert_eq!(store.profiles.len(), 1);
        assert!(store.profiles[0].auto_launch);
        assert_eq!(store.profiles[0].hotkey, "Ctrl+Alt+1");
        assert!(store.settings.start_with_system);
        assert!(!store.settings.backup_enabled);
    }

    #[test]
    fn mcp_servers_land_in_claude_config() {
        let dir = std::env::temp_dir().join(format!("cs-mcp-{}", new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(CLAUDE_CONFIG_FILE),
            r#"{"preferences":{"menuBarEnabled":true},"mcpServers":{"old":{}}}"#,
        )
        .unwrap();
        let mut p = Profile::new("T", 0, 0);
        p.custom_data_dir = dir.display().to_string();
        p.mcp_servers_json = r#"{"mcpServers":{"fs":{"command":"npx"}}}"#.into();
        p.write_mcp_config().unwrap();
        let doc: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join(CLAUDE_CONFIG_FILE)).unwrap())
                .unwrap();
        assert_eq!(doc["preferences"]["menuBarEnabled"], true);
        assert_eq!(doc["mcpServers"]["fs"]["command"], "npx");
        assert!(doc["mcpServers"].get("old").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bytes_read_well() {
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(1536), "1.5 KB");
    }
}
