<p align="center">
  <img src="assets/logo.svg" alt="ClaudeSwitcher logo" width="140">
</p>

<h1 align="center">Welcome to ClaudeSwitcher 👋</h1>

<p align="center">
  <img alt="Version" src="https://img.shields.io/badge/version-1.1.2-blue.svg?cacheSeconds=2592000" />
  <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS-0078D6" />
  <img alt="Rust" src="https://img.shields.io/badge/made%20with-Rust-B7410E?logo=rust&logoColor=white" />
  <img alt="egui" src="https://img.shields.io/badge/UI-egui-orange" />
  <a href="https://github.com/jpcsousa12/claudeswitcher/actions/workflows/ci.yml">
    <img alt="CI" src="https://github.com/jpcsousa12/claudeswitcher/actions/workflows/ci.yml/badge.svg" />
  </a>
  <a href="LICENSE">
    <img alt="License: EUPL 1.2" src="https://img.shields.io/badge/license-EUPL%201.2-blue.svg" />
  </a>
  <a href="https://github.com/jpcsousa12">
    <img alt="GitHub: jpcsousa12" src="https://img.shields.io/badge/GitHub-jpcsousa12-181717?logo=github" />
  </a>
</p>

> Run several Claude Desktop accounts side by side, on Windows and macOS.
> `ClaudeSwitcher` gives every profile its own data folder, so each one keeps its own sign-in, chats and settings — open as many as you like, at the same time.

## ✨ Demo

<p align="center">
  <img src="docs/screenshot.png" alt="ClaudeSwitcher main window" width="579">
</p>

## 🚀 Features

- 👥 **Unlimited profiles** — each one is a separate Claude Desktop with its own account and data folder.
- 🪟 **Run them all at once** — no cap on how many are open together.
- 👀 **Honest status** — *Running*, *Hidden, still running* (Claude only hides when you close its window; Windows) or *Stopped*. Profiles left open across a restart or an update are recognised by their data folder.
- 🔝 **Bring to front / Show window** — raises the window, or brings back one that was closed to the tray or menu bar.
- ⏹️ **Real stop** — ends Claude and all its helper processes, no console flashing.
- ⌨️ **Global hotkeys** — one key combination per profile opens it, or raises it, from any app.
- 📊 **Plan usage per profile** — session (5 h), weekly and per-model limits such as Fable's, each with its reset time, in green, yellow and red.
- 🔔 **Limit notifications** — a system notification when a limit passes claude.ai's warning mark, its critical mark, or runs out.
- 🪟 **Usage widget** — a small see-through window, always on top, with every profile's bars.
- 🔌 **MCP servers per profile** — edit the `mcpServers` block and it is written into that profile's `claude_desktop_config.json`.
- 🎨 **Colours and marks** — pick a colour and an icon per profile.
- 💾 **Automatic backup** — copies each profile's Claude Code conversations, Cowork sessions and settings every 24 hours, without ever copying sign-in secrets. "Back up now" at any time.
- 🚦 **Launch at startup / Restart on crash** per profile, and **Start with Windows / Open at login** for the app itself.
- ⬆️ **Update in one click** — *Settings › Updates* checks GitHub for a newer release, downloads it, checks it against the release's checksums and restarts on it. Open profiles stay open.
- 📤 **Export / import** profiles as text, and **diagnostics** you can copy into a bug report.
- 🔎 **Finds Claude by itself** — the Microsoft Store build or a classic install on Windows, `Claude.app` on macOS — and tells you plainly when an install is broken.

## 📦 Install

### Download

Grab the file for your system from the [Releases](https://github.com/jpcsousa12/claudeswitcher/releases) page.

| System | File | Notes |
| --- | --- | --- |
| Windows 10 / 11 (64-bit) | `ClaudeSwitcher-…-windows-x64.exe` | No installer: put it anywhere and run it. If SmartScreen warns, choose *More info → Run anyway*. |
| macOS 11+ (Apple silicon and Intel) | `ClaudeSwitcher-…-macos-universal.dmg` | Drag `ClaudeSwitcher.app` to Applications. The app is not notarised, so the first time **right-click → Open → Open**, or run `xattr -dr com.apple.quarantine /Applications/ClaudeSwitcher.app`. |

Every release ships a `SHA256SUMS.txt`.

### Build from source

You need [Rust](https://rustup.rs/) (stable).

```sh
git clone https://github.com/jpcsousa12/claudeswitcher.git
cd claudeswitcher
cargo build --release
```

The program is then at `target/release/ClaudeSwitcher.exe` (Windows) or `target/release/ClaudeSwitcher` (macOS). To get a proper `.app` bundle on macOS:

```sh
scripts/package-macos.sh target/release/ClaudeSwitcher dist
open dist/ClaudeSwitcher.app
```

## 🛠️ Usage

1. Install [Claude Desktop](https://claude.ai/download) if you haven't already.
2. Open **ClaudeSwitcher** — it detects Claude on its own (status bar: *Claude detected*).
3. Click **+ Add a profile**, give it a name, a colour and a mark.
4. Press **Open an instance** on any profile and sign in with the account you want for it.
5. Use **…** on a card for everything else: rename, hotkey, MCP servers, launch at startup, data folder, terminal, delete.

### Where things live

| | Windows | macOS |
| --- | --- | --- |
| Profiles and settings | `%LOCALAPPDATA%\ClaudeDeskManagerFree\profiles.json` | `~/Library/Application Support/ClaudeDeskManagerFree/profiles.json` |
| A profile's Claude data | `%APPDATA%\ClaudeProfile-<id>` | `~/Library/Application Support/ClaudeProfile-<id>` |
| Backups (default) | `Documents\Claude backup` | `~/Documents/Claude backup` |

### Global hotkeys

Set one per profile from the **…** menu, for example `Ctrl+Alt+1` on Windows or `Cmd+Alt+1` on macOS. Pressing it opens the profile, or brings its window back when it is already running. Modifiers: Ctrl, Alt (Option), Shift, Win / Cmd. Keys: A–Z, 0–9, F1–F12. If another program already holds the combination, the app says so.

### Plan usage

Every 5 minutes each signed-in profile asks claude.ai for the same numbers its **Settings › Usage** page shows: the 5-hour session, the week, any per-model weekly limit (Fable, for example) and the monthly extra usage when it is on. The bars sit under each profile, and the gauge button in the title bar opens a small always-on-top widget with all of them. Notifications follow claude.ai's own thresholds (75 % and 90 % today) and the moment a limit runs out. All three can be switched off under **Settings › Plan usage**.

The request uses the profile's own claude.ai sign-in, read from its cookie store and decrypted for the current user only (Windows DPAPI, or the macOS Keychain, which asks once). On Windows a running Claude keeps its cookie store closed to other programs, so the sign-in is read while the profile is closed: when you open it from ClaudeSwitcher, after Stop, or whenever it is found closed. It is then kept in `usage-sign-ins.bin` beside the profiles file, encrypted with DPAPI so only your Windows account can read it, the same protection Claude gives its own cookies. On macOS it is read when needed and kept in memory only. claude.ai does not document this request; if it changes, the bars simply disappear and everything else keeps working.

### Updates

**Settings › Updates › Check for updates** asks GitHub for the latest release. When there is a newer one, **Update to …** downloads the file for your system, refuses it unless its SHA-256 matches the release's `SHA256SUMS.txt`, puts it in place of the running copy (the `.exe` on Windows, `ClaudeSwitcher.app` on macOS) and starts it. The old copy is set aside and deleted the next time the app starts. The app must be in a folder your account can write to; if it is not, download the new version by hand.

### Claude Code with a profile

**… → Open terminal here** opens a terminal in the profile's data folder with `CLAUDE_CONFIG_DIR` set to it, so `claude` uses that account.

### Taking a picture of the window

```sh
ClaudeSwitcher --screenshot window.png
```

Opens the window in the background, draws it, saves a PNG and exits. `DESK_SHOT_OPEN=menu` opens the first profile's menu in the picture, `DESK_SHOT_OPEN=light` previews the light appearance, `DESK_SHOT_OPEN=widget` pictures the usage widget, and `DESK_SHOT_OPEN=updates` shows Settings › Updates with a made-up newer release. Pictures always show made-up usage, never your own.

## 🧩 How it works

Every profile starts Claude Desktop with its own `--user-data-dir`, which Electron uses to keep accounts fully apart. On Windows, the Microsoft Store build is started through its app alias (`claude-desktop.exe`), so the profile keeps its package identity and can be followed, raised and stopped. On macOS the program inside `Claude.app` is started directly for the same reason.

The window follows your system's light or dark setting.

## 🧪 Checks

```sh
cargo test                                              # unit tests
cargo clippy --all-targets -- -D warnings               # lints
cargo test --release real_launch -- --ignored --nocapture   # starts and stops the real Claude Desktop
cargo test real_startup -- --ignored                    # registers and unregisters start-at-login
cargo test real_usage -- --ignored --nocapture          # asks claude.ai for each profile's usage
cargo test real_download -- --ignored --nocapture       # downloads the latest release and checks its checksum
```

CI runs the first two on Windows and macOS for every push; a tag `v*` builds the release files.

## 🔏 Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- **Committers and reviewers:** [João Sousa (@jpcsousa12)](https://github.com/jpcsousa12). Every change that does not come from a committer is reviewed before it is merged.
- **Approvers:** [João Sousa (@jpcsousa12)](https://github.com/jpcsousa12). Every signing request is approved by hand.
- Releases are built by GitHub Actions from the tagged source in this repository (see `.github/workflows/release.yml`); the signing request is submitted from that build and nothing else.

### Privacy policy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. ClaudeSwitcher makes two kinds of connection itself: to claude.ai, every 5 minutes while plan usage is on, to read each profile's usage with that profile's own sign-in; and to GitHub, only when you press *Check for updates* or *Update*, to read the latest release and download it. Nothing about you, your computer or your use of the app is sent anywhere, and the setting can be switched off. It starts Claude Desktop, a separate program by Anthropic that connects to Anthropic's services under [Anthropic's own privacy policy](https://www.anthropic.com/privacy). The only link the app opens on request is its GitHub issues page.

### Uninstalling

Delete the `.exe` (Windows) or drag `ClaudeSwitcher.app` to the Bin (macOS). If "Start with Windows" / "Open at login" was turned on, turn it off first on the Settings page, or remove the `ClaudeSwitcher` value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` / the file `~/Library/LaunchAgents/com.jpcsousa12.claudeswitcher.plist`. On Windows the app also names itself for notifications under `HKCU\Software\Classes\AppUserModelId\jpcsousa12.ClaudeSwitcher`, which can be deleted. Profiles and settings live in the folders listed under *Where things live*; the profiles' Claude data folders are yours to keep or delete.

## 🤝 Contributing

Issues and pull requests are welcome — see the [issues page](https://github.com/jpcsousa12/claudeswitcher/issues). Contributions are accepted under the same licence.

## 👤 Author

**João Sousa**

- GitHub: [@jpcsousa12](https://github.com/jpcsousa12)

## 📝 License

Copyright © 2026 [João Sousa](https://github.com/jpcsousa12).

Licensed under the **[European Union Public Licence v. 1.2](LICENSE)** (EUPL-1.2), an OSI-approved copyleft licence available in all EU languages. In short: you may use, copy, change and share this software, including commercially, as long as changed versions you distribute stay under the EUPL (or one of its compatible licences) and keep the copyright notices.

## 🙏 Credits

Icons by [Phosphor Icons](https://phosphoricons.com) (MIT). See [CREDITS.md](CREDITS.md) for every library used.

---

<sub>ClaudeSwitcher is an independent project. It is not made, approved or sponsored by Anthropic. “Claude” is a trademark of Anthropic, PBC.</sub>
