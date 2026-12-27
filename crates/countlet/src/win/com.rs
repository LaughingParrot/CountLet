//! Parts of Windows that a thread must start before it uses them.

use std::sync::Once;
use windows::Win32::System::Com::{
    CoInitializeEx, CoIncrementMTAUsage, CoUninitialize, COINIT, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED,
};

/// Keeps these parts loaded until CountLet ends. Otherwise Windows takes them away as soon as the last thread has
/// finished with them, even while another one is just beginning to use them, and that ends the program.
pub fn keep() {
    static KEPT: Once = Once::new();
    // What it returns would only be needed to take it back.
    KEPT.call_once(|| {
        let _ = unsafe { CoIncrementMTAUsage() };
    });
}

/// Lasts as long as the thread uses them. Everything that it got from them must be gone before, so it is made first.
pub struct Com(bool);

impl Com {
    /// For work in the background.
    pub fn shared() -> Self {
        Com::start(COINIT_MULTITHREADED)
    }

    /// For the windows of Windows, such as the one for choosing a file.
    pub fn alone() -> Self {
        Com::start(COINIT_APARTMENTTHREADED)
    }

    fn start(kind: COINIT) -> Self {
        keep();
        Com(unsafe { CoInitializeEx(None, kind) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}
