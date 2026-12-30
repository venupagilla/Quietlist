pub mod instance;
pub mod system;
pub mod tray;
pub mod window;
pub mod zorder;

pub use instance::SingleInstance;
pub use system::{
    center_screen_position, default_top_right_position, ensure_on_screen, is_autostart_enabled,
    is_system_dark_mode, set_autostart_enabled,
};
pub use tray::{TrayAction, TrayController, TrayInitialState};
pub use window::{
    apply_dwm_appearance, apply_widget_window_style, set_window_visible_and_focus,
    style_popup_window_by_title,
};
pub use zorder::{set_dwm_dark_flag, take_hotkey_pressed, ZOrderManager};
