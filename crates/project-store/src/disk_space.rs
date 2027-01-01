//! REL-09: free disk space before writing. Below `WARN_BELOW_BYTES` (5 GB) the application warns;
//! below `STOP_BELOW_BYTES` (1 GB) it stops writing in a safe way (a run is stopped so that it
//! can be resumed, and no new run starts) — so a full disk never leaves a half-written file.

use std::path::Path;

/// One gigabyte as Windows Explorer counts it (2^30 bytes) — the stricter reading of "GB".
pub const GB: u64 = 1 << 30;
/// REL-09.1: free space below which the application warns.
pub const WARN_BELOW_BYTES: u64 = 5 * GB;
/// REL-09.2: free space below which the application stops writing safely.
pub const STOP_BELOW_BYTES: u64 = GB;

/// How much free space there is, against the REL-09 limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskLevel {
    Ok,
    /// Under 5 GB: warn.
    Low,
    /// Under 1 GB: stop writing safely.
    Critical,
}

pub fn level(free_bytes: u64) -> DiskLevel {
    if free_bytes < STOP_BELOW_BYTES {
        DiskLevel::Critical
    } else if free_bytes < WARN_BELOW_BYTES {
        DiskLevel::Low
    } else {
        DiskLevel::Ok
    }
}

/// `bytes` as gigabytes with one decimal, e.g. `4.2 GB`.
pub fn format_gb(bytes: u64) -> String {
    ui_text::tr!(
        "project_store.disk_space.gb",
        bytes = format!("{:.1}", bytes as f64 / GB as f64)
    )
}

/// Bytes free to the current user on the volume holding `path`. `path` need not exist yet: its
/// nearest existing ancestor is asked (a case folder that has not been written yet).
pub fn free_bytes(path: &Path) -> std::io::Result<u64> {
    let mut probe = path;
    while !probe.exists() {
        match probe.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => probe = parent,
            _ => break,
        }
    }
    sys::free_bytes(probe)
}

#[cfg(windows)]
mod sys {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    pub fn free_bytes(path: &Path) -> std::io::Result<u64> {
        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut available: u64 = 0;
        // SAFETY: `wide` is NUL-terminated and outlives the call; the out-pointer is a valid
        // u64 and the two optional out-pointers are null.
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut available,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(available)
        }
    }
}

#[cfg(unix)]
mod sys {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    pub fn free_bytes(path: &Path) -> std::io::Result<u64> {
        let c_path = CString::new(path.as_os_str().as_bytes())
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
        // SAFETY: `c_path` is NUL-terminated; `stat` is a plain-data out-parameter.
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        #[allow(clippy::unnecessary_cast)] // the field widths differ between platforms
        Ok(stat.f_bavail as u64 * stat.f_frsize as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// REL-09.1 / REL-09.2: the warning starts at 5 GB and the safe stop at 1 GB.
    #[test]
    fn test_rel_09_thresholds() {
        assert_eq!(level(10 * GB), DiskLevel::Ok);
        assert_eq!(level(5 * GB), DiskLevel::Ok);
        assert_eq!(level(5 * GB - 1), DiskLevel::Low);
        assert_eq!(level(GB), DiskLevel::Low);
        assert_eq!(level(GB - 1), DiskLevel::Critical);
        assert_eq!(level(0), DiskLevel::Critical);
        assert_eq!(format_gb(4 * GB + GB / 5), "4.2 GB");
    }

    /// The real volume answers, also for a folder that does not exist yet.
    #[test]
    fn test_rel_09_free_bytes_reads_the_real_volume() {
        let dir = std::env::temp_dir();
        let free = free_bytes(&dir).expect("temp dir volume");
        assert!(free > 0);
        let missing = dir.join("orion-no-such-dir").join("case");
        assert!(free_bytes(&missing).is_ok());
    }
}
