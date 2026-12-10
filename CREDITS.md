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
profile marks (briefcase, house, person, star, globe, smiley, lock, floppy disk),
in place of the original's Segoe Fluent glyphs, which may not be redistributed.

## Libraries

* eframe / egui — MIT OR Apache-2.0
* resvg — MIT OR Apache-2.0 (draws the logo)
* image — MIT OR Apache-2.0
* serde, serde_json — MIT OR Apache-2.0
* global-hotkey (Tauri) — MIT OR Apache-2.0 (system-wide hotkeys)
* windows-sys — MIT OR Apache-2.0 (Windows only)
* winresource — MIT (Windows only, at build time: embeds the icon)

## Not affiliated

ClaudeSwitcher is an independent tool. It is not made, approved or sponsored by
Anthropic; "Claude" names the program it starts.
