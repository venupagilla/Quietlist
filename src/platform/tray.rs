use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use eframe::egui;
use tray_icon::menu::{
    CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::core::{OpacityPreset, ThemeMode, WidgetSize};
use super::window::{set_window_visible_and_focus, toggle_window_visible};

/// Actions triggered from the system tray icon or context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ToggleVisible,
    NewTask,
    ResetPosition,
    ArchiveCompleted,
    ExportMarkdown,
    ToggleLock,
    ToggleRollover,
    ToggleAutostart,
    SetTheme(ThemeMode),
    SetOpacity(OpacityPreset),
    SetSize(WidgetSize),
    Quit,
}

pub struct TrayInitialState {
    pub hwnd: Option<isize>,
    pub locked: bool,
    pub rollover: bool,
    pub autostart: bool,
    pub theme: ThemeMode,
    pub opacity: OpacityPreset,
    pub size: WidgetSize,
}

/// Manages the Windows system tray icon and menu with event-driven UI wakeups.
pub struct TrayController {
    _tray: TrayIcon,
    lock_item: CheckMenuItem,
    rollover_item: CheckMenuItem,
    autostart_item: CheckMenuItem,
    theme_items: [(ThemeMode, CheckMenuItem); 3],
    opacity_items: [(OpacityPreset, CheckMenuItem); 3],
    size_items: [(WidgetSize, CheckMenuItem); 3],
    queue: Arc<Mutex<VecDeque<TrayAction>>>,
}

impl TrayController {
    pub fn new(initial: TrayInitialState, ctx: egui::Context) -> Result<Self, String> {
        let menu = Menu::new();

        let show_hide_item = MenuItem::new("Show / Hide", true, None);
        let new_task_item = MenuItem::new("New Task  (Ctrl+Alt+Space)", true, None);
        let reset_pos_item = MenuItem::new("Reset Position", true, None);
        let archive_item = MenuItem::new("Clear Completed (Archive)", true, None);
        let export_item = MenuItem::new("Export Tasks (Markdown)", true, None);

        let lock_item = CheckMenuItem::new("Lock Position", true, initial.locked, None);
        let rollover_item =
            CheckMenuItem::new("Rollover Unfinished Tasks", true, initial.rollover, None);
        let autostart_item =
            CheckMenuItem::new("Start with Windows", true, initial.autostart, None);

        // Theme submenu
        let theme_menu = Submenu::new("Theme", true);
        let theme_auto = CheckMenuItem::new(
            "Auto (System)",
            true,
            initial.theme == ThemeMode::Auto,
            None,
        );
        let theme_dark = CheckMenuItem::new("Dark", true, initial.theme == ThemeMode::Dark, None);
        let theme_light =
            CheckMenuItem::new("Light", true, initial.theme == ThemeMode::Light, None);
        theme_menu.append(&theme_auto).map_err(|e| e.to_string())?;
        theme_menu.append(&theme_dark).map_err(|e| e.to_string())?;
        theme_menu.append(&theme_light).map_err(|e| e.to_string())?;

        // Opacity submenu
        let opacity_menu = Submenu::new("Opacity", true);
        let op_subtle = CheckMenuItem::new(
            "Subtle",
            true,
            initial.opacity == OpacityPreset::Subtle,
            None,
        );
        let op_frosted = CheckMenuItem::new(
            "Frosted",
            true,
            initial.opacity == OpacityPreset::Frosted,
            None,
        );
        let op_solid = CheckMenuItem::new(
            "Solid",
            true,
            initial.opacity == OpacityPreset::Solid,
            None,
        );
        opacity_menu.append(&op_subtle).map_err(|e| e.to_string())?;
        opacity_menu.append(&op_frosted).map_err(|e| e.to_string())?;
        opacity_menu.append(&op_solid).map_err(|e| e.to_string())?;

        // Size submenu
        let size_menu = Submenu::new("Size", true);
        let sz_compact = CheckMenuItem::new(
            "Compact",
            true,
            initial.size == WidgetSize::Compact,
            None,
        );
        let sz_regular = CheckMenuItem::new(
            "Regular",
            true,
            initial.size == WidgetSize::Regular,
            None,
        );
        let sz_tall = CheckMenuItem::new("Tall", true, initial.size == WidgetSize::Tall, None);
        size_menu.append(&sz_compact).map_err(|e| e.to_string())?;
        size_menu.append(&sz_regular).map_err(|e| e.to_string())?;
        size_menu.append(&sz_tall).map_err(|e| e.to_string())?;

        let quit_item = MenuItem::new("Quit", true, None);

        // Capture MenuIds for event handler.
        let show_hide_id: MenuId = show_hide_item.id().clone();
        let new_task_id: MenuId = new_task_item.id().clone();
        let reset_pos_id: MenuId = reset_pos_item.id().clone();
        let archive_id: MenuId = archive_item.id().clone();
        let export_id: MenuId = export_item.id().clone();
        let lock_id: MenuId = lock_item.id().clone();
        let rollover_id: MenuId = rollover_item.id().clone();
        let autostart_id: MenuId = autostart_item.id().clone();
        let theme_auto_id: MenuId = theme_auto.id().clone();
        let theme_dark_id: MenuId = theme_dark.id().clone();
        let theme_light_id: MenuId = theme_light.id().clone();
        let op_subtle_id: MenuId = op_subtle.id().clone();
        let op_frosted_id: MenuId = op_frosted.id().clone();
        let op_solid_id: MenuId = op_solid.id().clone();
        let sz_compact_id: MenuId = sz_compact.id().clone();
        let sz_regular_id: MenuId = sz_regular.id().clone();
        let sz_tall_id: MenuId = sz_tall.id().clone();
        let quit_id: MenuId = quit_item.id().clone();

        menu.append(&show_hide_item).map_err(|e| e.to_string())?;
        menu.append(&new_task_item).map_err(|e| e.to_string())?;
        menu.append(&reset_pos_item).map_err(|e| e.to_string())?;
        menu.append(&archive_item).map_err(|e| e.to_string())?;
        menu.append(&export_item).map_err(|e| e.to_string())?;
        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| e.to_string())?;
        menu.append(&lock_item).map_err(|e| e.to_string())?;
        menu.append(&rollover_item).map_err(|e| e.to_string())?;
        menu.append(&autostart_item).map_err(|e| e.to_string())?;
        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| e.to_string())?;
        menu.append(&theme_menu).map_err(|e| e.to_string())?;
        menu.append(&opacity_menu).map_err(|e| e.to_string())?;
        menu.append(&size_menu).map_err(|e| e.to_string())?;
        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| e.to_string())?;
        menu.append(&quit_item).map_err(|e| e.to_string())?;

        let icon = generate_tray_icon().map_err(|e| e.to_string())?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Desktop To-Do Widget")
            .with_icon(icon)
            .with_menu_on_left_click(false)
            .build()
            .map_err(|e| e.to_string())?;

        let queue = Arc::new(Mutex::new(VecDeque::new()));
        let hwnd_raw = initial.hwnd;

        let menu_queue = Arc::clone(&queue);
        let menu_ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            let action = if event.id == show_hide_id {
                if let Some(raw) = hwnd_raw {
                    toggle_window_visible(raw);
                }
                Some(TrayAction::ToggleVisible)
            } else if event.id == new_task_id {
                if let Some(raw) = hwnd_raw {
                    set_window_visible_and_focus(raw, true, true);
                }
                Some(TrayAction::NewTask)
            } else if event.id == reset_pos_id {
                Some(TrayAction::ResetPosition)
            } else if event.id == archive_id {
                Some(TrayAction::ArchiveCompleted)
            } else if event.id == export_id {
                Some(TrayAction::ExportMarkdown)
            } else if event.id == lock_id {
                Some(TrayAction::ToggleLock)
            } else if event.id == rollover_id {
                Some(TrayAction::ToggleRollover)
            } else if event.id == autostart_id {
                Some(TrayAction::ToggleAutostart)
            } else if event.id == theme_auto_id {
                Some(TrayAction::SetTheme(ThemeMode::Auto))
            } else if event.id == theme_dark_id {
                Some(TrayAction::SetTheme(ThemeMode::Dark))
            } else if event.id == theme_light_id {
                Some(TrayAction::SetTheme(ThemeMode::Light))
            } else if event.id == op_subtle_id {
                Some(TrayAction::SetOpacity(OpacityPreset::Subtle))
            } else if event.id == op_frosted_id {
                Some(TrayAction::SetOpacity(OpacityPreset::Frosted))
            } else if event.id == op_solid_id {
                Some(TrayAction::SetOpacity(OpacityPreset::Solid))
            } else if event.id == sz_compact_id {
                Some(TrayAction::SetSize(WidgetSize::Compact))
            } else if event.id == sz_regular_id {
                Some(TrayAction::SetSize(WidgetSize::Regular))
            } else if event.id == sz_tall_id {
                Some(TrayAction::SetSize(WidgetSize::Tall))
            } else if event.id == quit_id {
                Some(TrayAction::Quit)
            } else {
                None
            };
            if let Some(action) = action {
                if let Ok(mut q) = menu_queue.lock() {
                    q.push_back(action);
                }
                menu_ctx.request_repaint();
            }
        }));

        let icon_queue = Arc::clone(&queue);
        let icon_ctx = ctx;
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                if let Ok(mut q) = icon_queue.lock() {
                    if let Some(raw) = hwnd_raw {
                        toggle_window_visible(raw);
                    }
                    q.push_back(TrayAction::ToggleVisible);
                }
                icon_ctx.request_repaint();
            }
        }));

        Ok(Self {
            _tray: tray,
            lock_item,
            rollover_item,
            autostart_item,
            theme_items: [
                (ThemeMode::Auto, theme_auto),
                (ThemeMode::Dark, theme_dark),
                (ThemeMode::Light, theme_light),
            ],
            opacity_items: [
                (OpacityPreset::Subtle, op_subtle),
                (OpacityPreset::Frosted, op_frosted),
                (OpacityPreset::Solid, op_solid),
            ],
            size_items: [
                (WidgetSize::Compact, sz_compact),
                (WidgetSize::Regular, sz_regular),
                (WidgetSize::Tall, sz_tall),
            ],
            queue,
        })
    }

    pub fn pop_action(&self) -> Option<TrayAction> {
        self.queue.lock().ok()?.pop_front()
    }

    pub fn set_locked(&self, locked: bool) {
        self.lock_item.set_checked(locked);
    }

    pub fn set_rollover(&self, rollover: bool) {
        self.rollover_item.set_checked(rollover);
    }

    pub fn set_autostart(&self, autostart: bool) {
        self.autostart_item.set_checked(autostart);
    }

    pub fn set_theme(&self, theme: ThemeMode) {
        for (mode, item) in &self.theme_items {
            item.set_checked(*mode == theme);
        }
    }

    pub fn set_opacity(&self, opacity: OpacityPreset) {
        for (preset, item) in &self.opacity_items {
            item.set_checked(*preset == opacity);
        }
    }

    pub fn set_size(&self, size: WidgetSize) {
        for (sz, item) in &self.size_items {
            item.set_checked(*sz == size);
        }
    }
}

fn generate_tray_icon() -> Result<Icon, tray_icon::BadIcon> {
    const SIZE: u32 = 32;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
    let center = (SIZE as f32 - 1.0) / 2.0;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = ((y * SIZE + x) * 4) as usize;

            let (mut r, mut g, mut b, mut a) = (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);

            // Dark charcoal backing disc matching the embedded .ico and widget badge.
            if dist <= 15.0 {
                let edge = (15.0 - dist).clamp(0.0, 1.0);
                r = 34.0;
                g = 34.0;
                b = 38.0;
                a = 240.0 * edge;
            }

            // Outer yellow progress ring.
            let ring_dist = (dist - 13.0).abs();
            if ring_dist <= 1.6 {
                let ra = (1.6 - ring_dist).clamp(0.0, 1.0);
                r = r * (1.0 - ra) + 250.0 * ra;
                g = g * (1.0 - ra) + 232.0 * ra;
                b = b * (1.0 - ra) + 0.0 * ra;
                a = a.max(255.0 * ra);
            }

            // Inner yellow list disc.
            if dist <= 10.6 {
                let da = (10.6 - dist).clamp(0.0, 1.0);
                r = r * (1.0 - da) + 250.0 * da;
                g = g * (1.0 - da) + 232.0 * da;
                b = b * (1.0 - da) + 0.0 * da;
                a = a.max(255.0 * da);

                // Three dark bulleted list bars.
                for fy in [-3.4_f32, 0.0, 3.4] {
                    let ly = center + fy;
                    let dot_x = center - 4.3;
                    if ((x as f32 - dot_x).powi(2) + (y as f32 - ly).powi(2)).sqrt() <= 1.15 {
                        r = 28.0;
                        g = 28.0;
                        b = 30.0;
                    } else if (x as f32) >= center - 2.0
                        && (x as f32) <= center + 4.7
                        && (y as f32 - ly).abs() <= 0.95
                    {
                        r = 28.0;
                        g = 28.0;
                        b = 30.0;
                    }
                }
            }

            rgba[idx] = r.round().clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = g.round().clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = b.round().clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = a.round().clamp(0.0, 255.0) as u8;
        }
    }

    Icon::from_rgba(rgba, SIZE, SIZE)
}
