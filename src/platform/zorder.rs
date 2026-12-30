#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
    use std::sync::Mutex;

    use eframe::egui;
    use windows::core::w;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VK_SPACE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, EnumWindows, FindWindowExW, FindWindowW, GetWindow, GetWindowLongPtrW,
        GetWindowRect, IsIconic, IsWindow, IsWindowVisible, KillTimer, PostMessageW,
        RegisterWindowMessageW, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
        EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART,
        GWLP_HWNDPARENT, GWLP_WNDPROC, GWL_EXSTYLE, GW_HWNDPREV, HWND_TOP, SC_MINIMIZE,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SW_SHOWNOACTIVATE,
        WINEVENT_OUTOFCONTEXT, WM_APP, WM_HOTKEY, WM_MOUSEACTIVATE, WM_SYSCOMMAND, WM_TIMER,
        WNDPROC, WS_EX_TOOLWINDOW,
    };

    use super::super::window::{apply_dwm_appearance, set_window_visible_and_focus};

    const WM_REASSERT_ZORDER: u32 = WM_APP + 0x42;
    const HOTKEY_SUMMON_ID: i32 = 0x5154;
    const TIMER_REASSERT_ID: usize = 0x5155;

    static WIDGET_HWND: AtomicIsize = AtomicIsize::new(0);
    static ORIG_WNDPROC: AtomicIsize = AtomicIsize::new(0);
    static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);
    static REENTRANT_GUARD: AtomicBool = AtomicBool::new(false);
    static HOTKEY_TRIGGERED: AtomicBool = AtomicBool::new(false);
    static IS_DARK_MODE: AtomicBool = AtomicBool::new(true);
    static EGUI_CTX: Mutex<Option<egui::Context>> = Mutex::new(None);

    #[inline]
    fn to_hwnd(raw: isize) -> HWND {
        HWND(raw as *mut c_void)
    }

    pub fn set_dwm_dark_flag(is_dark: bool) {
        IS_DARK_MODE.store(is_dark, Ordering::Relaxed);
    }

    /// Consumes a pending global hotkey press (`Ctrl+Alt+Space`).
    pub fn take_hotkey_pressed() -> bool {
        HOTKEY_TRIGGERED.swap(false, Ordering::SeqCst)
    }

    /// Finds the active top-level desktop window that hosts `SHELLDLL_DefView`.
    pub fn find_desktop_host() -> Option<HWND> {
        unsafe {
            if let Ok(progman) = FindWindowW(w!("Progman"), None) {
                if !progman.0.is_null() {
                    if let Ok(def_view) =
                        FindWindowExW(progman, HWND::default(), w!("SHELLDLL_DefView"), None)
                    {
                        if !def_view.0.is_null() {
                            return Some(progman);
                        }
                    }
                }
            }

            let mut found = HWND::default();
            let _ = EnumWindows(
                Some(enum_find_defview_parent),
                LPARAM(&mut found as *mut HWND as isize),
            );
            if !found.0.is_null() {
                return Some(found);
            }

            if let Ok(progman) = FindWindowW(w!("Progman"), None) {
                if !progman.0.is_null() {
                    return Some(progman);
                }
            }
            None
        }
    }

    unsafe extern "system" fn enum_find_defview_parent(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if let Ok(def_view) = FindWindowExW(hwnd, HWND::default(), w!("SHELLDLL_DefView"), None) {
            if !def_view.0.is_null() {
                let out = lparam.0 as *mut HWND;
                *out = hwnd;
                return BOOL(0);
            }
        }
        BOOL(1)
    }

    unsafe fn is_normal_app_window(hwnd: HWND) -> bool {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return false;
        }
        // Skip DWM-cloaked background/UWP windows so they never bury the widget.
        let mut cloaked: u32 = 0;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast::<c_void>(),
            std::mem::size_of::<u32>() as u32,
        );
        if cloaked != 0 {
            return false;
        }
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
            return false;
        }
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return false;
        }
        (rect.right - rect.left) > 40 && (rect.bottom - rect.top) > 40
    }

    /// Assigns the desktop host (`Progman` / `SHELLDLL_DefView` owner) as the *owner* window
    /// (NOT `SetParent`). On Windows 11 this keeps the widget 100% clickable and typeable
    /// while preventing `Win+D` from minimizing or hiding it.
    unsafe fn attach_desktop_owner(widget: HWND) {
        if let Some(desktop) = find_desktop_host() {
            let current_owner = GetWindowLongPtrW(widget, GWLP_HWNDPARENT);
            let target_owner = desktop.0 as isize;
            if current_owner != target_owner {
                SetWindowLongPtrW(widget, GWLP_HWNDPARENT, target_owner);
            }
        }
    }

    /// Places the widget strictly above the active desktop host (`Progman` / `SHELLDLL_DefView`)
    /// and below normal application windows. Survives `Win+D` on Windows 11.
    pub fn enforce_z_order(raw_widget_hwnd: isize) {
        if raw_widget_hwnd == 0 {
            return;
        }
        if REENTRANT_GUARD
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }

        let widget = to_hwnd(raw_widget_hwnd);
        unsafe {
            if IsWindow(widget).as_bool() {
                // If Win+D minimized the widget directly, restore it without stealing focus.
                if IsIconic(widget).as_bool() {
                    let _ = ShowWindow(widget, SW_SHOWNOACTIVATE);
                }

                if IsWindowVisible(widget).as_bool() {
                    let desktop_host = find_desktop_host();
                    let mut insert_after = HWND_TOP;

                    if let Some(desktop) = desktop_host {
                        let mut cursor = GetWindow(desktop, GW_HWNDPREV).ok();
                        let mut steps = 0;
                        while let Some(candidate) = cursor {
                            steps += 1;
                            if steps > 256 {
                                break;
                            }
                            if candidate != widget
                                && candidate != desktop
                                && is_normal_app_window(candidate)
                            {
                                insert_after = candidate;
                                break;
                            }
                            cursor = GetWindow(candidate, GW_HWNDPREV).ok();
                        }
                    }

                    let _ = SetWindowPos(
                        widget,
                        insert_after,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                    );
                }
            }
        }

        REENTRANT_GUARD.store(false, Ordering::SeqCst);
    }

    unsafe extern "system" fn win_event_callback(
        _hook: HWINEVENTHOOK,
        _event: u32,
        _hwnd: HWND,
        _id_object: i32,
        _id_child: i32,
        _thread: u32,
        _time: u32,
    ) {
        let raw = WIDGET_HWND.load(Ordering::Relaxed);
        if raw != 0 {
            let _ = PostMessageW(to_hwnd(raw), WM_REASSERT_ZORDER, WPARAM(0), LPARAM(0));
        }
    }

    unsafe extern "system" fn widget_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let taskbar_msg = TASKBAR_CREATED_MSG.load(Ordering::Relaxed);
        if taskbar_msg != 0 && msg == taskbar_msg {
            let raw = hwnd.0 as isize;
            attach_desktop_owner(hwnd);
            apply_dwm_appearance(raw, IS_DARK_MODE.load(Ordering::Relaxed));
            enforce_z_order(raw);
        } else if msg == WM_SYSCOMMAND && (wparam.0 & 0xFFF0) == SC_MINIMIZE as usize {
            // Prevent Win+D / Show Desktop from minimizing the desktop widget.
            return LRESULT(0);
        } else if msg == WM_REASSERT_ZORDER {
            enforce_z_order(hwnd.0 as isize);
            // Re-assert once more after 120ms so Win+D's desktop-raise animation can't bury us.
            SetTimer(hwnd, TIMER_REASSERT_ID, 120, None);
            return LRESULT(0);
        } else if msg == WM_TIMER && wparam.0 == TIMER_REASSERT_ID {
            let _ = KillTimer(hwnd, TIMER_REASSERT_ID);
            enforce_z_order(hwnd.0 as isize);
            return LRESULT(0);
        } else if msg == WM_HOTKEY && wparam.0 as i32 == HOTKEY_SUMMON_ID {
            let raw = hwnd.0 as isize;
            set_window_visible_and_focus(raw, true, true);
            enforce_z_order(raw);
            HOTKEY_TRIGGERED.store(true, Ordering::SeqCst);
            if let Ok(guard) = EGUI_CTX.lock() {
                if let Some(ctx) = guard.as_ref() {
                    ctx.request_repaint();
                }
            }
            return LRESULT(0);
        } else if msg == WM_MOUSEACTIVATE {
            let _ = PostMessageW(hwnd, WM_REASSERT_ZORDER, WPARAM(0), LPARAM(0));
        }

        let orig = ORIG_WNDPROC.load(Ordering::Relaxed);
        if orig != 0 {
            let proc_fn: WNDPROC = Some(std::mem::transmute::<
                isize,
                unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
            >(orig));
            CallWindowProcW(proc_fn, hwnd, msg, wparam, lparam)
        } else {
            LRESULT(0)
        }
    }

    /// Owns WinEvent hooks, the `TaskbarCreated` subclass, and the `Ctrl+Alt+Space` global hotkey.
    pub struct ZOrderManager {
        hwnd: isize,
        hook_fg: HWINEVENTHOOK,
        hook_min: HWINEVENTHOOK,
        hotkey_registered: bool,
    }

    impl ZOrderManager {
        pub fn install(raw_hwnd: isize, ctx: egui::Context, is_dark: bool) -> Self {
            WIDGET_HWND.store(raw_hwnd, Ordering::Relaxed);
            IS_DARK_MODE.store(is_dark, Ordering::Relaxed);
            if let Ok(mut guard) = EGUI_CTX.lock() {
                *guard = Some(ctx);
            }
            let hwnd = to_hwnd(raw_hwnd);

            let (hook_fg, hook_min, hotkey_registered) = unsafe {
                let msg_id = RegisterWindowMessageW(w!("TaskbarCreated"));
                TASKBAR_CREATED_MSG.store(msg_id, Ordering::Relaxed);

                attach_desktop_owner(hwnd);

                if ORIG_WNDPROC.load(Ordering::Relaxed) == 0 {
                    let prev = SetWindowLongPtrW(
                        hwnd,
                        GWLP_WNDPROC,
                        widget_wndproc as *const () as usize as isize,
                    );
                    ORIG_WNDPROC.store(prev, Ordering::Relaxed);
                }

                let h_fg = SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    None,
                    Some(win_event_callback),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                );
                let h_min = SetWinEventHook(
                    EVENT_SYSTEM_MINIMIZESTART,
                    EVENT_SYSTEM_MINIMIZEEND,
                    None,
                    Some(win_event_callback),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                );

                let hk = RegisterHotKey(
                    hwnd,
                    HOTKEY_SUMMON_ID,
                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                    VK_SPACE.0 as u32,
                )
                .is_ok();

                (h_fg, h_min, hk)
            };

            enforce_z_order(raw_hwnd);

            Self {
                hwnd: raw_hwnd,
                hook_fg,
                hook_min,
                hotkey_registered,
            }
        }

        pub fn enforce(&self) {
            enforce_z_order(self.hwnd);
        }
    }

    impl Drop for ZOrderManager {
        fn drop(&mut self) {
            unsafe {
                if self.hotkey_registered && self.hwnd != 0 {
                    let _ = UnregisterHotKey(to_hwnd(self.hwnd), HOTKEY_SUMMON_ID);
                }
                if !self.hook_fg.0.is_null() {
                    let _ = UnhookWinEvent(self.hook_fg);
                }
                if !self.hook_min.0.is_null() {
                    let _ = UnhookWinEvent(self.hook_min);
                }
                let orig = ORIG_WNDPROC.swap(0, Ordering::Relaxed);
                if orig != 0 && self.hwnd != 0 {
                    let _ = SetWindowLongPtrW(to_hwnd(self.hwnd), GWLP_HWNDPARENT, 0);
                    let _ = SetWindowLongPtrW(to_hwnd(self.hwnd), GWLP_WNDPROC, orig);
                }
                if let Ok(mut guard) = EGUI_CTX.lock() {
                    *guard = None;
                }
                WIDGET_HWND.store(0, Ordering::Relaxed);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use eframe::egui;

    pub fn set_dwm_dark_flag(_is_dark: bool) {}
    pub fn take_hotkey_pressed() -> bool {
        false
    }

    pub struct ZOrderManager;

    impl ZOrderManager {
        pub fn install(_raw_hwnd: isize, _ctx: egui::Context, _is_dark: bool) -> Self {
            Self
        }
        pub fn enforce(&self) {}
    }
}

pub use imp::{set_dwm_dark_flag, take_hotkey_pressed, ZOrderManager};
