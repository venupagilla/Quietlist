#[cfg(windows)]
mod imp {
    use windows::core::{w, HSTRING};
    use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD, REG_SZ, REG_VALUE_TYPE,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

    const RUN_SUBKEY: windows::core::PCWSTR =
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    const RUN_VALUE_NAME: windows::core::PCWSTR = w!("DesktopTodoWidget");
    const PERSONALIZE_SUBKEY: windows::core::PCWSTR =
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    const LIGHT_THEME_VALUE: windows::core::PCWSTR = w!("AppsUseLightTheme");

    /// Reads Windows 11 `AppsUseLightTheme` to detect whether the OS uses dark mode.
    pub fn is_system_dark_mode() -> bool {
        unsafe {
            let mut key = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, PERSONALIZE_SUBKEY, 0, KEY_READ, &mut key).is_err()
            {
                return true;
            }
            let mut data: u32 = 0;
            let mut size = std::mem::size_of::<u32>() as u32;
            let mut kind = REG_VALUE_TYPE::default();
            let status = RegQueryValueExW(
                key,
                LIGHT_THEME_VALUE,
                None,
                Some(&mut kind),
                Some((&mut data as *mut u32).cast()),
                Some(&mut size),
            );
            let _ = RegCloseKey(key);
            if status.is_ok() && kind == REG_DWORD {
                data == 0
            } else {
                true
            }
        }
    }

    /// Returns true if the current executable is registered to launch on Windows sign-in.
    pub fn is_autostart_enabled() -> bool {
        unsafe {
            let mut key = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, 0, KEY_READ, &mut key).is_err() {
                return false;
            }
            let mut size: u32 = 0;
            let status = RegQueryValueExW(key, RUN_VALUE_NAME, None, None, None, Some(&mut size));
            let _ = RegCloseKey(key);
            status.is_ok() && size > 0
        }
    }

    /// Adds or removes the app's entry in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
    pub fn set_autostart_enabled(enabled: bool) -> bool {
        unsafe {
            let mut key = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, 0, KEY_WRITE, &mut key).is_err() {
                return false;
            }
            let ok = if enabled {
                if let Ok(exe) = std::env::current_exe() {
                    let quoted = format!("\"{}\"", exe.display());
                    let wide = HSTRING::from(quoted);
                    let slice = wide.as_wide();
                    let mut buf: Vec<u16> = Vec::with_capacity(slice.len() + 1);
                    buf.extend_from_slice(slice);
                    buf.push(0);
                    let bytes = std::slice::from_raw_parts(
                        buf.as_ptr().cast::<u8>(),
                        buf.len() * std::mem::size_of::<u16>(),
                    );
                    RegSetValueExW(key, RUN_VALUE_NAME, 0, REG_SZ, Some(bytes)).is_ok()
                } else {
                    false
                }
            } else {
                RegDeleteValueW(key, RUN_VALUE_NAME).is_ok()
            };
            let _ = RegCloseKey(key);
            ok
        }
    }

    #[derive(Clone, Copy)]
    struct LogicalWorkArea {
        left: f32,
        top: f32,
        right: f32,
        bottom: f32,
    }

    unsafe extern "system" fn collect_work_areas(
        monitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let mut dpi_x: u32 = 96;
            let mut dpi_y: u32 = 96;
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
            let scale = (dpi_x as f32 / 96.0).max(1.0);
            let rc = info.rcWork;
            let areas = &mut *(lparam.0 as *mut Vec<LogicalWorkArea>);
            areas.push(LogicalWorkArea {
                left: rc.left as f32 / scale,
                top: rc.top as f32 / scale,
                right: rc.right as f32 / scale,
                bottom: rc.bottom as f32 / scale,
            });
        }
        BOOL(1)
    }

    /// Returns the centered logical position on the primary monitor's work area.
    pub fn center_screen_position(size: [f32; 2]) -> (f32, f32) {
        let mut areas: Vec<LogicalWorkArea> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(
                HDC::default(),
                None,
                Some(collect_work_areas),
                LPARAM((&mut areas as *mut Vec<LogicalWorkArea>) as isize),
            );
        }
        if let Some(primary) = areas.first() {
            let x = primary.left + ((primary.right - primary.left) - size[0]) * 0.5;
            let y = primary.top + ((primary.bottom - primary.top) - size[1]) * 0.5;
            (x.max(primary.left), y.max(primary.top))
        } else {
            (400.0, 300.0)
        }
    }

    /// Returns the default top-right logical position on the primary monitor with a generous margin.
    pub fn default_top_right_position(size: [f32; 2]) -> (f32, f32) {
        let mut areas: Vec<LogicalWorkArea> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(
                HDC::default(),
                None,
                Some(collect_work_areas),
                LPARAM((&mut areas as *mut Vec<LogicalWorkArea>) as isize),
            );
        }
        let margin = 14.0_f32;
        if let Some(primary) = areas.first() {
            let x = (primary.right - size[0] - margin).max(primary.left + margin);
            let y = primary.top + margin;
            (x, y)
        } else {
            (margin, margin)
        }
    }

    /// Clamps the widget's full logical bounding box `(pos, size)` inside the nearest
    /// active monitor's work area with a clean edge margin so it never overflows off-screen.
    pub fn ensure_on_screen(pos: (f32, f32), size: [f32; 2]) -> (f32, f32) {
        let mut areas: Vec<LogicalWorkArea> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(
                HDC::default(),
                None,
                Some(collect_work_areas),
                LPARAM((&mut areas as *mut Vec<LogicalWorkArea>) as isize),
            );
        }
        if areas.is_empty() {
            return pos;
        }

        let (x, y) = pos;
        let w = size[0];
        let h = size[1];
        let margin = 12.0_f32;

        // Pick the monitor whose center is closest to the widget's center.
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let target = areas
            .iter()
            .copied()
            .min_by(|a, b| {
                let da = ((a.left + a.right) * 0.5 - cx).powi(2)
                    + ((a.top + a.bottom) * 0.5 - cy).powi(2);
                let db = ((b.left + b.right) * 0.5 - cx).powi(2)
                    + ((b.top + b.bottom) * 0.5 - cy).powi(2);
                da.total_cmp(&db)
            })
            .unwrap_or(areas[0]);

        let min_x = target.left + margin;
        let max_x = (target.right - w - margin).max(min_x);
        let min_y = target.top + margin;
        let max_y = (target.bottom - h - margin).max(min_y);

        (x.clamp(min_x, max_x), y.clamp(min_y, max_y))
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn is_system_dark_mode() -> bool {
        true
    }
    pub fn is_autostart_enabled() -> bool {
        false
    }
    pub fn set_autostart_enabled(_enabled: bool) -> bool {
        false
    }
    pub fn center_screen_position(_size: [f32; 2]) -> (f32, f32) {
        (400.0, 300.0)
    }
    pub fn default_top_right_position(_size: [f32; 2]) -> (f32, f32) {
        (14.0, 14.0)
    }
    pub fn ensure_on_screen(pos: (f32, f32), _size: [f32; 2]) -> (f32, f32) {
        pos
    }
}

pub use imp::{
    center_screen_position, default_top_right_position, ensure_on_screen, is_autostart_enabled,
    is_system_dark_mode, set_autostart_enabled,
};
