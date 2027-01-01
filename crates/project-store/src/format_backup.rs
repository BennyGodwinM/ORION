//! VER-18: an update never changes the project file format without a migration step, and a
//! project is backed up before it is migrated. Project files carry `"format_version"`; files
//! written before it existed (the StokesFOAM-era `<name>.stokesfoam.json` and early
//! `<name>.orion.json` files) count as version 0. Opening a project whose file is older than
//! [`CURRENT_FORMAT_VERSION`] first copies it byte for byte to
//! `<dir>/backups/<file name>.v<old version>-<UTC YYYYMMDDTHHMMSSZ>.bak`. An existing backup is
//! never overwritten. If the copy fails, the caller must not migrate.

use std::io;
use std::path::{Path, PathBuf};

/// The project file format this build writes. Raise it, with a migration, when the format changes.
pub const CURRENT_FORMAT_VERSION: u32 = 1;

/// The key a project file stores its format version under.
pub const FORMAT_VERSION_KEY: &str = "format_version";

/// The folder, inside the project folder, that holds pre-migration backups.
pub const BACKUPS_DIR: &str = "backups";

/// The format version a file was written with; 0 when it carries none.
pub fn file_format_version(path: &Path) -> io::Result<u32> {
    let bytes = std::fs::read(path)?;
    let version = serde_json::from_slice::<serde_json::Value>(&bytes)
        .ok()
        .and_then(|v| v.get(FORMAT_VERSION_KEY)?.as_u64())
        .unwrap_or(0);
    Ok(u32::try_from(version).unwrap_or(u32::MAX))
}

/// `<dir>/backups/<file_name>.v<version>-<stamp>.bak`.
pub fn backup_path(dir: &Path, file_name: &str, version: u32, unix_secs: u64) -> PathBuf {
    dir.join(BACKUPS_DIR).join(format!(
        "{file_name}.v{version}-{}.bak",
        utc_stamp(unix_secs)
    ))
}

/// Backs up the project file of `name` in `dir` if opening it would migrate it (a legacy
/// file name, or a format version below the current one). Returns the backup's path, or `None`
/// when no migration is due. Call before anything is migrated or written.
pub fn backup_before_migration(dir: &Path, name: &str) -> io::Result<Option<PathBuf>> {
    let current = crate::project_file::project_file_path(dir, name);
    let legacy = crate::project_file::legacy_project_file_path(dir, name);
    // An ORION file of the same name is never replaced by the legacy one, so only it counts.
    let (source, is_legacy) = if current.is_file() {
        (current, false)
    } else if legacy.is_file() {
        (legacy, true)
    } else {
        return Ok(None);
    };
    let version = file_format_version(&source)?;
    if !is_legacy && version >= CURRENT_FORMAT_VERSION {
        return Ok(None);
    }
    let file_name = source.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            ui_text::tr!("project_store.format_backup.project_file_name"),
        )
    })?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let original = std::fs::read(&source)?;
    std::fs::create_dir_all(dir.join(BACKUPS_DIR))?;
    // A later second gives a new name when a backup of the same second exists.
    for secs in now..now + 1000 {
        let target = backup_path(dir, file_name, version, secs);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(mut file) => {
                use std::io::Write;
                let written = file.write_all(&original).and_then(|()| file.sync_all());
                if let Err(e) = written {
                    drop(file);
                    let _ = std::fs::remove_file(&target);
                    return Err(e);
                }
                return Ok(Some(target));
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        ui_text::tr!("project_store.format_backup.too_many_backups_in_one_second"),
    ))
}

/// `YYYYMMDDTHHMMSSZ` for a Unix time in seconds (proleptic Gregorian, UTC).
fn utc_stamp(unix_secs: u64) -> String {
    let (days, rem) = ((unix_secs / 86_400) as i64, unix_secs % 86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_stamp_is_calendar_correct() {
        assert_eq!(utc_stamp(0), "19700101T000000Z");
        assert_eq!(utc_stamp(1_709_164_800 + 3661), "20240229T010101Z");
    }
}
