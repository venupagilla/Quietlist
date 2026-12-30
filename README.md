# Quietlist — Windows 11 Desktop To-Do Widget

A lightweight, offline-only Windows 11 desktop to-do widget written in pure Rust (`eframe` / `egui` + `rusqlite` + `tray-icon` + `windows`).

## Design & Features

- **Horizontal frosted-glass pill card**: Rounded corners (`28px`), Windows 11 `DWMWCP_ROUND` + Acrylic backdrop (`DWMSBT_TRANSIENTWINDOW`), matching dark/light backdrop hint (`DWMWA_USE_IMMERSIVE_DARK_MODE`), and `Segoe UI Variable` font loaded from `C:\Windows\Fonts`.
- **Left summary column**: Yellow circular list icon badge, large bold **`completed/total`** counter, **`Today's Tasks`** label, and a subtle hover cue (`· Drag` / `· Locked`).
- **Single unified task pane**:
  - Outlined circular checkboxes (green ring + checkmark when done, strike-through dimmed title).
  - Optional **scheduled time / range** subtitle parsed directly from quick-add (`9:00-9:30`, `2pm-3:30pm`, `@10:15am`) alongside inline priority tags (`!high`, `!med`, `!low`).
  - On-demand quick-add: hover and click **`+`**, press **`N`**, or press **`Ctrl+Alt+Space`** from anywhere (`Enter` / `↵` to add, `Esc` to dismiss).
  - **Drag-to-reorder** incomplete tasks with the subtle hover grip handle.
  - **Right-click row menu**: *Edit*, *Cycle Priority*, *Move to Top*, *Delete*.
  - Double-click any title for **inline editing** (`Enter` to save, `Esc` to cancel).
  - **4-second Undo delete toast** restoring the full row if deleted by mistake.
  - **Vertical pagination dots** (`● ○`) on the right edge (clickable or via mouse scroll wheel).
- **System tray menu**:
  - **Show / Hide**, **New Task (`Ctrl+Alt+Space`)**, **Clear Completed (Archive)**, **Export Tasks (Markdown)** (writes `Desktop/Quietlist-Tasks-YYYY-MM-DD.md`).
  - **Lock Position**, **Rollover Unfinished Tasks**, **Start with Windows** (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).
  - **Theme** (`Auto (System)` / `Dark` / `Light`), **Opacity** (`Subtle` / `Frosted` / `Solid`), **Size** (`Compact` / `Regular` / `Tall`).
- **Offline SQLite storage**: `%APPDATA%/DesktopTodoWidget/tasks.db` (WAL mode) with automatic migrations for `sort_order`, `scheduled_time`, and `archived`.
- **Event-driven rendering**: Repaints only on input, animations, tray/hotkey events, toast timeouts, or midnight refresh — near-zero idle CPU.

## Build & Run

```powershell
# Run unit tests (CRUD, time parsing, archive, reorder, export, rollover, settings)
cargo test

# Build and launch the release binary
cargo run --release
```

## Windows 11 Z-Order Strategy

Instead of `HWND_BOTTOM` (which disappears under `Progman` when pressing **`Win+D`**) or parenting behind `SHELLDLL_DefView` (which blocks mouse clicks), Quietlist uses a borderless `WS_EX_TOOLWINDOW` and keeps itself **strictly above the active desktop host (`Progman` / `SHELLDLL_DefView`) and below normal application windows**:

- Re-evaluates Z-order on foreground/minimize WinEvents and mouse activation.
- Listens for `TaskbarCreated` to re-apply DWM styling and Z-order after `explorer.exe` restarts.
- Clamps the full widget bounds inside the nearest monitor's logical work area (`GetDpiForMonitor`) on startup and size changes.

## Manual QA Checklist

- [ ] Press **`Win+D`** twice: widget stays visible on the empty desktop and drops behind normal windows when an app is restored.
- [ ] Restart `explorer.exe` from Task Manager: widget recovers rounded corners, Acrylic backdrop, and Z-order cleanly.
- [ ] Press **`Ctrl+Alt+Space`** while another app is focused: widget summons and focuses the inline quick-add input.
- [ ] Add `Standup 9:00-9:30 !high` and verify the subtitle displays `9:00 AM - 9:30 AM  •  High`.
- [ ] Right-click a task row to test *Edit*, *Cycle Priority*, *Move to Top*, and *Delete* → *Undo*.
- [ ] Switch **Compact / Regular / Tall** near a screen edge and confirm it never overflows off-screen.
- [ ] Test **Clear Completed (Archive)** and **Export Tasks (Markdown)** from the tray menu.
