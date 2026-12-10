//! System-wide key combinations, one per profile: pressing one opens the
//! profile, or brings its window back when it is already running.
//!
//! Built on the `global-hotkey` crate (Windows, macOS, X11). The manager must
//! be created on the thread that runs the window's event loop, which is the
//! main thread here; events are polled once a frame.

use std::collections::HashMap;

use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager};

use crate::model::Profile;

pub struct Hotkeys {
    manager: Option<GlobalHotKeyManager>,
    /// Registered combination id → profile id.
    bound: HashMap<u32, (String, HotKey)>,
}

/// Turn the text a person types (`Ctrl+Alt+1`, `Cmd+Shift+W`) into a
/// combination. `Win` is accepted as the Windows key.
pub fn parse(text: &str) -> Result<HotKey, String> {
    let cleaned: String = text
        .split('+')
        .map(|t| {
            let t = t.trim();
            if t.eq_ignore_ascii_case("win") || t.eq_ignore_ascii_case("windows") {
                "Super".to_string()
            } else {
                t.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("+");
    cleaned
        .parse::<HotKey>()
        .map_err(|e| format!("Not a usable key combination: {e}"))
}

impl Hotkeys {
    pub fn new() -> Self {
        Self {
            manager: GlobalHotKeyManager::new().ok(),
            bound: HashMap::new(),
        }
    }

    /// True when the system let us register combinations at all.
    pub fn available(&self) -> bool {
        self.manager.is_some()
    }

    /// Register every profile's combination, dropping the ones that are gone.
    /// Returns a sentence for each combination that could not be registered,
    /// which usually means another programme already holds it.
    pub fn sync(&mut self, profiles: &[Profile]) -> Vec<String> {
        let mut problems = Vec::new();
        let Some(manager) = self.manager.as_ref() else {
            return problems;
        };
        let wanted: HashMap<String, HotKey> = profiles
            .iter()
            .filter(|p| !p.hotkey.trim().is_empty())
            .filter_map(|p| match parse(&p.hotkey) {
                Ok(h) => Some((p.id.clone(), h)),
                Err(e) => {
                    problems.push(format!("\"{}\": {e}", p.name));
                    None
                }
            })
            .collect();

        // Drop what is no longer wanted or has changed.
        let stale: Vec<u32> = self
            .bound
            .iter()
            .filter(|(_, (pid, hk))| wanted.get(pid) != Some(hk))
            .map(|(id, _)| *id)
            .collect();
        for id in stale {
            if let Some((_, hk)) = self.bound.remove(&id) {
                let _ = manager.unregister(hk);
            }
        }

        // Add what is new.
        for (pid, hk) in wanted {
            if self.bound.values().any(|(b, _)| b == &pid) {
                continue;
            }
            match manager.register(hk) {
                Ok(()) => {
                    self.bound.insert(hk.id(), (pid, hk));
                }
                Err(e) => {
                    let name = profiles
                        .iter()
                        .find(|p| p.id == pid)
                        .map(|p| p.name.as_str())
                        .unwrap_or("profile");
                    problems.push(format!("\"{name}\": {e}"));
                }
            }
        }
        problems
    }

    /// Profiles whose combination was pressed since the last call.
    pub fn pressed(&self) -> Vec<String> {
        let mut out = Vec::new();
        while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
            if ev.state() != global_hotkey::HotKeyState::Pressed {
                continue;
            }
            if let Some((pid, _)) = self.bound.get(&ev.id()) {
                out.push(pid.clone());
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    /// Registers a combination with the real system and takes it back.
    /// Opt-in, because it needs a desktop session:
    /// `cargo test real_hotkey -- --ignored`.
    #[test]
    #[ignore]
    fn real_hotkey_registers() {
        let mut hk = super::Hotkeys::new();
        assert!(hk.available(), "no hotkey manager on this system");
        let mut p = crate::model::Profile::new("Hot", 0, 0);
        p.hotkey = "Ctrl+Alt+Shift+F11".into();
        let problems = hk.sync(std::slice::from_ref(&p));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(hk.bound.len(), 1);
        p.hotkey.clear();
        hk.sync(std::slice::from_ref(&p));
        assert!(hk.bound.is_empty());
    }

    #[test]
    fn common_spellings_parse() {
        assert!(super::parse("Ctrl+Alt+1").is_ok());
        assert!(super::parse("Win+Shift+C").is_ok());
        assert!(super::parse("Cmd+F2").is_ok());
        assert!(super::parse("ctrl + alt + k").is_ok());
        assert!(super::parse("Ctrl+").is_err());
        assert!(super::parse("Ctrl+Alt+Q+W").is_err());
    }
}
