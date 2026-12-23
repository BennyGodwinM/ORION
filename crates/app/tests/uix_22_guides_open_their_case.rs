//! UIX-22.3: every example guide opens its example case in the application. A guide's first
//! step is File > Import OpenFOAM Case… on the example's `<id>.case` folder; this test runs that
//! import (the same function the menu item calls) on every example of the pack and reads the
//! project it writes the way File > Open does.

use app::project_state::ProjectState;
use std::path::Path;

#[test]
fn test_uix_22_every_guide_opens_its_example_case_in_orion() {
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/pack");
    let guides = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/user-guide/src/39-example-guides.md"),
    )
    .unwrap();
    let into = tempfile::tempdir().unwrap();
    let mut opened = 0;
    let mut dirs: Vec<_> = std::fs::read_dir(&pack)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    for dir in dirs {
        let id = dir.file_name().unwrap().to_string_lossy().into_owned();
        let step = format!(
            "1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder `{id}/{id}.case`."
        );
        assert!(
            guides.contains(&step),
            "{id}: its guide does not start with the import step"
        );
        let report = app::case_import::import_case(
            &dir.join(format!("{id}.case")),
            into.path(),
            &id,
            ProjectState::default(),
        )
        .unwrap_or_else(|e| panic!("{id}: import refused: {e}"));
        assert!(report.settings.found, "{id}: settings not found");
        let (state, _) =
            project_store::autosave::load_stamped::<ProjectState>(&report.project_file)
                .unwrap_or_else(|e| panic!("{id}: the imported project does not open: {e}"));
        let _ = state;
        opened += 1;
    }
    assert_eq!(opened, 28);
}
