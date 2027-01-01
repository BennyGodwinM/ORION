//! REL-06: Windows ending the session (shutdown, restart, or sign-out) while ORION is open.
//!
//! Windows asks every window `WM_QUERYENDSESSION` first. ORION says yes (it never blocks a
//! shutdown for good) but registers a short shutdown-block reason, so Windows keeps the
//! process alive while the next frame writes a recovery copy of the project and finishes the
//! pending writes (`OrionApp::save_for_session_end`). It then lifts the block and Windows goes
//! on. The project's lock file stays, as after any forced stop, so the next launch finds the
//! unclean end and offers the recovery copy. A solver that was running is a detached process
//! in WSL2; it ends with the WSL2 virtual machine, and the next launch reconnects to find it
//! ended (REL-11) and the case resumable from its last written time.

#[cfg(not(test))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

#[cfg(not(test))]
static ENDING: AtomicBool = AtomicBool::new(false);

// Tests run in parallel threads, each with an app of its own: the flag is then per thread, so
// one test's request is never taken by another test's frame.
#[cfg(test)]
thread_local! {
    static ENDING_HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
static WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// The reason Windows shows next to ORION while it writes (its shutdown screen).
pub const BLOCK_REASON: ui_text::Text = ui_text::text!("session_end.block_reason");

/// Sets what wakes the UI when the session is ending (an idle window draws no frames).
pub fn set_wake(wake: Box<dyn Fn() + Send + Sync>) {
    let _ = WAKE.set(wake);
}

/// Windows is ending the session: the next frame writes the recovery copy.
pub fn request() {
    #[cfg(test)]
    ENDING_HERE.with(|f| f.set(true));
    #[cfg(not(test))]
    ENDING.store(true, Ordering::SeqCst);
    if let Some(wake) = WAKE.get() {
        wake();
    }
}

/// Whether the session is ending and the recovery copy has not been written yet; reading it
/// clears it.
pub fn take() -> bool {
    #[cfg(test)]
    return ENDING_HERE.with(|f| f.replace(false));
    #[cfg(not(test))]
    ENDING.swap(false, Ordering::SeqCst)
}

#[cfg(windows)]
mod win32 {
    const WM_QUERYENDSESSION: u32 = 0x0011;
    const WM_ENDSESSION: u32 = 0x0016;
    /// This subclass's id among the window's subclasses.
    const SUBCLASS_ID: usize = 0x5354_5345; // "STSE"

    type SubclassProc = unsafe extern "system" fn(isize, u32, usize, isize, usize, usize) -> isize;

    #[link(name = "user32")]
    extern "system" {
        fn ShutdownBlockReasonCreate(hwnd: isize, reason: *const u16) -> i32;
        pub(super) fn ShutdownBlockReasonDestroy(hwnd: isize) -> i32;
    }

    #[link(name = "comctl32")]
    extern "system" {
        fn SetWindowSubclass(hwnd: isize, proc_: SubclassProc, id: usize, data: usize) -> i32;
        fn DefSubclassProc(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn RemoveWindowSubclass(hwnd: isize, proc_: SubclassProc, id: usize) -> i32;
    }

    const WM_NCDESTROY: u32 = 0x0082;

    unsafe extern "system" fn on_message(
        hwnd: isize,
        msg: u32,
        wparam: usize,
        lparam: isize,
        id: usize,
        _data: usize,
    ) -> isize {
        match msg {
            WM_QUERYENDSESSION => {
                let reason: Vec<u16> = super::BLOCK_REASON
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                // SAFETY: `reason` is a NUL-terminated UTF-16 string that outlives the call.
                ShutdownBlockReasonCreate(hwnd, reason.as_ptr());
                super::request();
                return 1; // TRUE: the session may end once the block is lifted.
            }
            WM_ENDSESSION if wparam == 0 => {
                // The shutdown was cancelled by another program: nothing to wait for.
                ShutdownBlockReasonDestroy(hwnd);
                super::take();
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, on_message, id);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }

    pub(super) fn install(hwnd: isize) -> bool {
        // SAFETY: `hwnd` is a live window owned by this thread; the procedure is a plain
        // `extern "system"` function that lives for the whole program.
        unsafe { SetWindowSubclass(hwnd, on_message, SUBCLASS_ID, 0) != 0 }
    }

    #[cfg(test)]
    pub(super) fn query_end_session(hwnd: isize) -> isize {
        #[link(name = "user32")]
        extern "system" {
            fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
        }
        // SAFETY: plain value arguments to a live window of this thread.
        unsafe { SendMessageW(hwnd, WM_QUERYENDSESSION, 0, 0) }
    }
}

/// Hooks `hwnd` so Windows ending the session writes a recovery copy first. Call once, on the
/// thread that owns the window.
pub fn watch(hwnd: isize) {
    #[cfg(windows)]
    if !win32::install(hwnd) {
        tracing::warn!(
            "could not hook the end of the Windows session; shutdown may skip the recovery copy"
        );
    }
    #[cfg(not(windows))]
    let _ = hwnd;
}

/// The recovery copy is written: lets Windows go on with the shutdown.
pub fn finished(hwnd: isize) {
    #[cfg(windows)]
    // SAFETY: plain value argument; a window with no block reason just returns FALSE.
    unsafe {
        win32::ShutdownBlockReasonDestroy(hwnd);
    }
    #[cfg(not(windows))]
    let _ = hwnd;
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::window_placement::test_window::TestWindow;

    /// REL-06 on Windows: a real `WM_QUERYENDSESSION` sent to a hooked window is agreed to and
    /// asks for the recovery copy.
    #[test]
    fn test_rel_06_query_end_session_is_agreed_to_and_requests_the_recovery_copy() {
        let window = TestWindow::new();
        watch(window.hwnd);
        take();
        assert_eq!(win32::query_end_session(window.hwnd), 1);
        assert!(take(), "the recovery copy was requested");
        finished(window.hwnd);
    }
}
