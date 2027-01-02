//! Windows COM single-threaded apartment guard.

use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED,
    CoInitializeEx,
    CoUninitialize,
};

/// A COM apartment joined for the current thread for as long as the guard
/// lives. Declare it before any COM interface so those drop first.
///
/// Joins a single-threaded apartment, as `ShellExecuteExW`'s documentation
/// asks for: some shell extensions it may load need STA. If the thread is
/// already in a multithreaded apartment the join fails with
/// `RPC_E_CHANGED_MODE`; the shell calls here still work there, so the guard
/// just doesn't release it. Clipboard mode uses it too, on a thread of its
/// own, since WinRT's `Clipboard` refuses activation from an MTA.
pub(super) struct ComApartment {
    joined: bool,
}

impl ComApartment {
    #[expect(unsafe_code, reason = "initializes COM as STA on the current thread")]
    pub(super) fn enter() -> Self {
        // SAFETY: initializes COM as a single-threaded apartment for the
        // current thread; paired with `CoUninitialize` on drop when `hr.is_ok()`.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self { joined: hr.is_ok() }
    }
}

impl Drop for ComApartment {
    #[expect(unsafe_code, reason = "uninitializes the thread's COM STA apartment")]
    fn drop(&mut self) {
        if self.joined {
            // SAFETY: `self.joined` is true only when `CoInitializeEx`
            // succeeded on this thread, and `ComApartment` stays on it.
            unsafe { CoUninitialize() };
        }
    }
}
