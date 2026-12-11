# Credits

## Logo

`assets/logo.svg` — supplied by the person this app was built for, as the logo
of ClaudeSwitcher. Used in the title bar, as the window and taskbar icon, and
rendered into `assets/icon.ico` (Windows) and `assets/icon-1024.png` (macOS
bundle icon).

## Icons

Phosphor Icons — https://phosphoricons.com — by Helena Zhang and Tobias Fried,
released under the MIT licence. Packaged for egui by the `egui-phosphor` crate
(MIT OR Apache-2.0). Used for every icon in the interface and for the eight
profile marks (briefcase, house, person, star, globe, smiley, lock, floppy disk).

## Libraries

* eframe / egui — MIT OR Apache-2.0
* resvg — MIT OR Apache-2.0 (draws the logo)
* image — MIT OR Apache-2.0
* serde, serde_json — MIT OR Apache-2.0
* global-hotkey (Tauri) — MIT OR Apache-2.0 (system-wide hotkeys)
* windows-sys — MIT OR Apache-2.0 (Windows only)
* winresource — MIT (Windows only, at build time: embeds the icon)
* rusqlite — MIT, with SQLite (public domain) built in on Windows (reads each profile's cookie store)
* ureq — MIT OR Apache-2.0 (asks claude.ai for plan usage)
* chrono — MIT OR Apache-2.0 (reset times in local time)
* RustCrypto aes-gcm, aes, cbc, pbkdf2, sha1, sha2 — MIT OR Apache-2.0 (Chromium cookie decryption, update checksums)
* base64 — MIT OR Apache-2.0 (Windows only)
* notify-rust — MIT OR Apache-2.0 (Windows only: limit notifications)

## Not affiliated

ClaudeSwitcher is an independent tool. It is not made, approved or sponsored by
Anthropic; "Claude" names the program it starts.
