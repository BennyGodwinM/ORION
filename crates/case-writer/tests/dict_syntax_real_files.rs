//! PHY-22: the raw-editor syntax check passes every ASCII OpenFOAM dictionary in the repo's
//! golden fixtures (written by the real OpenFOAM v2406 / 11 or by this app's own writers).

fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

#[test]
fn test_phy22_every_ascii_golden_dictionary_passes_the_syntax_check() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../meshing/tests/golden");
    let mut files = Vec::new();
    walk(&root, &mut files);
    let mut checked = 0;
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue; // binary
        };
        if !text.contains("FoamFile") || text.contains("format      binary") {
            continue;
        }
        if let Err(e) = case_writer::dict_syntax::check(&text) {
            panic!("{}: {e}", file.display());
        }
        checked += 1;
    }
    assert!(checked >= 10, "only {checked} files checked");
}
