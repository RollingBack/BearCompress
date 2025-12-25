#[cfg(windows)]
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
};

/// Set the current process to a background priority to avoid interfering with user tasks.
pub fn set_low_priority() {
    #[cfg(windows)]
    unsafe {
        let handle = GetCurrentProcess();
        SetPriorityClass(handle, BELOW_NORMAL_PRIORITY_CLASS);
    }
}

/// Reset the current process to normal priority.
pub fn set_normal_priority() {
    #[cfg(windows)]
    unsafe {
        let handle = GetCurrentProcess();
        SetPriorityClass(handle, NORMAL_PRIORITY_CLASS);
    }
}

/// A scope guard that sets low priority and restores it on drop.
pub struct PriorityGuard;

impl PriorityGuard {
    pub fn new() -> Self {
        set_low_priority();
        Self
    }
}

impl Drop for PriorityGuard {
    fn drop(&mut self) {
        set_normal_priority();
    }
}
