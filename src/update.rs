//! Updating the app in place from the project's GitHub releases.
//!
//! Nothing happens on its own: the check runs only when the person presses
//! "Check for updates". The new file is checked against the release's
//! SHA256SUMS.txt before it replaces the running one, and the app then
//! starts again from the same place.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::APP_VERSION;

const LATEST: &str = "https://api.github.com/repos/jpcsousa12/claudeswitcher/releases/latest";
/// The flag the new copy is started with, followed by the old copy's pid.
pub const UPDATED_FLAG: &str = "--updated-from";

/// A newer release, and the file of it that fits this computer.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub page: String,
    asset_name: String,
    asset_url: String,
    sums_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Installing(String),
    /// The new copy is running; this one should close.
    Restarting,
    Failed(String),
}

/// What a background job reports.
pub type Message = Status;

/// Ask GitHub for the latest release, on its own thread.
pub fn check() -> Receiver<Message> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(match latest() {
            Ok(Some(r)) => Status::Available(r),
            Ok(None) => Status::UpToDate,
            Err(e) => Status::Failed(e),
        });
    });
    rx
}

/// Download, check and put the release in place, then start it, on its own
/// thread. Sends `Installing` while it works.
pub fn install(r: Release) -> Receiver<Message> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(Status::Installing(format!("Downloading {}…", r.version)));
        let _ = tx.send(match apply(&r) {
            Ok(()) => Status::Restarting,
            Err(e) => Status::Failed(e),
        });
    });
    rx
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(300)))
        .http_status_as_error(false)
        .build()
        .into()
}

fn get(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let mut resp = agent()
        .get(url)
        .header("User-Agent", &format!("ClaudeSwitcher/{APP_VERSION}"))
        .header("Accept", "application/vnd.github+json, application/octet-stream")
        .call()
        .map_err(|e| format!("could not reach GitHub: {e}"))?;
    let status = resp.status().as_u16();
    if status != 200 {
        return Err(format!("GitHub answered HTTP {status}"));
    }
    resp.body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|e| format!("download broke off: {e}"))
}

fn latest() -> Result<Option<Release>, String> {
    let body = get(LATEST, 1 << 20)?;
    let v: Value = serde_json::from_slice(&body).map_err(|e| format!("odd answer from GitHub: {e}"))?;
    release_from(&v, APP_VERSION, asset_suffix())
}

/// The end of the release file's name for this computer.
fn asset_suffix() -> &'static str {
    if cfg!(windows) {
        "-windows-x64.exe"
    } else if cfg!(target_os = "macos") {
        "-macos-universal.zip"
    } else {
        "-linux"
    }
}

/// Pick the release apart. `None` when it is not newer than `current`.
fn release_from(v: &Value, current: &str, suffix: &str) -> Result<Option<Release>, String> {
    let tag = v
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or("the release has no version")?;
    let version = tag.trim_start_matches('v').to_string();
    let (Some(new), Some(old)) = (parse_version(&version), parse_version(current)) else {
        return Err(format!("cannot compare versions {version} and {current}"));
    };
    if new <= old {
        return Ok(None);
    }
    let assets = v.get("assets").and_then(Value::as_array).cloned().unwrap_or_default();
    let find = |pred: &dyn Fn(&str) -> bool| {
        assets.iter().find_map(|a| {
            let name = a.get("name")?.as_str()?;
            let url = a.get("browser_download_url")?.as_str()?;
            pred(name).then(|| (name.to_string(), url.to_string()))
        })
    };
    let (asset_name, asset_url) = find(&|n| n.ends_with(suffix))
        .ok_or_else(|| format!("version {version} has no file for this computer"))?;
    let sums_url = find(&|n| n == "SHA256SUMS.txt").map(|(_, u)| u);
    let page = v
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or(crate::REPO_URL)
        .to_string();
    Ok(Some(Release {
        version,
        page,
        asset_name,
        asset_url,
        sums_url,
    }))
}

/// A made-up newer release, for screenshots.
pub fn demo(version: &str) -> Release {
    Release {
        version: version.into(),
        page: crate::REPO_URL.into(),
        asset_name: String::new(),
        asset_url: String::new(),
        sums_url: None,
    }
}

fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let core = s.split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    Some((it.next()??, it.next().unwrap_or(Some(0))?, it.next().unwrap_or(Some(0))?))
}

/// The checksum SHA256SUMS.txt gives for `name`.
fn expected_sum(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let sum = parts.next()?;
        let file = parts.next()?.trim_start_matches('*');
        (file == name).then(|| sum.to_ascii_lowercase())
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Download the file and check it against the release's checksums.
fn download(r: &Release) -> Result<Vec<u8>, String> {
    let sums_url = r
        .sums_url
        .as_ref()
        .ok_or("the release has no checksums, so it is not installed")?;
    let sums = String::from_utf8_lossy(&get(sums_url, 1 << 16)?).into_owned();
    let want = expected_sum(&sums, &r.asset_name)
        .ok_or("the release's checksums do not list its file")?;
    let bytes = get(&r.asset_url, 512 << 20)?;
    let got = hex(&Sha256::digest(&bytes));
    if got != want {
        return Err("the download does not match its checksum, so it was not installed".into());
    }
    Ok(bytes)
}

/// Where the old copy is put aside while the new one runs.
fn aside(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = match name.strip_suffix(".exe") {
        Some(stem) => format!("{stem}.old.exe"),
        None => format!("{name}.old"),
    };
    path.with_file_name(name)
}

/// Remove what an earlier update left behind. Called at start.
pub fn clean_up() {
    if let Some(target) = target() {
        let _ = std::fs::remove_file(target.with_file_name("ClaudeSwitcher.update.exe"));
        let old = aside(&target);
        if old.is_dir() {
            let _ = std::fs::remove_dir_all(&old);
        } else if old.exists() {
            let _ = std::fs::remove_file(&old);
        }
    }
}

/// What gets replaced: the .exe on Windows, the .app bundle on macOS.
fn target() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    if cfg!(target_os = "macos") {
        exe.ancestors()
            .find(|p| p.extension().map(|e| e == "app").unwrap_or(false))
            .map(Path::to_path_buf)
    } else {
        Some(exe)
    }
}

fn permission_hint(e: std::io::Error, dir: &Path) -> String {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        format!(
            "this account cannot write to {}. Download the new version from the releases page instead",
            dir.display()
        )
    } else {
        e.to_string()
    }
}

#[cfg(windows)]
fn apply(r: &Release) -> Result<(), String> {
    use std::process::Command;
    let exe = target().ok_or("cannot tell where this app is")?;
    let bytes = download(r)?;
    let old = swap_exe(&exe, &bytes)?;
    Command::new(&exe)
        .args([UPDATED_FLAG, &std::process::id().to_string()])
        .spawn()
        .map_err(|e| {
            let _ = std::fs::remove_file(&exe);
            let _ = std::fs::rename(&old, &exe);
            format!("the new version would not start: {e}")
        })?;
    Ok(())
}

/// Put `bytes` where `exe` is, keeping the old file aside. Returns where
/// the old file went. On any failure the old file is put back.
#[cfg(windows)]
fn swap_exe(exe: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let dir = exe.parent().ok_or("cannot tell where this app is")?;
    let fresh = exe.with_file_name("ClaudeSwitcher.update.exe");
    std::fs::write(&fresh, bytes).map_err(|e| permission_hint(e, dir))?;
    let old = aside(exe);
    let _ = std::fs::remove_file(&old);
    // A running .exe can be renamed, though not overwritten.
    if let Err(e) = std::fs::rename(exe, &old) {
        let _ = std::fs::remove_file(&fresh);
        return Err(permission_hint(e, dir));
    }
    if let Err(e) = std::fs::rename(&fresh, exe) {
        let _ = std::fs::rename(&old, exe);
        let _ = std::fs::remove_file(&fresh);
        return Err(e.to_string());
    }
    Ok(old)
}

#[cfg(target_os = "macos")]
fn apply(r: &Release) -> Result<(), String> {
    use std::process::Command;
    let bundle = target().ok_or(
        "this copy is not inside ClaudeSwitcher.app. Download the new version from the releases page instead",
    )?;
    let dir = bundle.parent().ok_or("cannot tell where this app is")?.to_path_buf();
    let bytes = download(r)?;
    // Unpack next to the bundle, so the swap is a rename on one disk.
    let work = dir.join(".ClaudeSwitcher-update");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| permission_hint(e, &dir))?;
    let zip = work.join(&r.asset_name);
    std::fs::write(&zip, &bytes).map_err(|e| e.to_string())?;
    let ok = Command::new("ditto")
        .args(["-x", "-k"])
        .arg(&zip)
        .arg(&work)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let fresh = work.join("ClaudeSwitcher.app");
    if !ok || !fresh.is_dir() {
        let _ = std::fs::remove_dir_all(&work);
        return Err("could not unpack the new version".into());
    }
    let old = aside(&bundle);
    let _ = std::fs::remove_dir_all(&old);
    if let Err(e) = std::fs::rename(&bundle, &old) {
        let _ = std::fs::remove_dir_all(&work);
        return Err(permission_hint(e, &dir));
    }
    if let Err(e) = std::fs::rename(&fresh, &bundle) {
        let _ = std::fs::rename(&old, &bundle);
        let _ = std::fs::remove_dir_all(&work);
        return Err(e.to_string());
    }
    let _ = std::fs::remove_dir_all(&work);
    Command::new("open")
        .arg("-n")
        .arg(&bundle)
        .args(["--args", UPDATED_FLAG, &std::process::id().to_string()])
        .spawn()
        .map_err(|e| format!("the new version would not start: {e}"))?;
    Ok(())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn apply(_r: &Release) -> Result<(), String> {
    Err("updating in place works on Windows and macOS only".into())
}

/// Started by an update: wait for the old copy to close, so the two never
/// hold the hotkeys or the profiles file at the same time.
pub fn wait_for(pid: u32) {
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while std::time::Instant::now() < deadline && alive(pid) {
        std::thread::sleep(Duration::from_millis(150));
    }
}

#[cfg(windows)]
fn alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if h.is_null() {
            return false;
        }
        let running = WaitForSingleObject(h, 0) == WAIT_TIMEOUT;
        CloseHandle(h);
        running
    }
}

#[cfg(not(windows))]
fn alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn answer(tag: &str) -> Value {
        json!({
            "tag_name": tag,
            "html_url": "https://github.com/jpcsousa12/claudeswitcher/releases/tag/v9",
            "assets": [
                {"name": format!("ClaudeSwitcher-{tag}-windows-x64.exe"), "browser_download_url": "https://x/exe"},
                {"name": format!("ClaudeSwitcher-{tag}-macos-universal.zip"), "browser_download_url": "https://x/zip"},
                {"name": "SHA256SUMS.txt", "browser_download_url": "https://x/sums"}
            ]
        })
    }

    #[test]
    fn newer_release_is_found() {
        let r = release_from(&answer("v1.2.0"), "1.1.0", "-windows-x64.exe")
            .unwrap()
            .unwrap();
        assert_eq!(r.version, "1.2.0");
        assert_eq!(r.asset_url, "https://x/exe");
        assert_eq!(r.sums_url.as_deref(), Some("https://x/sums"));
        let mac = release_from(&answer("v1.2.0"), "1.1.0", "-macos-universal.zip")
            .unwrap()
            .unwrap();
        assert_eq!(mac.asset_name, "ClaudeSwitcher-v1.2.0-macos-universal.zip");
    }

    #[test]
    fn same_or_older_is_up_to_date() {
        assert_eq!(release_from(&answer("v1.1.0"), "1.1.0", "-windows-x64.exe"), Ok(None));
        assert_eq!(release_from(&answer("v1.0.9"), "1.1.0", "-windows-x64.exe"), Ok(None));
        assert!(release_from(&answer("v1.10.0"), "1.9.0", "-windows-x64.exe").unwrap().is_some());
    }

    #[test]
    fn missing_file_is_an_error() {
        assert!(release_from(&answer("v2.0.0"), "1.1.0", "-linux").is_err());
        assert!(release_from(&json!({}), "1.1.0", "-linux").is_err());
    }

    #[test]
    fn checksums_are_read() {
        let sums = "abc123  ClaudeSwitcher-v1.2.0-windows-x64.exe\nDEF456 *SHA.zip\n";
        assert_eq!(
            expected_sum(sums, "ClaudeSwitcher-v1.2.0-windows-x64.exe").as_deref(),
            Some("abc123")
        );
        assert_eq!(expected_sum(sums, "SHA.zip").as_deref(), Some("def456"));
        assert_eq!(expected_sum(sums, "other"), None);
        assert_eq!(hex(&Sha256::digest(b"abc"))[..8], *"ba7816bf");
    }

    #[test]
    fn old_copy_name() {
        assert_eq!(
            aside(Path::new("C:/a/ClaudeSwitcher.exe")),
            PathBuf::from("C:/a/ClaudeSwitcher.old.exe")
        );
        assert_eq!(
            aside(Path::new("/Applications/ClaudeSwitcher.app")),
            PathBuf::from("/Applications/ClaudeSwitcher.app.old")
        );
    }

    /// The swap works on a running .exe: this test's own copy is run, then
    /// replaced while it runs.
    #[cfg(windows)]
    #[test]
    fn running_exe_is_swapped() {
        let dir = std::env::temp_dir().join(format!("cs-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("ClaudeSwitcher.exe");
        // ping.exe waits a few seconds, standing in for the running app.
        let ping = std::path::PathBuf::from(std::env::var("SystemRoot").unwrap())
            .join("System32")
            .join("PING.EXE");
        std::fs::copy(&ping, &exe).unwrap();
        let mut child = std::process::Command::new(&exe)
            .args(["-n", "4", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        assert!(std::fs::write(&exe, b"new").is_err(), "a running .exe cannot be overwritten");
        let old = swap_exe(&exe, b"new").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert_eq!(old, dir.join("ClaudeSwitcher.old.exe"));
        assert!(old.exists());
        assert!(!dir.join("ClaudeSwitcher.update.exe").exists());
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Downloads the latest release and checks it against its checksums:
    /// `cargo test real_download -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_download() {
        let body = get(LATEST, 1 << 20).unwrap();
        let v: Value = serde_json::from_slice(&body).unwrap();
        let r = release_from(&v, "0.0.1", asset_suffix()).unwrap().unwrap();
        let bytes = download(&r).unwrap();
        println!("{} {}: {} bytes, checksum matches", r.version, r.asset_name, bytes.len());
    }

    /// Asks GitHub for real: `cargo test real_update_check -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_update_check() {
        println!("{:?}", latest());
    }
}
