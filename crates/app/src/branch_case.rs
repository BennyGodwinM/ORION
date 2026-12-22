//! PRJ-03: copy a case and branch a case. A copy hard-links the mesh (see
//! `project_store::case_copy`, which also states the rule that any in-place write to a shared
//! mesh must call `break_mesh_links` first). A branch is a copy with exactly one changed
//! parameter, applied with the sweep's own rewriting (`run_control::sweep::apply_combination`),
//! written to a new case folder, with a record (`branch_case.json`) of the parent case's folder
//! name and the change.

use project_store::case_copy::{self, CopyReport};
use std::path::Path;

/// The record each branch keeps in its folder.
pub const BRANCH_RECORD: &str = "branch_case.json";

/// What a branch made.
#[derive(Debug)]
pub struct BranchReport {
    pub copy: CopyReport,
    /// The sweep parameter that was changed (`inlet_speed`, `alpha_deg`, …).
    pub parameter: String,
    pub value: f64,
}

impl BranchReport {
    /// The one-line, parseable result for stdout.
    pub fn summary(&self, name: &str) -> String {
        format!(
            "branched case {name}: {}={} mesh={} linked_files={} copied_files={}",
            self.parameter,
            self.value,
            self.copy.mesh_method().replace(' ', "_"),
            self.copy.linked_files,
            self.copy.copied_files
        )
    }
}

/// The sweep parameter a `--set` name stands for: `speed` is `inlet_speed`, `alpha` and `beta`
/// are `alpha_deg` and `beta_deg`; the sweep's own names are accepted as they are.
pub fn parameter_name(name: &str) -> String {
    match name.trim() {
        "speed" | "velocity" | "inlet_velocity" => "inlet_speed",
        "alpha" => "alpha_deg",
        "beta" => "beta_deg",
        other => other,
    }
    .to_string()
}

/// Parses `name=value` (e.g. `speed=40`) into the sweep parameter and its value.
pub fn parse_change(text: &str) -> Result<(String, f64), String> {
    let usage = "Give the change as name=value, for example --set speed=40 (names: speed, alpha, \
                 beta, end_time, delta_t, write_interval, kinematic_viscosity).";
    let (name, value) = text
        .split_once('=')
        .ok_or_else(|| format!("'{text}' is not name=value. {usage}"))?;
    let value: f64 = value
        .trim()
        .parse()
        .ok()
        .filter(|v: &f64| v.is_finite())
        .ok_or_else(|| format!("'{}' is not a number. {usage}", value.trim()))?;
    let name = parameter_name(name);
    if name.is_empty() {
        return Err(format!("the parameter name is empty. {usage}"));
    }
    Ok((name, value))
}

/// Copies `case` to the new folder `out` (hard-linking the mesh) and changes one parameter in
/// the copy. Nothing is left at `out` when it fails. The error names the problem and the next
/// action, and no path.
pub fn branch_case(case: &Path, out: &Path, change: &str) -> Result<BranchReport, String> {
    let (parameter, value) = parse_change(change)?;
    if !case.join("system/controlDict").is_file() {
        return Err(
            "the case folder has no system/controlDict, so it is not a case. Choose a case \
             written by Case Setup."
                .to_string(),
        );
    }
    let mut combination = toml::Table::new();
    combination.insert(parameter.clone(), toml::Value::Float(value));
    let existed = out.exists();
    let copy = case_copy::copy_case(case, out).map_err(|e| {
        format!(
            "the case could not be copied ({e}). Choose a new or empty --out folder on a disk \
             with room for the case, then try again."
        )
    })?;
    let finish = || -> Result<(), String> {
        run_control::sweep::apply_combination(out, &combination).map_err(|e| e.0)?;
        let record = serde_json::json!({
            "parent_case": case.file_name().map(|n| n.to_string_lossy().into_owned()),
            "change": { "parameter": &parameter, "value": value },
            "mesh": { "method": copy.mesh_method(), "hard_linked": copy.mesh_hard_linked() },
            "orion_version": env!("CARGO_PKG_VERSION"),
            "created_unix": std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
        });
        std::fs::write(out.join(BRANCH_RECORD), format!("{record:#}\n")).map_err(|e| {
            format!("the branch record could not be written ({e}). Check the folder is writable.")
        })
    };
    if let Err(problem) = finish() {
        if existed {
            let _ = std::fs::read_dir(out).map(|d| {
                d.flatten().for_each(|e| {
                    let p = e.path();
                    let _ = if p.is_dir() {
                        std::fs::remove_dir_all(p)
                    } else {
                        std::fs::remove_file(p)
                    };
                })
            });
        } else {
            let _ = std::fs::remove_dir_all(out);
        }
        return Err(problem);
    }
    Ok(BranchReport {
        copy,
        parameter,
        value,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn make_case(dir: &Path, mesh_bytes: usize) {
        for d in ["0", "constant/polyMesh", "system"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(
            dir.join("0/U"),
            "FoamFile\n{\n    class volVectorField;\n    object U;\n}\ninternalField   uniform (10 0 0);\nboundaryField\n{\n    inlet\n    {\n        type fixedValue;\n        value uniform (10 0 0);\n    }\n}\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("system/controlDict"),
            "FoamFile\n{\n    object controlDict;\n}\nendTime 100;\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("constant/polyMesh/boundary"),
            "FoamFile\n{\n    class polyBoundaryMesh;\n}\n0();\n",
        )
        .unwrap();
        std::fs::write(dir.join("constant/polyMesh/points"), vec![b'0'; mesh_bytes]).unwrap();
    }

    #[test]
    fn test_parse_change() {
        assert_eq!(
            parse_change("speed=40").unwrap(),
            ("inlet_speed".into(), 40.0)
        );
        assert_eq!(
            parse_change("alpha = 2.5").unwrap(),
            ("alpha_deg".into(), 2.5)
        );
        assert!(parse_change("speed").unwrap_err().contains("name=value"));
        assert!(parse_change("speed=fast")
            .unwrap_err()
            .contains("not a number"));
    }

    #[test]
    fn test_prj_03_branch_changes_only_the_branch_and_shares_the_mesh() {
        let root = std::env::temp_dir().join(format!("orion-branch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (base, out) = (root.join("base"), root.join("faster"));
        make_case(&base, 4096);
        let report = branch_case(&base, &out, "speed=40").unwrap();
        assert!(report.summary("faster").contains("inlet_speed=40"));
        let u = std::fs::read_to_string(out.join("0/U")).unwrap();
        assert!(u.contains("uniform (40 0 0)"), "{u}");
        assert!(std::fs::read_to_string(base.join("0/U"))
            .unwrap()
            .contains("(10 0 0)"));
        let record: serde_json::Value =
            serde_json::from_slice(&std::fs::read(out.join(BRANCH_RECORD)).unwrap()).unwrap();
        assert_eq!(record["parent_case"], "base");
        assert_eq!(record["change"]["parameter"], "inlet_speed");
        #[cfg(unix)]
        {
            assert!(report.copy.mesh_hard_linked());
            assert_eq!(
                case_copy::link_count(&out.join("constant/polyMesh/points")),
                Some(2)
            );
        }
        assert!(!base.join(BRANCH_RECORD).exists());
        // A bad change leaves nothing behind.
        let bad = root.join("bad");
        assert!(branch_case(&base, &bad, "speed=-3").is_err());
        assert!(!bad.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// PRJ-03 pass criterion: a 2 GB case branched with a changed inlet velocity in under 10 s.
    /// Run with `cargo test -p app --release branch_case::tests::prj_03_2gb -- --ignored
    /// --nocapture`.
    #[test]
    #[ignore = "writes a 2 GB case; run on demand"]
    fn prj_03_2gb_case_branches_in_under_10_seconds() {
        let root = std::env::temp_dir().join(format!("orion-branch-2gb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (base, out) = (root.join("base"), root.join("faster"));
        make_case(&base, 0);
        // Four mesh files of 512 MiB: a real polyMesh is points/faces/owner/neighbour.
        let chunk = vec![b'1'; 1 << 20];
        for name in ["points", "faces", "owner", "neighbour"] {
            let mut f = std::fs::File::create(base.join("constant/polyMesh").join(name)).unwrap();
            for _ in 0..512 {
                std::io::Write::write_all(&mut f, &chunk).unwrap();
            }
        }
        let started = std::time::Instant::now();
        let report = branch_case(&base, &out, "speed=40").unwrap();
        let took = started.elapsed();
        eprintln!(
            "PRJ-03: 2 GB case branched in {took:?} ({})",
            report.copy.mesh_method()
        );
        let _ = std::fs::remove_dir_all(&root);
        assert!(took < std::time::Duration::from_secs(10), "took {took:?}");
        assert!(report.copy.mesh_hard_linked());
    }
}
