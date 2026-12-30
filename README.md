# Quietlist

[![CI](https://github.com/venupagilla/Quietlist/actions/workflows/ci.yml/badge.svg)](https://github.com/venupagilla/Quietlist/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

A lightweight, offline-only **Windows 11 desktop to-do widget** written in pure Rust (`eframe` / `egui` + `rusqlite` + `tray-icon` + `windows`) with a macOS Sonoma/Sequoia frosted-glass card aesthetic.

![Quietlist desktop widget preview](assets/preview.jpg)

## Features

- **Frosted-glass horizontal pill card**: Smooth vertical gradient surface, `24px` anti-aliased rounded corners, crisp `1px` inner hairline border, `Segoe UI Variable` typography, and dynamic **Auto (System) / Dark / Light** themes.
- **Interactive progress ring badge**: Clicking the yellow circular list badge cycles the view between **`Today's Tasks`** → **`Pending Tasks`** → **`Completed Tasks`**, while the thin circular progress ring and split **`completed/total`** counter always reflect overall progress.
- **Compact task rows**:
  - `17px` circular checkboxes (`1.5px` stroke) with green checkmarks and dimmed strike-through when completed.
  - Right-aligned timestamps (and subtle priority dots) on the same row, faint `1px` dividers starting after the checkbox, and up to **2-line wrapping** with ellipsis for long titles.
  - **Quick-add**: Click the faint **`+ Add task`** row, hover and click the top-right **`+`** button, press **`N`**, or press **`Ctrl+Alt+Space`** from anywhere. Supports inline time and priority tokens (e.g. `Standup 9:00-9:30 !high`, `Call 2pm-3:30pm !med`, `Dentist @10:15am`).
  - **Edit, reorder & organize**: Double-click any title for inline editing, drag the floating hover grip to reorder incomplete tasks, or right-click a row for **Edit / Cycle Priority / Move to Top / Delete**.
  - **4-second Undo toast** after deleting a task.
  - **Auto-hiding pagination dots**: Hidden when there is only 1 page; compact `5px` dots tucked on the right edge when paging (clickable or via mouse scroll wheel).
- **System tray menu**:
  - **Show / Hide** (or left-click the tray icon) — toggles directly on the Win32 `HWND` so it wakes instantly even while hidden.
  - **New Task (`Ctrl+Alt+Space`)**, **Reset Position** (snaps back to top-right with a `14px` margin), **Clear Completed (Archive)**, **Export Tasks (Markdown)** (`Desktop\Quietlist-Tasks-YYYY-MM-DD.md`).
  - **Lock Position**, **Rollover Unfinished Tasks**, **Start with Windows** (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).
  - **Theme** (`Auto` / `Dark` / `Light`), **Opacity** (`Subtle` / `Frosted` / `Solid`), **Size** (`Compact` / `Regular` / `Tall`).
- **Offline SQLite storage**: `%APPDATA%/DesktopTodoWidget/tasks.db` (bundled SQLite, WAL mode) with automatic migrations for `sort_order`, `scheduled_time`, and `archived`.
- **Event-driven rendering**: Repaints only on input, ring/checkbox/page animations, tray/hotkey events, toast timeouts, or midnight rollover — near-zero idle CPU.
- **Native Windows polish**: Single-instance mutex, DPI-aware monitor clamping, embedded multi-size `.ico` (`assets/app.ico` + `build.rs`), and custom `Progman`-relative Z-order.

## Build & Run

Requires the stable Rust toolchain on Windows 11.

```powershell
git clone https://github.com/venupagilla/Quietlist.git
cd Quietlist

# Run unit tests
cargo test

# Build and launch the release binary
cargo run --release
```

The release profile optimizes for binary size (`opt-level = "s"`, `lto = true`, `codegen-units = 1`, `strip = true`) and hides the console window (`windows_subsystem = "windows"`).

## Windows 11 Z-Order Strategy

Instead of `HWND_BOTTOM` (which disappears beneath `Progman` when pressing **`Win+D`**) or parenting behind `SHELLDLL_DefView` (which blocks mouse clicks), Quietlist uses a borderless `WS_EX_TOOLWINDOW` and keeps itself **strictly above the active desktop host (`Progman` / `SHELLDLL_DefView`) and below normal application windows**:

1. Discovers the active desktop host window containing `SHELLDLL_DefView`.
2. Walks upward (`GW_HWNDPREV`) to find the lowest visible, non-minimized, non-tool application window.
3. Places the widget immediately below that window with `SWP_NOACTIVATE` — or at `HWND_TOP` when the desktop is empty (e.g. after `Win+D`).
4. Re-evaluates Z-order on foreground/minimize WinEvents and recovers cleanly from `explorer.exe` restarts via `TaskbarCreated`.

## Project Structure

```text
├── .github/workflows/ci.yml   # Windows CI (cargo test + release build)
├── assets/app.ico             # Embedded multi-size Windows icon
├── build.rs                   # Embeds icon & version metadata via winresource
├── src/
│   ├── main.rs                # Single-instance lock, SQLite open, top-right default
│   ├── core/                  # Models, time/priority parser, SQLite store, unit tests
│   ├── platform/              # Win32 Z-order, window styling, hotkey, autostart, tray
│   └── ui/                    # Dynamic themes, progress badge, single-line rows, floating quick-add
├── CONTRIBUTING.md
└── LICENSE                    # MIT
```

## Contributing

Contributions are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines.

### Manual Windows 11 QA Checklist

- [ ] Press **`Win+D`** twice: widget stays visible on the desktop and drops behind normal apps when restored.
- [ ] Restart `explorer.exe`: widget recovers cleanly via `TaskbarCreated`.
- [ ] Press **`Ctrl+Alt+Space`** while another app is focused: widget summons and focuses quick-add.
- [ ] Click the yellow badge to cycle **`Today's Tasks` → `Pending Tasks` → `Completed Tasks`**.
- [ ] Test **Show / Hide**, **Reset Position**, **Clear Completed (Archive)**, and **Export Tasks (Markdown)** from the tray menu.
