//! PRJ-04: a parameter study of 5 angles of attack makes 5 cases with correct boundary
//! conditions, confirmed by a file comparison. The base case is a real case written by
//! `case_writer::dict_writer::write_case` (a steady incompressible RANS case, 20 m/s, with
//! force monitoring on). The study is planned, copied and finished by the same `study_run`
//! functions the GUI's Run study uses. Then, for each case:
//!
//! - the freestream velocity in `0/U` (internal field, inlet, freestream patch) is
//!   20 * (cos a, 0, sin a), computed here by hand;
//! - the `forceCoeffs` axes in `system/controlDict` are drag (cos a, 0, sin a), lift
//!   (-sin a, 0, cos a) and pitch (0, 1, 0);
//! - a file-by-file comparison with the base case finds every other file byte-identical, and in
//!   those two files only the lines naming those vectors differ (and only in the vectors).
//!
//! No OpenFOAM is needed: the check is about the files ORION writes.

use app::study_run::{
    copy_items, finish_cases, make_case_dirs, parameter_blocker, plan, FinishCase, CASE_RECORD,
};
use case_writer::units::LengthUnit;
use case_writer::wizard_state::{MeshPatch, PatchRole, SolverFamily, WizardState};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use study::{Factor, Parameter, ParameterKind, ParameterSet, StudyMatrix};

const SPEED: f64 = 20.0;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("orion-prj04-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A real ORION-written base case: 20 m/s along x, force monitoring on.
fn written_base_case(dir: &Path) {
    std::fs::create_dir_all(dir.join("system")).unwrap();
    std::fs::write(
        dir.join("system/controlDict"),
        "startFrom       latestTime;\nstopAt          endTime;\nendTime         1000;\n",
    )
    .unwrap();
    let mut state = WizardState {
        solver_family: Some(SolverFamily::SteadyIncompressibleRans),
        inlet_velocity_text: SPEED.to_string(),
        turbulence_intensity_text: "5".to_string(),
        turbulence_length_scale_text: "0.01".to_string(),
        kinematic_viscosity_text: "1.5e-5".to_string(),
        reference_length_text: "0.5".to_string(),
        reference_area_text: "0.25".to_string(),
        force_monitoring: true,
        moment_centre_text: ["0".into(), "0".into(), "0".into()],
        freestream_density_text: "1.225".to_string(),
        drag_direction_text: "(1, 0, 0)".to_string(),
        lift_direction_text: "(0, 0, 1)".to_string(),
        reference_lengths_in_project_unit: true,
        ..WizardState::default()
    };
    let mesh = [
        ("inlet", "patch", Some(PatchRole::Inlet)),
        ("outlet", "patch", Some(PatchRole::Outlet)),
        ("walls", "wall", Some(PatchRole::Wall)),
        ("domain", "patch", Some(PatchRole::Freestream)),
        ("frontAndBack", "empty", None),
    ];
    let patches: Vec<MeshPatch> = mesh
        .iter()
        .map(|(name, t, _)| MeshPatch {
            name: name.to_string(),
            patch_type: Some(t.to_string()),
        })
        .collect();
    state.seed_patch_roles(&patches);
    for (assignment, (_, _, role)) in state.patch_roles.iter_mut().zip(mesh) {
        assignment.role = role;
    }
    case_writer::dict_writer::write_case(dir, &state, Some(LengthUnit::Metre))
        .expect("the base case writes");
}

fn copy_tree(from: &Path, to: &Path) {
    if from.is_dir() {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap().flatten() {
            copy_tree(&e.path(), &to.join(e.file_name()));
        }
    } else {
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(from, to).unwrap();
    }
}

/// Every file under `dir` (relative path -> bytes).
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let path = e.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).unwrap();
                out.insert(
                    rel.to_string_lossy().replace('\\', "/"),
                    std::fs::read(&path).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

/// A line split into its text with each `(x y z)` group removed, and the groups' numbers.
fn split_vectors(line: &str) -> (String, Vec<[f64; 3]>) {
    let mut text = String::new();
    let mut vectors = Vec::new();
    let mut rest = line;
    while let Some(open) = rest.find('(') {
        let Some(close) = rest[open..].find(')') else {
            break;
        };
        let numbers: Vec<f64> = rest[open + 1..open + close]
            .split([' ', ','])
            .filter(|t| !t.is_empty())
            .filter_map(|t| t.parse().ok())
            .collect();
        if numbers.len() == 3 {
            vectors.push([numbers[0], numbers[1], numbers[2]]);
            text.push_str(&rest[..open]);
            text.push('#');
        } else {
            text.push_str(&rest[..open + close + 1]);
        }
        rest = &rest[open + close + 1..];
    }
    text.push_str(rest);
    // Spacing of the entry is not content.
    (
        text.split_whitespace().collect::<Vec<_>>().join(" "),
        vectors,
    )
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
}

/// The lines of `base` and `case` that differ: `(line number, base line, case line)`. The
/// files must have the same number of lines.
fn changed_lines(base: &[u8], case: &[u8]) -> Vec<(usize, String, String)> {
    let (base, case) = (String::from_utf8_lossy(base), String::from_utf8_lossy(case));
    let (b, c): (Vec<&str>, Vec<&str>) = (base.lines().collect(), case.lines().collect());
    assert_eq!(b.len(), c.len(), "the line count changed");
    b.iter()
        .zip(&c)
        .enumerate()
        .filter(|(_, (x, y))| x != y)
        .map(|(i, (x, y))| (i + 1, x.to_string(), y.to_string()))
        .collect()
}

#[test]
fn test_prj_04_five_angles_of_attack_make_five_cases_with_the_right_boundary_conditions() {
    let root = temp("alpha");
    let base = root.join("case");
    written_base_case(&base);
    let base_files = files(&base);
    let base_u = String::from_utf8(base_files["0/U"].clone()).unwrap();
    assert!(base_u.contains("uniform (20 0 0)"), "{base_u}");

    // The study: one parameter, a list of 5 values.
    let alphas = [0.0, 2.0, 4.0, 6.0, 8.0];
    let mut set = ParameterSet::default();
    set.add(Parameter::new("alpha", ParameterKind::Alpha, 0.0))
        .unwrap();
    let matrix = StudyMatrix::FullFactorial {
        factors: vec![Factor::new("alpha", &alphas)],
    };
    let cases = matrix.cases(&set).unwrap();
    assert_eq!(cases.len(), 5, "one case for each value");
    assert_eq!(parameter_blocker(&set, &cases), None);
    let study_dir = root.join("p.study");
    let planned = plan(&study_dir, &set, &cases).unwrap();
    assert_eq!(planned.len(), 5);
    make_case_dirs(&planned).unwrap();
    for item in copy_items(&base, &planned, None) {
        copy_tree(&item.from, &item.to);
    }
    let finish: Vec<FinishCase> = planned
        .iter()
        .map(|p| {
            (
                p.dir.clone(),
                p.combination.clone(),
                p.record.clone(),
                p.deflections.clone(),
            )
        })
        .collect();
    finish_cases(&finish, None).unwrap();

    let folders: std::collections::BTreeSet<&str> =
        planned.iter().map(|p| p.folder.as_str()).collect();
    assert_eq!(folders.len(), 5, "five different case folders");

    for (p, alpha) in planned.iter().zip(alphas) {
        let name = &p.folder;
        let (sin, cos) = alpha.to_radians().sin_cos();
        let (flow, drag, lift, pitch) = (
            [SPEED * cos, 0.0, SPEED * sin],
            [cos, 0.0, sin],
            [-sin, 0.0, cos],
            [0.0, 1.0, 0.0],
        );
        let case_files = files(&p.dir);

        // Same set of files, plus the study's own record.
        let mut expected: Vec<&String> = base_files.keys().collect();
        let record_name = CASE_RECORD.to_string();
        expected.push(&record_name);
        expected.sort();
        assert_eq!(case_files.keys().collect::<Vec<_>>(), expected, "{name}");

        // Every file but 0/U and system/controlDict is byte-identical to the base case's.
        for (file, bytes) in &base_files {
            if file != "0/U" && file != "system/controlDict" {
                assert_eq!(&case_files[file], bytes, "{name}: {file} differs");
            }
        }

        // 0/U: the lines that differ are exactly the lines holding the base freestream vector,
        // they differ only in the vector, and it is U * (cos a, 0, sin a).
        let u = changed_lines(&base_files["0/U"], &case_files["0/U"]);
        let freestream_lines = base_u
            .lines()
            .filter(|l| {
                split_vectors(l)
                    .1
                    .iter()
                    .any(|v| close(*v, [SPEED, 0.0, 0.0]))
            })
            .count();
        assert!(freestream_lines >= 3, "internal field, inlet, freestream");
        if alpha == 0.0 {
            assert!(u.is_empty(), "{name}: alpha 0 leaves 0/U as it is: {u:?}");
        } else {
            assert_eq!(u.len(), freestream_lines, "{name}: {u:?}");
        }
        for line in String::from_utf8_lossy(&case_files["0/U"]).lines() {
            for v in split_vectors(line).1 {
                // Every vector is the hand-computed flow or one the base case had (zeros).
                assert!(
                    close(v, flow) || close(v, [0.0, 0.0, 0.0]),
                    "{name}: unexpected vector {v:?} in `{line}`"
                );
            }
        }
        for (n, was, now) in &u {
            let ((was_text, was_v), (now_text, now_v)) = (split_vectors(was), split_vectors(now));
            assert_eq!(
                was_text, now_text,
                "{name}: 0/U line {n} changed beyond its vector"
            );
            assert!(close(was_v[0], [SPEED, 0.0, 0.0]));
            assert!(
                close(now_v[0], flow),
                "{name}: 0/U line {n}: {now_v:?} != {flow:?}"
            );
        }

        // system/controlDict: only the forceCoeffs axes lines (and magUInf, unchanged in value).
        let control = changed_lines(
            &base_files["system/controlDict"],
            &case_files["system/controlDict"],
        );
        let mut seen = Vec::new();
        for (n, was, now) in &control {
            let key = now.split_whitespace().next().unwrap().to_string();
            let ((was_text, _), (now_text, now_v)) = (split_vectors(was), split_vectors(now));
            match key.as_str() {
                "liftDir" | "dragDir" | "pitchAxis" => {
                    assert_eq!(was_text, now_text, "{name}: controlDict line {n}");
                    let want = match key.as_str() {
                        "liftDir" => lift,
                        "dragDir" => drag,
                        _ => pitch,
                    };
                    assert!(close(now_v[0], want), "{name}: {key} {now_v:?} != {want:?}");
                }
                "magUInf" => {
                    let number = |l: &str| -> f64 {
                        l.split_whitespace()
                            .nth(1)
                            .unwrap()
                            .trim_end_matches(';')
                            .parse()
                            .unwrap()
                    };
                    assert_eq!(number(was), number(now), "{name}: the speed is unchanged");
                }
                other => panic!("{name}: controlDict line {n} ({other}) changed: {now}"),
            }
            seen.push(key);
        }
        // The values the case holds are right whether or not the lines changed (alpha 0).
        let text = String::from_utf8_lossy(&case_files["system/controlDict"]).to_string();
        for (key, want) in [("liftDir", lift), ("dragDir", drag), ("pitchAxis", pitch)] {
            let line = text
                .lines()
                .find(|l| l.trim_start().starts_with(key))
                .unwrap_or_else(|| panic!("{name}: no {key}"));
            assert!(close(split_vectors(line).1[0], want), "{name}: {line}");
        }
        if alpha != 0.0 {
            assert!(seen.contains(&"liftDir".to_string()) && seen.contains(&"dragDir".to_string()));
        }

        // The record names the case's angle.
        let record: serde_json::Value = serde_json::from_slice(&case_files[CASE_RECORD]).unwrap();
        assert_eq!(record["parameters"]["alpha"], alpha, "{name}");
    }

    // The base case itself is untouched.
    assert_eq!(files(&base), base_files);
}
