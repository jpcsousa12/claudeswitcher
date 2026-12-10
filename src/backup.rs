//! The local backup the original keeps behind the Pro licence.
//!
//! What it copies, in the original's own words: Claude Code conversations
//! (including the Code tab), Cowork sessions with the files dropped in and the
//! files they produced, and the settings (MCP servers). Nothing in Claude is
//! ever changed or deleted, and a copy is never deleted when Claude deletes
//! the original. Sign-in material (passwords, tokens, cookies) is never
//! copied. Layout of the destination, one folder per profile:
//!
//! ```text
//! <profile>/claude-code/   conversations (.jsonl), memory, settings
//! <profile>/cowork/        session card, audit.jsonl, uploads, outputs
//! <profile>/code-tab/      Code tab session cards
//! <profile>/desktop/       Claude Desktop settings (MCP servers)
//! <profile>/.versions/     older copies of a file that shrank
//! ```
//!
//! Here it is a plain setting, on by default, with no tier attached.

use std::path::{Path, PathBuf};

use crate::model::Profile;

/// The folders inside a profile's data folder worth keeping, and where each
/// one lands in the backup.
const SOURCES: [(&str, &str); 5] = [
    ("claude-code", "claude-code"),
    ("claude-code-sessions", "claude-code-sessions"),
    ("cowork", "cowork"),
    ("code-tab", "code-tab"),
    ("desktop", "desktop"),
];

/// Single files at the top of the data folder worth keeping: the settings
/// Claude Desktop reads (MCP servers among them).
const FILES: [&str; 1] = [crate::model::CLAUDE_CONFIG_FILE];

/// Anything that is used to sign in is skipped on purpose.
const NEVER_COPY: [&str; 8] = [
    "cookies",
    "cookies-journal",
    "login data",
    "local state",
    "network",
    "session storage",
    "web data",
    "credentials",
];

#[derive(Clone, Debug, Default)]
pub struct ScanResult {
    pub profile_name: String,
    pub files: u64,
    pub bytes: u64,
}

#[derive(Clone, Debug, Default)]
pub struct RunResult {
    pub profile_name: String,
    pub copied: u64,
    pub retry: u64,
    pub bytes: u64,
    pub failed: bool,
}

pub fn default_destination() -> PathBuf {
    let base = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Documents").join("Claude backup")
}


fn skip(name: &str) -> bool {
    let lower = name.to_lowercase();
    NEVER_COPY.iter().any(|n| lower == *n)
}

/// Count what exists on this PC without writing anything.
pub fn scan(profiles: &[Profile]) -> Vec<ScanResult> {
    profiles
        .iter()
        .map(|p| {
            let root = p.user_data_dir();
            let mut files = 0;
            let mut bytes = 0;
            for (src, _) in SOURCES {
                let dir = root.join(src);
                if dir.is_dir() {
                    let (f, b) = count(&dir);
                    files += f;
                    bytes += b;
                }
            }
            for name in FILES {
                if let Ok(m) = std::fs::metadata(root.join(name)) {
                    files += 1;
                    bytes += m.len();
                }
            }
            ScanResult {
                profile_name: p.name.clone(),
                files,
                bytes,
            }
        })
        .collect()
}

fn count(dir: &Path) -> (u64, u64) {
    let mut files = 0;
    let mut bytes = 0;
    let mut stack = vec![dir.to_path_buf()];
    let mut guard = 0u32;
    while let Some(d) = stack.pop() {
        guard += 1;
        if guard > 4000 {
            break;
        }
        if let Ok(entries) = std::fs::read_dir(&d) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if skip(&name) {
                    continue;
                }
                match e.metadata() {
                    Ok(m) if m.is_dir() => stack.push(e.path()),
                    Ok(m) => {
                        files += 1;
                        bytes += m.len();
                    }
                    Err(_) => {}
                }
            }
        }
    }
    (files, bytes)
}

/// Copy everything worth keeping. A copy is kept even after Claude deletes its
/// original, and a file that shrank is moved aside into `.versions` first.
pub fn run(profiles: &[Profile], destination: &Path) -> Vec<RunResult> {
    let mut out = Vec::new();
    for p in profiles {
        let mut r = RunResult {
            profile_name: p.name.clone(),
            ..Default::default()
        };
        let safe_name: String = p
            .name
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '-' || c == ' ' { c } else { '_' })
            .collect();
        let target_root = destination.join(safe_name.trim());
        if std::fs::create_dir_all(&target_root).is_err() {
            r.failed = true;
            out.push(r);
            continue;
        }
        let root = p.user_data_dir();
        for (src, dst) in SOURCES {
            let from = root.join(src);
            if !from.is_dir() {
                continue;
            }
            let to = target_root.join(dst);
            copy_tree(&from, &to, &target_root.join(".versions"), &mut r);
        }
        for name in FILES {
            let from = root.join(name);
            if from.is_file() {
                copy_file(&from, &target_root.join(name), &target_root.join(".versions"), &mut r);
            }
        }
        out.push(r);
    }
    out
}

/// The same copy, done on its own thread so the window keeps answering while
/// a big folder is copied. The result arrives on the returned channel.
pub fn spawn(profiles: Vec<Profile>, destination: PathBuf) -> std::sync::mpsc::Receiver<Vec<RunResult>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(run(&profiles, &destination));
    });
    rx
}

/// Seconds since the Unix epoch, now.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Whether the daily backup is due: never run, or run more than
/// `BACKUP_INTERVAL_HOURS` ago.
pub fn is_due(last_run: &str) -> bool {
    match last_run.trim().parse::<u64>() {
        Ok(last) => now_secs().saturating_sub(last) >= crate::model::BACKUP_INTERVAL_HOURS * 3600,
        Err(_) => true,
    }
}

fn copy_file(src: &Path, dst: &Path, versions: &Path, r: &mut RunResult) {
    let name = dst.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    // Keep the older copy when the new one is smaller, so nothing a
    // shrinking file used to hold is lost.
    if let (Ok(new), Ok(old)) = (std::fs::metadata(src), std::fs::metadata(dst)) {
        if new.len() < old.len() {
            let _ = std::fs::create_dir_all(versions);
            let _ = std::fs::copy(dst, versions.join(&name));
        }
    }
    match std::fs::copy(src, dst) {
        Ok(n) => {
            r.copied += 1;
            r.bytes += n;
        }
        Err(_) => r.retry += 1,
    }
}

fn copy_tree(from: &Path, to: &Path, versions: &Path, r: &mut RunResult) {
    if std::fs::create_dir_all(to).is_err() {
        r.failed = true;
        return;
    }
    let Ok(entries) = std::fs::read_dir(from) else {
        r.retry += 1;
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if skip(&name) {
            continue;
        }
        let src = e.path();
        let dst = to.join(&name);
        match e.metadata() {
            Ok(m) if m.is_dir() => copy_tree(&src, &dst, versions, r),
            Ok(_) => copy_file(&src, &dst, versions, r),
            Err(_) => r.retry += 1,
        }
    }
}

pub fn summarise(results: &[RunResult]) -> String {
    let profiles = results.len();
    let files: u64 = results.iter().map(|r| r.copied).sum();
    let retry: u64 = results.iter().map(|r| r.retry).sum();
    let bytes: u64 = results.iter().map(|r| r.bytes).sum();
    format!(
        "{profiles} profiles, {files} files, {} copied, {retry} to retry",
        crate::model::human_bytes(bytes)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_copies_sources_and_keeps_secrets_out() {
        let base = std::env::temp_dir().join(format!("cs-bk-{}", crate::model::new_id()));
        let data = base.join("data");
        std::fs::create_dir_all(data.join("claude-code").join("memory")).unwrap();
        std::fs::write(data.join("claude-code").join("memory").join("a.md"), b"hello").unwrap();
        std::fs::write(data.join("claude-code").join("Cookies"), b"secret").unwrap();
        std::fs::write(data.join(crate::model::CLAUDE_CONFIG_FILE), b"{}").unwrap();
        std::fs::write(data.join("Login Data"), b"secret").unwrap();
        let mut p = Profile::new("Test Profile", 0, 0);
        p.custom_data_dir = data.display().to_string();

        let dest = base.join("out");
        let results = run(std::slice::from_ref(&p), &dest);
        assert_eq!(results.len(), 1);
        assert!(!results[0].failed);
        assert_eq!(results[0].copied, 2);
        let out = dest.join("Test Profile");
        assert!(out.join("claude-code").join("memory").join("a.md").is_file());
        assert!(out.join(crate::model::CLAUDE_CONFIG_FILE).is_file());
        assert!(!out.join("claude-code").join("Cookies").exists());
        assert!(!out.join("Login Data").exists());

        // A file that shrank keeps its older copy aside.
        std::fs::write(data.join("claude-code").join("memory").join("a.md"), b"hi").unwrap();
        run(std::slice::from_ref(&p), &dest);
        assert_eq!(std::fs::read(out.join(".versions").join("a.md")).unwrap(), b"hello");
        assert_eq!(std::fs::read(out.join("claude-code").join("memory").join("a.md")).unwrap(), b"hi");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn due_when_never_run_or_a_day_old() {
        assert!(is_due(""));
        assert!(is_due(&(now_secs() - 25 * 3600).to_string()));
        assert!(!is_due(&now_secs().to_string()));
    }
}
