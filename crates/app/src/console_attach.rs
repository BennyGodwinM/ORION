//! `orion.exe` is a Windows GUI-subsystem program, so double-clicking it opens no console
//! window. When it is started from a terminal (`orion --version`, `orion run-script …`) it must
//! still print there: this attaches to the parent's console and, when the process was given no
//! standard handles, points them at it. A program whose output is redirected or piped keeps
//! the handles it was given.

/// Attaches to the console of the process that started this one, if it has one. A no-op off
/// Windows and when there is no parent console (a double-click).
pub fn attach_parent_console() {
    #[cfg(windows)]
    win32::attach();
}

#[cfg(windows)]
mod win32 {
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const STD_INPUT_HANDLE: u32 = -10i32 as u32;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const GENERIC_READ_WRITE: u32 = 0xC000_0000;
    const FILE_SHARE_READ_WRITE: u32 = 3;
    const OPEN_EXISTING: u32 = 3;
    const INVALID_HANDLE: isize = -1;

    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
        fn GetStdHandle(which: u32) -> isize;
        fn SetStdHandle(which: u32, handle: isize) -> i32;
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *const core::ffi::c_void,
            disposition: u32,
            flags: u32,
            template: isize,
        ) -> isize;
    }

    pub(super) fn attach() {
        // SAFETY: plain calls with value arguments; the wide strings are NUL-terminated and
        // outlive the calls.
        unsafe {
            if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
                return;
            }
            for (which, device) in [
                (STD_INPUT_HANDLE, "CONIN$"),
                (STD_OUTPUT_HANDLE, "CONOUT$"),
                (STD_ERROR_HANDLE, "CONOUT$"),
            ] {
                let current = GetStdHandle(which);
                if current != 0 && current != INVALID_HANDLE {
                    continue; // redirected or piped: keep it
                }
                let name: Vec<u16> = device.encode_utf16().chain(std::iter::once(0)).collect();
                let handle = CreateFileW(
                    name.as_ptr(),
                    GENERIC_READ_WRITE,
                    FILE_SHARE_READ_WRITE,
                    core::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    0,
                );
                if handle != INVALID_HANDLE {
                    SetStdHandle(which, handle);
                }
            }
        }
    }
}
