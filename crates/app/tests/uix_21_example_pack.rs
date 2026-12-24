//! UIX-21: every example of the pack is a project ORION reads, with its case where the
//! application looks for it.

use app::project::{case_dir, Project};
use std::path::Path;

#[test]
fn test_uix_21_every_example_is_a_project_orion_opens() {
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/pack");
    let mut projects = 0;
    for entry in std::fs::read_dir(pack).unwrap() {
        let dir = entry.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(dir.join(format!("{name}.orion.json"))).unwrap();
        let project: Project = serde_json::from_str(&text).unwrap();
        assert_eq!(project.name, name);
        assert!(
            case_dir(&dir, &project.name)
                .join("system/controlDict")
                .is_file(),
            "{name} has no case where ORION looks for it"
        );
        projects += 1;
    }
    assert_eq!(projects, 28);
}
