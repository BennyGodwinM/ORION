//! ORION release manifest and update package (VER-17, VER-21).
//!
//! A release has an installer, an update package and a signed manifest (VER-21). The manifest
//! (`manifest.json`) lists the version, the release notes and the SHA-256 hash of each file of
//! the update package. Its signature (`manifest.sig`, hex of an Ed25519 signature over the exact
//! bytes of `manifest.json`) travels beside it. An update is installed only when the signature
//! verifies against the public key built into ORION and every file matches its hash (VER-17).
//! The previous version is kept so the user can go back.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Component, Path, PathBuf};

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub mod source;
pub use source::Channel;

/// File name of the manifest inside an update package.
pub const MANIFEST_FILE: &str = "manifest.json";
/// File name of the manifest signature inside an update package.
pub const SIGNATURE_FILE: &str = "manifest.sig";
/// Folder inside the install folder that keeps the previous version for rollback.
pub const PREVIOUS_DIR: &str = ".orion-previous";
/// Folder inside the install folder used while an update is being applied.
const STAGING_DIR: &str = ".orion-update-staging";
/// File inside `PREVIOUS_DIR` that lists the files of the version that was kept.
const PREVIOUS_LIST: &str = "previous.json";

/// One file of the update package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    /// Path relative to the install folder, with `/` separators.
    pub path: String,
    /// Lower-case hex SHA-256 of the file.
    pub sha256: String,
    pub size: u64,
}

/// The manifest of a release (VER-21).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub version: String,
    pub release_notes: String,
    /// VER-24: stable or preview. Missing in a manifest means stable.
    #[serde(default)]
    pub channel: Channel,
    pub files: Vec<FileEntry>,
}

/// Why an update was refused. Each message names the problem and the next action.
#[derive(Debug, PartialEq, Eq)]
pub enum UpdateError {
    /// A file could not be read or written.
    Io(String),
    /// The manifest is not valid JSON of the expected shape.
    BadManifest(String),
    /// The signature is missing, malformed, or does not match the manifest (VER-17).
    BadSignature,
    /// A file's hash differs from the manifest (VER-21.2).
    HashMismatch(String),
    /// The package is not newer than the installed version.
    NotNewer { installed: String, offered: String },
    /// A path in the manifest would write outside the install folder.
    UnsafePath(String),
    /// No previous version is kept.
    NothingToRollBack,
}

impl std::fmt::Display for UpdateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UpdateError::Io(m) => write!(f, "{m}"),
            UpdateError::BadManifest(m) => write!(
                f,
                "{}",
                ui_text::tr!("release_update.the_update_manifest_is_not_valid", m = m)
            ),
            UpdateError::BadSignature => write!(
                f,
                "{}",
                ui_text::tr!("release_update.the_update_s_signature_is_not")
            ),
            UpdateError::HashMismatch(p) => write!(
                f,
                "{}",
                ui_text::tr!("release_update.the_update_file_does_not_match", p = p)
            ),
            UpdateError::NotNewer { installed, offered } => write!(
                f,
                "{}",
                ui_text::tr!(
                    "release_update.the_update_v_is_not_newer",
                    offered = offered,
                    installed = installed
                )
            ),
            UpdateError::UnsafePath(p) => write!(
                f,
                "{}",
                ui_text::tr!("release_update.the_update_lists_a_file_path", p = p)
            ),
            UpdateError::NothingToRollBack => write!(
                f,
                "{}",
                ui_text::tr!("release_update.there_is_no_previous_version_to")
            ),
        }
    }
}

impl std::error::Error for UpdateError {}

fn io(context: &str, e: std::io::Error) -> UpdateError {
    UpdateError::Io(ui_text::tr!(
        "release_update.check_that_the_folder_exists_and",
        context = context,
        e = e
    ))
}

/// Lower-case hex SHA-256 of a byte slice.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn hex_decode(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return None;
    }
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok())
        .collect()
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Generate a signing key pair. Returns (secret key hex, public key hex).
pub fn generate_keypair() -> (String, String) {
    let key = SigningKey::generate(&mut rand_core::OsRng);
    (
        hex_encode(&key.to_bytes()),
        hex_encode(key.verifying_key().as_bytes()),
    )
}

fn signing_key(secret_hex: &str) -> Result<SigningKey, UpdateError> {
    let bytes: [u8; 32] = hex_decode(secret_hex)
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| {
            UpdateError::Io(ui_text::tr!("release_update.the_signing_key_must_be_64").to_string())
        })?;
    Ok(SigningKey::from_bytes(&bytes))
}

/// The public key (hex) that matches a secret key (hex).
pub fn public_key_of(secret_hex: &str) -> Result<String, UpdateError> {
    Ok(hex_encode(
        signing_key(secret_hex)?.verifying_key().as_bytes(),
    ))
}

/// Sign the exact bytes of a manifest. Returns the hex signature.
pub fn sign(manifest_bytes: &[u8], secret_hex: &str) -> Result<String, UpdateError> {
    let key = signing_key(secret_hex)?;
    Ok(hex_encode(&key.sign(manifest_bytes).to_bytes()))
}

/// Verify a manifest against its signature and a public key (VER-17).
pub fn verify_signature(
    manifest_bytes: &[u8],
    signature_hex: &str,
    public_hex: &str,
) -> Result<(), UpdateError> {
    let public: [u8; 32] = hex_decode(public_hex)
        .and_then(|b| b.try_into().ok())
        .ok_or(UpdateError::BadSignature)?;
    let public = VerifyingKey::from_bytes(&public).map_err(|_| UpdateError::BadSignature)?;
    let sig: [u8; 64] = hex_decode(signature_hex)
        .and_then(|b| b.try_into().ok())
        .ok_or(UpdateError::BadSignature)?;
    public
        .verify(manifest_bytes, &Signature::from_bytes(&sig))
        .map_err(|_| UpdateError::BadSignature)
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), UpdateError> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| {
            io(
                ui_text::tr!("release_update.could_not_read_the_update_folder"),
                e,
            )
        })?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect_files(&p, out)?;
        } else {
            out.push(p);
        }
    }
    Ok(())
}

fn rel_string(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .unwrap_or(p)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// Build the manifest of every file under `dir` (VER-21). The manifest and signature files are
/// left out. Files are listed in path order so the same folder always gives the same manifest.
pub fn build_manifest(
    dir: &Path,
    version: &str,
    release_notes: &str,
) -> Result<Manifest, UpdateError> {
    let mut paths = Vec::new();
    collect_files(dir, &mut paths)?;
    let mut files = Vec::new();
    for p in paths {
        let rel = rel_string(dir, &p);
        if rel == MANIFEST_FILE || rel == SIGNATURE_FILE {
            continue;
        }
        let bytes = fs::read(&p)
            .map_err(|e| io(&ui_text::tr!("release_update.could_not_read", rel = rel), e))?;
        files.push(FileEntry {
            path: rel,
            sha256: sha256_hex(&bytes),
            size: bytes.len() as u64,
        });
    }
    Ok(Manifest {
        format: 1,
        version: version.to_string(),
        release_notes: release_notes.to_string(),
        channel: Channel::of_version(version),
        files,
    })
}

/// Write `manifest.json` and `manifest.sig` into `dir` for the files already there.
pub fn write_signed_manifest(
    dir: &Path,
    version: &str,
    release_notes: &str,
    secret_hex: &str,
) -> Result<Manifest, UpdateError> {
    let manifest = build_manifest(dir, version, release_notes)?;
    let body = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| UpdateError::BadManifest(e.to_string()))?;
    let sig = sign(&body, secret_hex)?;
    fs::write(dir.join(MANIFEST_FILE), &body).map_err(|e| {
        io(
            ui_text::tr!("release_update.could_not_write_the_manifest"),
            e,
        )
    })?;
    fs::write(dir.join(SIGNATURE_FILE), sig).map_err(|e| {
        io(
            ui_text::tr!("release_update.could_not_write_the_signature"),
            e,
        )
    })?;
    Ok(manifest)
}

/// Parse `x.y.z[-pre]` into numbers for comparison. A pre-release sorts below its release.
fn version_key(v: &str) -> Option<(u64, u64, u64, bool)> {
    let v = v.trim().trim_start_matches('v');
    let (core, pre) = match v.split_once('-') {
        Some((c, _)) => (c, true),
        None => (v, false),
    };
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    let key = (parts.next()??, parts.next()??, parts.next()??, !pre);
    parts.next().is_none().then_some(key)
}

/// Is `offered` a newer version than `installed`?
pub fn is_newer(installed: &str, offered: &str) -> bool {
    match (version_key(installed), version_key(offered)) {
        (Some(a), Some(b)) => b > a,
        _ => false,
    }
}

/// A package whose signature and file hashes have been checked.
#[derive(Debug)]
pub struct VerifiedPackage {
    pub manifest: Manifest,
}

fn safe_relative(path: &str) -> bool {
    !path.is_empty()
        && path != MANIFEST_FILE
        && path != SIGNATURE_FILE
        && !path.starts_with(PREVIOUS_DIR)
        && !path.starts_with(STAGING_DIR)
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

/// Verify a package folder: signature first (a bad signature stops everything, VER-17), then
/// the hash of every listed file (VER-21.2).
pub fn verify_package(dir: &Path, public_hex: &str) -> Result<VerifiedPackage, UpdateError> {
    let body = fs::read(dir.join(MANIFEST_FILE)).map_err(|e| {
        io(
            ui_text::tr!("release_update.could_not_read_the_manifest"),
            e,
        )
    })?;
    let sig =
        fs::read_to_string(dir.join(SIGNATURE_FILE)).map_err(|_| UpdateError::BadSignature)?;
    verify_signature(&body, &sig, public_hex)?;
    let manifest: Manifest =
        serde_json::from_slice(&body).map_err(|e| UpdateError::BadManifest(e.to_string()))?;
    if manifest.format != 1 {
        return Err(UpdateError::BadManifest(ui_text::tr!(
            "release_update.unknown_format",
            manifest = manifest.format
        )));
    }
    for f in &manifest.files {
        if !safe_relative(&f.path) {
            return Err(UpdateError::UnsafePath(f.path.clone()));
        }
        let bytes =
            fs::read(dir.join(&f.path)).map_err(|_| UpdateError::HashMismatch(f.path.clone()))?;
        if sha256_hex(&bytes) != f.sha256 {
            return Err(UpdateError::HashMismatch(f.path.clone()));
        }
    }
    Ok(VerifiedPackage { manifest })
}

/// The outcome of a successful update.
#[derive(Debug, PartialEq, Eq)]
pub struct Applied {
    pub from_version: String,
    pub to_version: String,
}

fn copy_into(src: &Path, dst: &Path) -> Result<(), UpdateError> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| io(ui_text::tr!("release_update.could_not_create_a_folder"), e))?;
    }
    fs::copy(src, dst)
        .map(|_| ())
        .map_err(|e| io(ui_text::tr!("release_update.could_not_copy_a_file"), e))
}

/// Install a verified update into `install_dir`, keeping the files it replaces under
/// `PREVIOUS_DIR` so `roll_back` can restore them (VER-17). On any failure the install folder is
/// put back as it was.
pub fn apply_update(
    package_dir: &Path,
    install_dir: &Path,
    installed_version: &str,
    public_hex: &str,
) -> Result<Applied, UpdateError> {
    let package = verify_package(package_dir, public_hex)?;
    let manifest = package.manifest;
    if !is_newer(installed_version, &manifest.version) {
        return Err(UpdateError::NotNewer {
            installed: installed_version.to_string(),
            offered: manifest.version,
        });
    }
    let previous = install_dir.join(PREVIOUS_DIR);
    let staging = install_dir.join(STAGING_DIR);
    let _ = fs::remove_dir_all(&staging);
    // 1. Stage the new files next to the install, so a failure here changes nothing.
    for f in &manifest.files {
        copy_into(&package_dir.join(&f.path), &staging.join(&f.path))?;
    }
    // 2. Keep what is replaced (replaces an older kept version: one step back is kept).
    let _ = fs::remove_dir_all(&previous);
    fs::create_dir_all(&previous).map_err(|e| {
        io(
            ui_text::tr!("release_update.could_not_create_the_rollback_folder"),
            e,
        )
    })?;
    let mut replaced = Vec::new();
    let mut added = Vec::new();
    let result = (|| {
        for f in &manifest.files {
            let live = install_dir.join(&f.path);
            if live.is_file() {
                copy_into(&live, &previous.join(&f.path))?;
                replaced.push(f.path.clone());
            } else {
                added.push(f.path.clone());
            }
        }
        let list = PreviousList {
            version: installed_version.to_string(),
            replaced: replaced.clone(),
            added: added.clone(),
        };
        fs::write(
            previous.join(PREVIOUS_LIST),
            serde_json::to_vec_pretty(&list).unwrap_or_default(),
        )
        .map_err(|e| {
            io(
                ui_text::tr!("release_update.could_not_record_the_previous_version"),
                e,
            )
        })?;
        // 3. Put the new files in place.
        for f in &manifest.files {
            copy_into(&staging.join(&f.path), &install_dir.join(&f.path))?;
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&staging);
    if let Err(e) = result {
        // Restore what was replaced and remove what was added, then drop the rollback folder.
        for p in &replaced {
            let _ = copy_into(&previous.join(p), &install_dir.join(p));
        }
        for p in &added {
            let _ = fs::remove_file(install_dir.join(p));
        }
        let _ = fs::remove_dir_all(&previous);
        return Err(e);
    }
    Ok(Applied {
        from_version: installed_version.to_string(),
        to_version: manifest.version,
    })
}

#[derive(Serialize, Deserialize)]
struct PreviousList {
    version: String,
    replaced: Vec<String>,
    added: Vec<String>,
}

/// The version `roll_back` would restore, when the last update kept one.
pub fn previous_version(install_dir: &Path) -> Option<String> {
    previous_list(install_dir).map(|l| l.version)
}

fn previous_list(install_dir: &Path) -> Option<PreviousList> {
    let bytes = fs::read(install_dir.join(PREVIOUS_DIR).join(PREVIOUS_LIST)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Windows will not overwrite a running program but lets it be renamed: move it aside (to
/// `<name>.old`) and put an unlocked copy in its place, which an update or a roll-back can then
/// replace.
pub fn free_running_program(program: &Path) -> std::io::Result<()> {
    let mut aside = program.as_os_str().to_owned();
    aside.push(".old");
    let aside = PathBuf::from(aside);
    let _ = fs::remove_file(&aside);
    fs::rename(program, &aside)?;
    fs::copy(&aside, program).map(|_| ()).inspect_err(|_| {
        let _ = fs::rename(&aside, program);
    })
}

/// Go back to the version kept by the last update. Returns the version restored.
pub fn roll_back(install_dir: &Path) -> Result<String, UpdateError> {
    let previous = install_dir.join(PREVIOUS_DIR);
    let list = previous_list(install_dir).ok_or(UpdateError::NothingToRollBack)?;
    for p in &list.replaced {
        copy_into(&previous.join(p), &install_dir.join(p))?;
    }
    for p in &list.added {
        let _ = fs::remove_file(install_dir.join(p));
    }
    fs::remove_dir_all(&previous).map_err(|e| {
        io(
            ui_text::tr!("release_update.could_not_remove_the_rollback_folder"),
            e,
        )
    })?;
    Ok(list.version)
}

/// SHA-256 of each file under `dir`, keyed by relative path. Used by release checks that compare
/// the manifest with the files on disk (VER-21.2).
pub fn hash_tree(dir: &Path) -> Result<BTreeMap<String, String>, UpdateError> {
    let mut paths = Vec::new();
    collect_files(dir, &mut paths)?;
    let mut out = BTreeMap::new();
    for p in paths {
        let bytes = fs::read(&p)
            .map_err(|e| io(ui_text::tr!("release_update.could_not_read_a_file"), e))?;
        out.insert(rel_string(dir, &p), sha256_hex(&bytes));
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
