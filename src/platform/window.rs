use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Extracts a raw Win32 HWND value (`isize`) from a window handle provider.
pub fn extract_hwnd(provider: &impl HasWindowHandle) -> Option<isize> {
    let handle = provider.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
        _ => None,
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;

    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWINDOWATTRIBUTE, DWMWA_SYSTEMBACKDROP_TYPE,
        DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMSBT_NONE,
        DWMWCP_DONOTROUND,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, IsWindowVisible, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
        ShowWindow, GWL_EXSTYLE, GWL_STYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOW, WS_CAPTION, WS_EX_APPWINDOW,
        WS_EX_TOOLWINDOW, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_THICKFRAME,
    };

    #[inline]
    pub fn to_hwnd(raw: isize) -> HWND {
        HWND(raw as *mut c_void)
    }

    /// Configures the widget window as a borderless `WS_EX_TOOLWINDOW` hidden from the
    /// taskbar and Alt-Tab, with Windows 11 rounded corners and Acrylic backdrop.
    pub fn apply_widget_window_style(raw_hwnd: isize, is_dark: bool) {
        let hwnd = to_hwnd(raw_hwnd);
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let new_style = (style
                & !(WS_CAPTION.0 | WS_THICKFRAME.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0) as isize)
                | WS_POPUP.0 as isize;
            SetWindowLongPtrW(hwnd, GWL_STYLE, new_style);

            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let new_ex_style =
                (ex_style & !(WS_EX_APPWINDOW.0 as isize)) | (WS_EX_TOOLWINDOW.0 as isize);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex_style);

            let _ = SetWindowPos(
                hwnd,
                HWND::default(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );

            apply_dwm_appearance(raw_hwnd, is_dark);
        }
    }

    /// Disables DWM border, rounding, and backdrop fill so `winit`/`eframe`'s native
    /// per-pixel alpha transparency renders a clean rounded pill directly over the wallpaper.
    pub fn apply_dwm_appearance(raw_hwnd: isize, is_dark: bool) {
        let hwnd = to_hwnd(raw_hwnd);
        unsafe {
            const DWMWA_BORDER_COLOR_ATTR: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(34);
            const DWMWA_COLOR_NONE: u32 = 0xFFFFFFFE;
            let border_color = DWMWA_COLOR_NONE;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR_ATTR,
                (&border_color as *const _) as *const c_void,
                std::mem::size_of_val(&border_color) as u32,
            );

            let corner_pref = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&corner_pref as *const _) as *const c_void,
                std::mem::size_of_val(&corner_pref) as u32,
            );

            let backdrop = DWMSBT_NONE;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                (&backdrop as *const _) as *const c_void,
                std::mem::size_of_val(&backdrop) as u32,
            );

            let dark_val: i32 = if is_dark { 1 } else { 0 };
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&dark_val as *const _) as *const c_void,
                std::mem::size_of_val(&dark_val) as u32,
            );
        }
    }

    /// Shows or hides the widget window. When `focus` is true, also activates it for typing.
    pub fn set_window_visible_and_focus(raw_hwnd: isize, visible: bool, focus: bool) {
        let hwnd = to_hwnd(raw_hwnd);
        unsafe {
            let _ = ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
            if visible && focus {
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }

    /// Toggles visibility directly on the Win32 `HWND` and returns the new visible state.
    pub fn toggle_window_visible(raw_hwnd: isize) -> bool {
        let hwnd = to_hwnd(raw_hwnd);
        unsafe {
            let currently_visible = IsWindowVisible(hwnd).as_bool();
            let next = !currently_visible;
            let _ = ShowWindow(hwnd, if next { SW_SHOW } else { SW_HIDE });
            next
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn apply_widget_window_style(_raw_hwnd: isize, _is_dark: bool) {}
    pub fn apply_dwm_appearance(_raw_hwnd: isize, _is_dark: bool) {}
    pub fn set_window_visible_and_focus(_raw_hwnd: isize, _visible: bool, _focus: bool) {}
    pub fn toggle_window_visible(_raw_hwnd: isize) -> bool {
        true
    }
}

pub use imp::{
    apply_dwm_appearance, apply_widget_window_style, set_window_visible_and_focus,
    toggle_window_visible,
};
