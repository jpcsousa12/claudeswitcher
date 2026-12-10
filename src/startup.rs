//! "Start with Windows" / "Open at login": register this programme to run
//! when the person signs in, and unregister it again.
//!
//! Windows: a value under `HKCU\…\CurrentVersion\Run`. macOS: a launch agent
//! in `~/Library/LaunchAgents`. Other Unix: an XDG autostart entry.

use std::path::PathBuf;

#[cfg_attr(target_os = "macos", allow(dead_code))]
const NAME: &str = "ClaudeSwitcher";
#[cfg(not(windows))]
const BUNDLE_ID: &str = "com.jpcsousa12.claudeswitcher";

fn own_path() -> Option<PathBuf> {
    std::env::current_exe().ok()
}

/// What to call the switch on this system.
pub fn label() -> &'static str {
    if cfg!(windows) {
        "Start with Windows"
    } else if cfg!(target_os = "macos") {
        "Open at login"
    } else {
        "Start with the session"
    }
}

/// Register or unregister. Returns a sentence when it could not be done.
pub fn set(enabled: bool) -> Result<(), String> {
    let exe = own_path().ok_or("Could not work out where this programme is.")?;
    if enabled {
        register(&exe)
    } else {
        unregister()
    }
}

#[cfg(windows)]
fn register(exe: &std::path::Path) -> Result<(), String> {
    let out = crate::launcher::quiet(&mut std::process::Command::new("reg"))
        .args([
            "add",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "/v",
            NAME,
            "/t",
            "REG_SZ",
            "/d",
            &format!("\"{}\"", exe.display()),
            "/f",
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg(windows)]
fn unregister() -> Result<(), String> {
    // A missing value is not a failure: the aim is for it to be absent.
    let _ = crate::launcher::quiet(&mut std::process::Command::new("reg"))
        .args([
            "delete",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "/v",
            NAME,
            "/f",
        ])
        .output();
    Ok(())
}

#[cfg(target_os = "macos")]
fn agent_path() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME").ok_or("HOME is not set.")?;
    Ok(PathBuf::from(home)
        .join("Library")
        .join("LaunchAgents")
        .join(format!("{BUNDLE_ID}.plist")))
}

#[cfg(target_os = "macos")]
fn register(exe: &std::path::Path) -> Result<(), String> {
    // When running from a bundle, open the bundle itself so macOS treats it as
    // the app rather than a bare programme.
    let mut target = exe.to_path_buf();
    for anc in exe.ancestors() {
        if anc.extension().map(|e| e == "app").unwrap_or(false) {
            target = anc.to_path_buf();
            break;
        }
    }
    let (program, args) = if target.extension().map(|e| e == "app").unwrap_or(false) {
        (
            "/usr/bin/open".to_string(),
            vec!["-a".to_string(), target.display().to_string()],
        )
    } else {
        (target.display().to_string(), Vec::new())
    };
    let mut argv = format!("    <string>{}</string>\n", xml(&program));
    for a in &args {
        argv.push_str(&format!("    <string>{}</string>\n", xml(a)));
    }
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{BUNDLE_ID}</string>
  <key>ProgramArguments</key>
  <array>
{argv}  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
"#
    );
    let path = agent_path()?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, plist).map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
fn unregister() -> Result<(), String> {
    let path = agent_path()?;
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn autostart_path() -> Result<PathBuf, String> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .ok_or("HOME is not set.")?;
    Ok(base.join("autostart").join(format!("{BUNDLE_ID}.desktop")))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn register(exe: &std::path::Path) -> Result<(), String> {
    let path = autostart_path()?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName={NAME}\nExec=\"{}\"\nX-GNOME-Autostart-enabled=true\n",
        exe.display()
    );
    std::fs::write(&path, entry).map_err(|e| e.to_string())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn unregister() -> Result<(), String> {
    let path = autostart_path()?;
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(target_os = "macos")]
fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    /// Registers this test programme to start at sign-in, checks the system
    /// has it, then takes it out again. Changes the real registration while
    /// it runs, so it is opt-in: `cargo test real_startup -- --ignored`.
    #[test]
    #[ignore]
    fn real_startup_round_trip() {
        super::set(true).expect("register");
        assert!(registered(), "not registered after set(true)");
        super::set(false).expect("unregister");
        assert!(!registered(), "still registered after set(false)");
    }

    #[cfg(windows)]
    fn registered() -> bool {
        let out = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                super::NAME,
            ])
            .output()
            .unwrap();
        out.status.success()
    }

    #[cfg(target_os = "macos")]
    fn registered() -> bool {
        super::agent_path().map(|p| p.is_file()).unwrap_or(false)
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn registered() -> bool {
        super::autostart_path().map(|p| p.is_file()).unwrap_or(false)
    }
}
