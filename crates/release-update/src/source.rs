//! Where updates come from (VER-22) and which release is offered (VER-24).
//!
//! The user's source is `None`, a folder (local or a network share), or a URL. This module never
//! opens a socket itself: a URL is read through the caller's [`Fetcher`], which is called for
//! `Source::Url` only, so `None` and a folder make no network request by construction.
//!
//! A folder holds a package (`manifest.json`, `manifest.sig` and the files) directly, or one
//! package per subfolder. A URL points to one feed document ([`Feed`]), so one check is one
//! request; the package files are fetched only after the user confirms an install.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    safe_relative, sha256_hex, verify_signature, version_key, Manifest, UpdateError, MANIFEST_FILE,
    SIGNATURE_FILE,
};

/// The release channel a manifest carries (VER-24). A manifest without one is stable.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    #[default]
    Stable,
    Preview,
}

impl Channel {
    /// The channel of a release that does not name one: a pre-release version is preview.
    pub fn of_version(version: &str) -> Channel {
        if version.contains('-') {
            Channel::Preview
        } else {
            Channel::Stable
        }
    }

    /// Whether a user on channel `self` is offered a release of channel `release`.
    pub fn offers(self, release: Channel) -> bool {
        self == Channel::Preview || release == Channel::Stable
    }
}

/// The update source chosen in Settings (VER-22).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    None,
    Folder(PathBuf),
    Url(String),
}

/// Reads one URL. Implemented by the application.
pub trait Fetcher {
    fn fetch(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, String>;
}

/// The document a URL source serves.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Feed {
    pub releases: Vec<FeedEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FeedEntry {
    /// The exact text of the release's `manifest.json` (the signature covers these bytes).
    pub manifest: String,
    pub signature: String,
    /// The folder of the package's files, relative to the feed's folder.
    pub base: String,
}

/// Where the files of an offered release are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    Folder(PathBuf),
    Url(String),
}

/// A release whose manifest signature has been checked.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub manifest: Manifest,
    manifest_bytes: Vec<u8>,
    signature: String,
    pub origin: Origin,
}

/// The result of one check.
#[derive(Debug, Default)]
pub struct CheckResult {
    /// The newest release on the user's channel that is newer than the installed one.
    pub offer: Option<Candidate>,
    /// Releases left out because their signature or manifest is not valid.
    pub ignored: usize,
}

const FEED_LIMIT: u64 = 8 * 1024 * 1024;

/// Turns one signed manifest into a candidate, or `None` when it cannot be trusted.
fn candidate(
    manifest_bytes: Vec<u8>,
    signature: String,
    origin: Origin,
    public_hex: &str,
) -> Option<Candidate> {
    verify_signature(&manifest_bytes, &signature, public_hex).ok()?;
    let manifest: Manifest = serde_json::from_slice(&manifest_bytes).ok()?;
    (manifest.format == 1).then_some(Candidate {
        manifest,
        manifest_bytes,
        signature,
        origin,
    })
}

fn folder_candidates(dir: &Path, public_hex: &str) -> Result<Vec<Option<Candidate>>, UpdateError> {
    let entries = fs::read_dir(dir).map_err(|_| {
        UpdateError::Io(
            "The update folder could not be read. Connect the drive or share, or change Settings > All settings > Update location, then check again."
                .to_string(),
        )
    })?;
    let mut folders = vec![dir.to_path_buf()];
    folders.extend(entries.filter_map(Result::ok).map(|e| e.path()));
    folders.sort();
    Ok(folders
        .into_iter()
        .filter_map(|f| {
            let body = fs::read(f.join(MANIFEST_FILE)).ok()?;
            let sig = fs::read_to_string(f.join(SIGNATURE_FILE)).unwrap_or_default();
            Some(candidate(body, sig, Origin::Folder(f), public_hex))
        })
        .collect())
}

/// `url` up to and including its last `/`.
fn url_folder(url: &str) -> String {
    let after = url.find("://").map_or(0, |i| i + 3);
    match url[after..].rfind('/') {
        Some(i) => url[..after + i + 1].to_string(),
        None => format!("{url}/"),
    }
}

/// Percent-encodes one relative path for a URL (`/` is kept).
fn encode_path(path: &str) -> String {
    path.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'/' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn url_candidates(
    url: &str,
    public_hex: &str,
    fetcher: &dyn Fetcher,
) -> Result<Vec<Option<Candidate>>, UpdateError> {
    let body = fetcher.fetch(url, FEED_LIMIT).map_err(UpdateError::Io)?;
    let feed: Feed = serde_json::from_slice(&body).map_err(|_| {
        UpdateError::Io(
            "The update URL did not return an ORION update feed. Check Settings > All settings > Update location."
                .to_string(),
        )
    })?;
    let folder = url_folder(url);
    Ok(feed
        .releases
        .into_iter()
        .map(|e| {
            let base = e.base.trim_matches('/');
            if base.split('/').any(|part| part == "..") {
                return None;
            }
            let base = if base.is_empty() {
                folder.clone()
            } else {
                format!("{folder}{}/", encode_path(base))
            };
            candidate(
                e.manifest.into_bytes(),
                e.signature,
                Origin::Url(base),
                public_hex,
            )
        })
        .collect())
}

/// One update check (VER-22, VER-24).
pub fn check(
    source: &Source,
    channel: Channel,
    installed_version: &str,
    public_hex: &str,
    fetcher: &dyn Fetcher,
) -> Result<CheckResult, UpdateError> {
    let found = match source {
        Source::None => return Ok(CheckResult::default()),
        Source::Folder(dir) => folder_candidates(dir, public_hex)?,
        Source::Url(url) => url_candidates(url, public_hex, fetcher)?,
    };
    let ignored = found.iter().filter(|c| c.is_none()).count();
    let installed = version_key(installed_version);
    let offer = found
        .into_iter()
        .flatten()
        .filter(|c| channel.offers(c.manifest.channel))
        .filter_map(|c| {
            let key = version_key(&c.manifest.version)?;
            (Some(key) > installed).then_some((key, c))
        })
        .max_by_key(|(key, _)| *key)
        .map(|(_, c)| c);
    Ok(CheckResult { offer, ignored })
}

/// The package folder of a candidate, ready for `apply_update`. A folder release is used where
/// it is; a URL release is downloaded into `staging` (call only after the user confirms).
pub fn package_folder(
    candidate: &Candidate,
    staging: &Path,
    fetcher: &dyn Fetcher,
) -> Result<PathBuf, UpdateError> {
    let base = match &candidate.origin {
        Origin::Folder(dir) => return Ok(dir.clone()),
        Origin::Url(base) => base,
    };
    let write = |path: &Path, bytes: &[u8]| {
        path.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(path, bytes))
            .map_err(|e| {
                UpdateError::Io(format!(
                    "The update could not be saved ({e}). Free some disk space, then try again."
                ))
            })
    };
    let _ = fs::remove_dir_all(staging);
    for f in &candidate.manifest.files {
        if !safe_relative(&f.path) {
            return Err(UpdateError::UnsafePath(f.path.clone()));
        }
        let url = format!("{base}{}", encode_path(&f.path));
        let bytes = fetcher.fetch(&url, f.size).map_err(UpdateError::Io)?;
        if sha256_hex(&bytes) != f.sha256 {
            return Err(UpdateError::HashMismatch(f.path.clone()));
        }
        write(&staging.join(&f.path), &bytes)?;
    }
    write(&staging.join(MANIFEST_FILE), &candidate.manifest_bytes)?;
    write(
        &staging.join(SIGNATURE_FILE),
        candidate.signature.as_bytes(),
    )?;
    Ok(staging.to_path_buf())
}

/// A feed of the signed packages in `packages` (each a folder with `manifest.json` and
/// `manifest.sig`); each entry's `base` is the folder's name.
pub fn build_feed(packages: &[PathBuf]) -> Result<Feed, UpdateError> {
    let releases = packages
        .iter()
        .map(|dir| {
            let read = |name: &str| {
                fs::read_to_string(dir.join(name)).map_err(|e| {
                    UpdateError::Io(format!(
                        "Could not read {name} of a package ({e}). Create it with 'orion-release manifest', then try again."
                    ))
                })
            };
            Ok(FeedEntry {
                manifest: read(MANIFEST_FILE)?,
                signature: read(SIGNATURE_FILE)?,
                base: dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            })
        })
        .collect::<Result<Vec<_>, UpdateError>>()?;
    Ok(Feed { releases })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{generate_keypair, write_signed_manifest};
    use std::cell::RefCell;

    struct Recorder(RefCell<Vec<String>>, Vec<u8>);

    impl Fetcher for Recorder {
        fn fetch(&self, url: &str, _max: u64) -> Result<Vec<u8>, String> {
            self.0.borrow_mut().push(url.to_string());
            Ok(self.1.clone())
        }
    }

    fn package(root: &Path, version: &str, secret: &str) -> PathBuf {
        let dir = root.join(version);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("orion.exe"), version).unwrap();
        write_signed_manifest(&dir, version, "notes", secret).unwrap();
        dir
    }

    #[test]
    fn test_ver_22_none_and_folder_sources_never_fetch() {
        let tmp = tempfile::tempdir().unwrap();
        let (secret, public) = generate_keypair();
        package(tmp.path(), "0.2.0", &secret);
        let net = Recorder(RefCell::default(), Vec::new());
        for _ in 0..10 {
            let none = check(&Source::None, Channel::Stable, "0.1.0", &public, &net).unwrap();
            assert!(none.offer.is_none());
            let folder = Source::Folder(tmp.path().to_path_buf());
            let found = check(&folder, Channel::Stable, "0.1.0", &public, &net).unwrap();
            let offer = found.offer.unwrap();
            assert_eq!(offer.manifest.version, "0.2.0");
            package_folder(&offer, &tmp.path().join("staging"), &net).unwrap();
        }
        assert!(net.0.borrow().is_empty());
    }

    #[test]
    fn test_ver_24_stable_offers_no_preview_of_five_and_five() {
        let tmp = tempfile::tempdir().unwrap();
        let (secret, public) = generate_keypair();
        // Previews are the newer ones, so a wrong filter would offer one.
        let mut packages = Vec::new();
        for n in 1..=5 {
            packages.push(package(tmp.path(), &format!("0.{n}.0"), &secret));
            packages.push(package(tmp.path(), &format!("1.{n}.0-rc1"), &secret));
        }
        let feed = serde_json::to_vec(&build_feed(&packages).unwrap()).unwrap();
        let net = Recorder(RefCell::default(), feed);
        let url = Source::Url("http://host/feed.json".to_string());
        let sources = [url, Source::Folder(tmp.path().to_path_buf())];
        for source in &sources {
            // Every version offered on stable, walking up from the installed one.
            let mut installed = "0.0.1".to_string();
            let mut offered = Vec::new();
            while let Some(c) = check(source, Channel::Stable, &installed, &public, &net)
                .unwrap()
                .offer
            {
                assert_eq!(c.manifest.channel, Channel::Stable);
                installed = c.manifest.version.clone();
                offered.push(installed.clone());
            }
            assert_eq!(offered, ["0.5.0"]);
            let preview = check(source, Channel::Preview, "0.0.1", &public, &net).unwrap();
            assert_eq!(preview.offer.unwrap().manifest.version, "1.5.0-rc1");
        }
    }

    #[test]
    fn test_ver_24_a_manifest_without_a_channel_is_stable() {
        let old = r#"{"format":1,"version":"0.2.0","release_notes":"n","files":[]}"#;
        let m: Manifest = serde_json::from_str(old).unwrap();
        assert_eq!(m.channel, Channel::Stable);
        assert_eq!(Channel::of_version("1.0.0-beta"), Channel::Preview);
    }

    #[test]
    fn test_ver_22_a_bad_signature_is_not_offered() {
        let tmp = tempfile::tempdir().unwrap();
        let (secret, _) = generate_keypair();
        let (_, other) = generate_keypair();
        package(tmp.path(), "0.2.0", &secret);
        let net = Recorder(RefCell::default(), Vec::new());
        let source = Source::Folder(tmp.path().to_path_buf());
        let found = check(&source, Channel::Stable, "0.1.0", &other, &net).unwrap();
        assert!(found.offer.is_none());
        assert_eq!(found.ignored, 1);
    }
}
