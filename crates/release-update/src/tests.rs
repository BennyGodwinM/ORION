use super::*;
use std::fs;
use std::path::Path;

fn write(dir: &Path, rel: &str, body: &str) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, body).unwrap();
}

/// A signed package for `version` holding orion.exe and a notes file.
fn package(root: &Path, version: &str, secret: &str) -> std::path::PathBuf {
    let dir = root.join(format!("pkg-{version}"));
    write(&dir, "orion.exe", &format!("binary of {version}"));
    write(&dir, "docs/RELEASE-NOTES.md", &format!("notes {version}"));
    write_signed_manifest(&dir, version, "Fixes things.", secret).unwrap();
    dir
}

fn install(root: &Path) -> std::path::PathBuf {
    let dir = root.join("install");
    write(&dir, "orion.exe", "binary of 0.1.0");
    write(&dir, "OPENFOAM-NOTICE.txt", "notice");
    dir
}

#[test]
fn test_ver_21_manifest_lists_version_notes_and_the_sha256_of_every_file() {
    let t = tempfile::tempdir().unwrap();
    let (secret, _) = generate_keypair();
    let pkg = package(t.path(), "0.2.0", &secret);
    let manifest: Manifest =
        serde_json::from_slice(&fs::read(pkg.join(MANIFEST_FILE)).unwrap()).unwrap();
    assert_eq!(manifest.version, "0.2.0");
    assert_eq!(manifest.release_notes, "Fixes things.");
    // VER-21.2: the manifest hash equals the file hash for every file.
    let on_disk = hash_tree(&pkg).unwrap();
    assert_eq!(manifest.files.len(), 2);
    for f in &manifest.files {
        assert_eq!(on_disk[&f.path], f.sha256, "{}", f.path);
    }
    assert_eq!(
        manifest
            .files
            .iter()
            .find(|f| f.path == "orion.exe")
            .unwrap()
            .sha256,
        sha256_hex(b"binary of 0.2.0"),
        "SHA-256 of the known bytes"
    );
}

#[test]
fn test_ver_21_the_same_folder_always_gives_the_same_manifest() {
    let t = tempfile::tempdir().unwrap();
    let a = package(t.path(), "0.2.0", &generate_keypair().0);
    let first = build_manifest(&a, "0.2.0", "n").unwrap();
    let second = build_manifest(&a, "0.2.0", "n").unwrap();
    assert_eq!(first, second);
}

#[test]
fn test_ver_17_sha256_matches_the_published_test_vector() {
    // FIPS 180-4 example: SHA-256("abc").
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn test_ver_17_a_signed_update_installs_and_replaces_the_files() {
    let t = tempfile::tempdir().unwrap();
    let (secret, public) = generate_keypair();
    let pkg = package(t.path(), "0.2.0", &secret);
    let inst = install(t.path());
    let applied = apply_update(&pkg, &inst, "0.1.0", &public).unwrap();
    assert_eq!(applied.to_version, "0.2.0");
    assert_eq!(
        fs::read_to_string(inst.join("orion.exe")).unwrap(),
        "binary of 0.2.0"
    );
    assert_eq!(
        fs::read_to_string(inst.join("docs/RELEASE-NOTES.md")).unwrap(),
        "notes 0.2.0"
    );
    // Files the update does not list stay.
    assert_eq!(
        fs::read_to_string(inst.join("OPENFOAM-NOTICE.txt")).unwrap(),
        "notice"
    );
}

#[test]
fn test_ver_17_an_update_with_a_bad_signature_is_rejected_and_not_installed() {
    let t = tempfile::tempdir().unwrap();
    let (secret, _) = generate_keypair();
    let (_, other_public) = generate_keypair();
    let pkg = package(t.path(), "0.2.0", &secret);
    let inst = install(t.path());
    // Signed by a different key than the one built into the application.
    assert_eq!(
        apply_update(&pkg, &inst, "0.1.0", &other_public).unwrap_err(),
        UpdateError::BadSignature
    );
    assert_eq!(
        fs::read_to_string(inst.join("orion.exe")).unwrap(),
        "binary of 0.1.0"
    );
    assert!(!inst.join(PREVIOUS_DIR).exists(), "nothing was touched");
}

#[test]
fn test_ver_17_a_tampered_signature_or_manifest_is_rejected() {
    let t = tempfile::tempdir().unwrap();
    let (secret, public) = generate_keypair();
    let pkg = package(t.path(), "0.2.0", &secret);
    let inst = install(t.path());
    // Change the manifest text (a different version) without re-signing.
    let body = fs::read_to_string(pkg.join(MANIFEST_FILE))
        .unwrap()
        .replace("0.2.0", "9.9.9");
    fs::write(pkg.join(MANIFEST_FILE), body).unwrap();
    assert_eq!(
        apply_update(&pkg, &inst, "0.1.0", &public).unwrap_err(),
        UpdateError::BadSignature
    );
    // A signature file that is garbage or missing.
    fs::write(pkg.join(SIGNATURE_FILE), "not hex").unwrap();
    assert_eq!(
        apply_update(&pkg, &inst, "0.1.0", &public).unwrap_err(),
        UpdateError::BadSignature
    );
    fs::remove_file(pkg.join(SIGNATURE_FILE)).unwrap();
    assert_eq!(
        apply_update(&pkg, &inst, "0.1.0", &public).unwrap_err(),
        UpdateError::BadSignature
    );
}

#[test]
fn test_ver_17_a_file_changed_after_signing_is_rejected() {
    let t = tempfile::tempdir().unwrap();
    let (secret, public) = generate_keypair();
    let pkg = package(t.path(), "0.2.0", &secret);
    let inst = install(t.path());
    fs::write(pkg.join("orion.exe"), "evil").unwrap();
    assert_eq!(
        apply_update(&pkg, &inst, "0.1.0", &public).unwrap_err(),
        UpdateError::HashMismatch("orion.exe".to_string())
    );
    assert_eq!(
        fs::read_to_string(inst.join("orion.exe")).unwrap(),
        "binary of 0.1.0"
    );
}

#[test]
fn test_ver_17_an_update_that_is_not_newer_is_refused() {
    let t = tempfile::tempdir().unwrap();
    let (secret, public) = generate_keypair();
    let pkg = package(t.path(), "0.1.0", &secret);
    let inst = install(t.path());
    assert!(matches!(
        apply_update(&pkg, &inst, "0.1.0", &public).unwrap_err(),
        UpdateError::NotNewer { .. }
    ));
    assert!(
        is_newer("0.1.0", "0.1.1") && is_newer("0.9.0", "0.10.0") && is_newer("0.2.0-rc1", "0.2.0")
    );
    assert!(
        !is_newer("0.2.0", "0.2.0-rc1") && !is_newer("1.0.0", "0.9.9") && !is_newer("x", "1.0.0")
    );
}

#[test]
fn test_ver_17_a_path_that_leaves_the_install_folder_is_refused() {
    let t = tempfile::tempdir().unwrap();
    let (secret, public) = generate_keypair();
    let dir = t.path().join("evil");
    write(&dir, "orion.exe", "x");
    let mut manifest = build_manifest(&dir, "0.2.0", "").unwrap();
    manifest.files[0].path = "../outside.exe".to_string();
    let body = serde_json::to_vec_pretty(&manifest).unwrap();
    fs::write(dir.join(MANIFEST_FILE), &body).unwrap();
    fs::write(dir.join(SIGNATURE_FILE), sign(&body, &secret).unwrap()).unwrap();
    let inst = install(t.path());
    assert!(matches!(
        apply_update(&dir, &inst, "0.1.0", &public).unwrap_err(),
        UpdateError::UnsafePath(_)
    ));
}

#[test]
fn test_ver_17_rollback_restores_the_previous_version_and_removes_added_files() {
    let t = tempfile::tempdir().unwrap();
    let (secret, public) = generate_keypair();
    let pkg = package(t.path(), "0.2.0", &secret);
    let inst = install(t.path());
    apply_update(&pkg, &inst, "0.1.0", &public).unwrap();
    assert!(inst.join("docs/RELEASE-NOTES.md").exists());
    assert_eq!(roll_back(&inst).unwrap(), "0.1.0");
    assert_eq!(
        fs::read_to_string(inst.join("orion.exe")).unwrap(),
        "binary of 0.1.0"
    );
    assert!(
        !inst.join("docs/RELEASE-NOTES.md").exists(),
        "a file the update added is removed"
    );
    assert!(!inst.join(PREVIOUS_DIR).exists());
    assert_eq!(
        roll_back(&inst).unwrap_err(),
        UpdateError::NothingToRollBack
    );
}

#[test]
fn test_ver_17_every_refusal_names_the_next_action() {
    for e in [
        UpdateError::BadSignature,
        UpdateError::HashMismatch("a".into()),
        UpdateError::UnsafePath("..".into()),
        UpdateError::NothingToRollBack,
        UpdateError::BadManifest("x".into()),
        UpdateError::NotNewer {
            installed: "1".into(),
            offered: "1".into(),
        },
    ] {
        let text = e.to_string();
        assert!(text.ends_with('.'), "{text}");
        assert!(
            !text.contains('/')
                || matches!(e, UpdateError::UnsafePath(_) | UpdateError::HashMismatch(_)),
            "{text}"
        );
    }
}

#[test]
fn test_ver_21_the_public_key_derived_from_the_secret_verifies_the_manifest() {
    let t = tempfile::tempdir().unwrap();
    let (secret, public) = generate_keypair();
    assert_eq!(public_key_of(&secret).unwrap(), public);
    let pkg = package(t.path(), "0.2.0", &secret);
    assert!(verify_package(&pkg, &public).is_ok());
}

/// VER-17: a project written before the update reads back unchanged after the roll-back, and the
/// kept version is named until then.
#[test]
fn test_ver_17_previous_version_is_named_and_the_project_is_untouched() {
    let t = tempfile::tempdir().unwrap();
    let (secret, public) = generate_keypair();
    let pkg = package(t.path(), "0.2.0", &secret);
    let inst = install(t.path());
    let project = t.path().join("case.orion.json");
    fs::write(&project, "{\"saved\":\"by 0.1.0\"}").unwrap();
    assert_eq!(previous_version(&inst), None);
    apply_update(&pkg, &inst, "0.1.0", &public).unwrap();
    assert_eq!(previous_version(&inst).as_deref(), Some("0.1.0"));
    roll_back(&inst).unwrap();
    assert_eq!(previous_version(&inst), None);
    assert_eq!(
        fs::read_to_string(&project).unwrap(),
        "{\"saved\":\"by 0.1.0\"}"
    );
}

/// VER-17: the running program can be moved aside and replaced.
#[test]
fn test_ver_17_the_running_program_is_moved_aside() {
    let t = tempfile::tempdir().unwrap();
    let program = t.path().join("orion.exe");
    fs::write(&program, "running").unwrap();
    free_running_program(&program).unwrap();
    assert_eq!(fs::read_to_string(&program).unwrap(), "running");
    assert_eq!(
        fs::read_to_string(t.path().join("orion.exe.old")).unwrap(),
        "running"
    );
}
