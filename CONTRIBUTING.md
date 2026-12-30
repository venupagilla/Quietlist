# Contributing to Quietlist

Thanks for checking out Quietlist! Contributions, bug reports, and UI refinements are welcome.

## Development Setup

- Windows 11 (recommended for testing Z-order, tray icon, and DPI clamping).
- Stable Rust toolchain (`rustup update stable`).

```powershell
# Run unit tests
cargo test

# Run release check with warnings enabled
cargo check --release

# Build and launch
cargo run --release
```

## Project Layout

- `src/core/` — Pure domain models, SQLite storage (WAL mode, migrations), time/priority parsing, and unit tests.
- `src/platform/` — Win32 integration (single-instance mutex, `WS_EX_TOOLWINDOW`, `Progman`-relative Z-order, `TaskbarCreated` recovery, `Ctrl+Alt+Space` hotkey, autostart, DPI-aware monitor clamping, system tray).
- `src/ui/` — `eframe` / `egui` presentation layer (dynamic Dark/Light palettes, progress badge ring, single-line task rows, floating quick-add, undo toast).
- `assets/app.ico` + `build.rs` — Embedded multi-size yellow-ring Windows application icon.

## Pull Request Guidelines

1. Keep changes focused and modular — avoid unrelated refactors or extra dependencies unless necessary.
2. Ensure `cargo test` and `cargo build --release` succeed with **zero warnings**.
3. For Windows UI/Z-order changes, test the manual QA checklist in `README.md` (`Win+D`, `explorer.exe` restart, `Ctrl+Alt+Space`, multi-monitor clamping, and **Reset Position**).
