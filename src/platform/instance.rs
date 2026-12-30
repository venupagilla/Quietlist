#[cfg(windows)]
mod imp {
    use windows::core::w;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows::Win32::System::Threading::CreateMutexW;

    pub struct SingleInstance {
        handle: HANDLE,
    }

    impl SingleInstance {
        /// Acquires a named per-session mutex. Returns `None` if another instance is already running.
        pub fn acquire() -> Option<Self> {
            unsafe {
                let handle = CreateMutexW(None, false, w!("Local\\DesktopTodoWidget_SingleInstance_v1"))
                    .ok()?;
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    let _ = CloseHandle(handle);
                    return None;
                }
                Some(Self { handle })
            }
        }
    }

    impl Drop for SingleInstance {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct SingleInstance;

    impl SingleInstance {
        pub fn acquire() -> Option<Self> {
            Some(Self)
        }
    }
}

pub use imp::SingleInstance;
