//! Epic czhzI0d (issue #156), Milestone A: the snapshot store, on real files.
//!
//! TOR-06-xNpQNiR (a plain-text snapshot after every change, no absolute path in it),
//! TOR-06-rQSTdKm (a large file stored once however many snapshots include it) and the storage
//! half of TOR-06-qWNiC3n (the store's count and size, equal to the folder on disk).

use project_store::snapshots::SnapshotStore;
use serde_json::json;
use std::path::{Path, PathBuf};

fn scratch(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "stokesfoam-snapshots-{label}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_under(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// TOR-06-xNpQNiR: Given a project with 10 recorded changes, When the project folder is
/// inspected, Then it contains 10 snapshots, one for each change, and every snapshot is plain
/// text and contains no absolute file path.
#[test]
fn test_tor_06_xnpqnir_ten_changes_give_ten_plain_text_snapshots_with_no_absolute_path() {
    let dir = scratch("xnpqnir");
    let store = SnapshotStore::open(&dir, "Study").unwrap();
    for n in 1..=10u64 {
        let object = store
            .put_object(format!("geometry-{n}").as_bytes())
            .unwrap();
        store
            .write_entry(
                n,
                &json!({"project": {"name": "Study"}, "after_change": n, "geometry_object": object}),
            )
            .unwrap();
    }
    assert_eq!(store.entry_count().unwrap(), 10, "one snapshot per change");
    for n in 1..=10u64 {
        assert_eq!(store.read_entry(n).unwrap()["after_change"], json!(n));
    }
    let mut files = Vec::new();
    files_under(&dir, &mut files);
    let root = dir.to_string_lossy().into_owned();
    for file in files {
        let bytes = std::fs::read(&file).unwrap();
        let text = String::from_utf8(bytes).expect("every snapshot file is plain text");
        assert!(
            !text.contains(&root),
            "{} holds the project's absolute path",
            file.file_name().unwrap().to_string_lossy()
        );
        assert!(
            !text.contains(":\\") && !text.contains("/home/") && !text.contains("/Users/"),
            "{} holds an absolute path: {text}",
            file.file_name().unwrap().to_string_lossy()
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// TOR-06-rQSTdKm: Given a 40 MB geometry file is part of all 10 snapshots of a project, When the
/// project folder is inspected, Then it holds exactly one copy of that file, identified by its
/// content hash, and the store grew by less than 1 MB for each snapshot after the first.
#[test]
fn test_tor_06_rqstdkm_a_forty_megabyte_file_in_ten_snapshots_is_stored_once() {
    let dir = scratch("rqstdkm");
    let store = SnapshotStore::open(&dir, "Study").unwrap();
    let big: Vec<u8> = (0..40 * 1024 * 1024u32).map(|i| (i % 251) as u8).collect();
    let mut sizes = Vec::new();
    let mut hash = String::new();
    for n in 1..=10u64 {
        hash = store.put_object(&big).unwrap();
        store
            .write_entry(n, &json!({"after_change": n, "geometry_object": hash}))
            .unwrap();
        sizes.push(store.size_bytes().unwrap());
    }
    assert_eq!(hash.len(), 64, "a SHA-256 in hex names the object");
    let mut files = Vec::new();
    files_under(&dir, &mut files);
    let copies: Vec<&PathBuf> = files
        .iter()
        .filter(|f| std::fs::metadata(f).unwrap().len() >= 40 * 1024 * 1024)
        .collect();
    assert_eq!(copies.len(), 1, "exactly one copy of the 40 MB file");
    assert!(
        copies[0].file_name().unwrap().to_string_lossy() == hash,
        "the copy is named by its content hash"
    );
    assert_eq!(
        store.get_object(&hash).unwrap(),
        big,
        "and reads back whole"
    );
    for pair in sizes.windows(2) {
        assert!(
            pair[1] - pair[0] < 1024 * 1024,
            "the store grew by {} bytes for one more snapshot",
            pair[1] - pair[0]
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// TOR-06-qWNiC3n (storage half): Given a project with 10 snapshots, Then the store's count is 10
/// and its size equals the size of the snapshot folder on disk.
#[test]
fn test_tor_06_qwnic3n_the_store_size_equals_the_folder_on_disk() {
    let dir = scratch("qwnic3n");
    let store = SnapshotStore::open(&dir, "Study").unwrap();
    for n in 1..=10u64 {
        let object = store.put_object(&vec![n as u8; 1000 * n as usize]).unwrap();
        store
            .write_entry(n, &json!({"after_change": n, "object": object}))
            .unwrap();
        store
            .write_delta(n, &json!({"section": "Geometry"}))
            .unwrap();
    }
    assert_eq!(store.entry_count().unwrap(), 10);
    let mut files = Vec::new();
    files_under(store.root(), &mut files);
    let on_disk: u64 = files
        .iter()
        .map(|f| std::fs::metadata(f).unwrap().len())
        .sum();
    assert_eq!(store.size_bytes().unwrap(), on_disk);
    assert!(on_disk > 50_000, "the folder is not empty: {on_disk}");
    let _ = std::fs::remove_dir_all(dir);
}

/// An object that was altered on disk is detected on read (the hash is the name).
#[test]
fn test_a_tampered_object_is_refused_by_its_hash() {
    let dir = scratch("tamper");
    let store = SnapshotStore::open(&dir, "Study").unwrap();
    let hash = store.put_object(b"original").unwrap();
    let path = store.root().join("objects").join(&hash);
    std::fs::write(&path, b"tampered").unwrap();
    let err = store.get_object(&hash).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData, "{err}");
    let _ = std::fs::remove_dir_all(dir);
}

/// SHA-256 known-answer vectors (FIPS 180-4): the object name really is the SHA-256 of the bytes.
#[test]
fn test_object_names_are_sha256_known_answers() {
    let dir = scratch("kat");
    let store = SnapshotStore::open(&dir, "Study").unwrap();
    assert_eq!(
        store.put_object(b"").unwrap(),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        store.put_object(b"abc").unwrap(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let _ = std::fs::remove_dir_all(dir);
}
