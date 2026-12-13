//! Reads the OpenFOAM mesh list files (`points`, `faces`, `owner`, `neighbour`, and the
//! `sets/*` ORION highlights failed cells from) in either `format ascii;` or
//! `format binary;` (issue #112). The format-aware readers live in
//! `post_processing::foam_files`, because the meshing crate depends on the post-processing crate
//! and both read the same mesh files (issue #153: Post-Processing reads binary cases too);
//! they are re-exported here so `meshing::foam_files` keeps its API.
//!
//! The `sets/*` files are the exception: real OpenFOAM v2406 and OpenFOAM 11 write them as ascii
//! lists even under `writeFormat binary`, so `read_set` reads them as text whatever the header
//! says, and a file that is not text, or has no header, is named.

use crate::quality_parser;
use std::path::Path;

pub use post_processing::foam_files::{
    case_relative, read_faces, read_labels, read_points, FileError,
};

/// Issue #151: reads a case text file, and on failure names it relative to the case (never an
/// absolute path), gives the cause and the next action.
pub fn read_case_text(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| read_error(path, &e))
}

/// The case-relative, actionable message for a case file that could not be read.
pub fn read_error(path: &Path, cause: &std::io::Error) -> String {
    format!(
        "{}: could not be read ({cause}). Check that the file exists in the project's case \
         folder and is not open in another program, then run the mesh step again.",
        case_relative(path)
    )
}

/// A `cellSet` / `faceSet` under `constant/polyMesh/sets/`.
pub fn read_set(path: &Path) -> Result<Vec<usize>, FileError> {
    let text = post_processing::foam_files::read_checked_text(path)?;
    quality_parser::parse_label_list(&text).map_err(|problem| problem.for_file(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-meshing-sets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn header(arch: Option<&str>) -> Vec<u8> {
        let arch = arch.map_or(String::new(), |a| format!("    arch        \"{a}\";\n"));
        format!(
            "FoamFile\n{{\n    version     2.0;\n    format      binary;\n{arch}    class       \
             faceSet;\n    object      x;\n}}\n// * * * * * //\n\n"
        )
        .into_bytes()
    }

    /// Issue #151: an unreadable case file is named relative to the case, with the cause and
    /// the next action, and never with the absolute path.
    #[test]
    fn test_issue_151_unreadable_case_file_error_is_case_relative() {
        let case = std::env::temp_dir().join(format!("orion-151-{}", std::process::id()));
        let path = case.join("constant").join("polyMesh").join("boundary");
        let err = read_case_text(&path).unwrap_err();
        assert!(
            err.starts_with("constant/polyMesh/boundary: could not be read ("),
            "{err}"
        );
        assert!(err.contains("then run the mesh step again"), "{err}");
        assert!(!err.contains(case.to_str().unwrap()), "{err}");
    }

    /// Issue #112: a set file under a binary case is an ascii list (as real v2406 and OpenFOAM
    /// 11 write it) whatever its header says, in both layouts, and a set that is not text, or
    /// has no header, is named.
    #[test]
    fn test_issue_112_sets_are_ascii_lists_under_a_binary_header() {
        let mut bytes = header(Some("LSB;label=32;scalar=64"));
        bytes.extend(b"3\n(\n4\n5\n6\n)\n");
        assert_eq!(read_set(&file("set", &bytes)).unwrap(), vec![4, 5, 6]);
        let mut bytes = header(None);
        bytes.extend(b"2\n(\n10 \n11 \n)\n");
        assert_eq!(read_set(&file("set-of11", &bytes)).unwrap(), vec![10, 11]);

        let mut bytes = header(None);
        bytes.extend([0xff, 0xfe, 0x00]);
        let err = read_set(&file("set-garbled", &bytes)).unwrap_err();
        assert!(err.to_string().contains("not readable text"), "{err}");

        let err = read_set(&file("set-headerless", b"1\n(\n4\n)\n")).unwrap_err();
        assert!(err.to_string().contains("no FoamFile header"), "{err}");
        assert_eq!(err.file, "set-headerless");
    }
}
