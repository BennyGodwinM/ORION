//! GEO-02 against the real OpenCASCADE helper (`cargo test -p step-import --features occt`).
//!
//! The reference assembly is written by OpenCASCADE itself in each schema (AP203, AP214,
//! AP242): two placed instances of a 100 x 50 x 20 mm box, a cylinder (r 10 mm, h 40 mm) and a
//! sphere (r 25 mm). Its face count is OpenCASCADE's count of the source shapes before they
//! were written. The deviation check is independent of OpenCASCADE: it measures the imported
//! triangles against the exact sphere and cylinder in Rust.
#![cfg(feature = "occt")]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

use step_import::{StepImportError, StepReport, StepSchema};

const HELPER: &str = env!("CARGO_BIN_EXE_orion-step");
const SPHERE_CENTRE: [f64; 3] = [-100.0, 0.0, 0.0];
const SPHERE_R: f64 = 25.0;
const CYL_AXIS: [f64; 2] = [200.0, 0.0];
const CYL_R: f64 = 10.0;
const CYL_H: f64 = 40.0;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orion-step-tests-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

/// Writes the reference assembly; returns OpenCASCADE's face count of the source shapes.
fn write_reference(path: &Path, schema: &str, unit: &str) -> u32 {
    let out = Command::new(HELPER)
        .arg("write-reference")
        .arg(path)
        .args(["--schema", schema, "--unit", unit])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "write-reference failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    v["faces"].as_u64().unwrap() as u32
}

fn import(path: &Path, tolerance_mm: f64) -> (StepReport, geometry::mesh::TriangleMesh) {
    let stl = path.with_extension("stl");
    let report = step_import::run(
        Path::new(HELPER),
        &step_import::Request {
            input: path,
            output_stl: &stl,
            tolerance_mm,
            angle_deg: step_import::DEFAULT_ANGLE_DEG,
        },
        &AtomicBool::new(false),
    )
    .unwrap();
    let mesh = geometry::stl::parse(&stl).unwrap();
    (report, mesh)
}

fn sub(a: [f32; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] as f64 - b[0], a[1] as f64 - b[1], a[2] as f64 - b[2]]
}

fn len(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// The largest distance, over the vertices, centroids and edge midpoints of every triangle on
/// the sphere and on the cylinder's side, from the exact surface. Computed in Rust from the
/// analytic shapes, not by OpenCASCADE.
fn analytic_deviation(mesh: &geometry::mesh::TriangleMesh) -> (f64, usize) {
    let mut worst: f64 = 0.0;
    let mut checked = 0;
    for tri in &mesh.triangles {
        let p = tri.map(|i| mesh.vertices[i as usize]);
        let mid = |a: [f32; 3], b: [f32; 3]| {
            [
                (a[0] + b[0]) / 2.0,
                (a[1] + b[1]) / 2.0,
                (a[2] + b[2]) / 2.0,
            ]
        };
        let centroid = [
            (p[0][0] + p[1][0] + p[2][0]) / 3.0,
            (p[0][1] + p[1][1] + p[2][1]) / 3.0,
            (p[0][2] + p[1][2] + p[2][2]) / 3.0,
        ];
        let samples = [
            p[0],
            p[1],
            p[2],
            centroid,
            mid(p[0], p[1]),
            mid(p[1], p[2]),
            mid(p[2], p[0]),
        ];
        if p.iter().all(|v| v[0] < -60.0) {
            // On the sphere.
            for s in samples {
                worst = worst.max((len(sub(s, SPHERE_CENTRE)) - SPHERE_R).abs());
            }
            checked += 1;
        } else if p.iter().all(|v| v[0] > 180.0) {
            // On the cylinder; the flat caps (all three corners at z = 0 or z = h) are exact.
            let cap = p.iter().all(|v| v[2].abs() < 1e-4)
                || p.iter().all(|v| (v[2] as f64 - CYL_H).abs() < 1e-4);
            if cap {
                continue;
            }
            for s in samples {
                let r = ((s[0] as f64 - CYL_AXIS[0]).powi(2) + (s[1] as f64 - CYL_AXIS[1]).powi(2))
                    .sqrt();
                worst = worst.max((r - CYL_R).abs());
            }
            checked += 1;
        }
    }
    (worst, checked)
}

#[test]
fn test_geo_02_reference_assembly_imports_in_ap203_ap214_and_ap242() {
    for (schema, expected) in [
        ("AP203", StepSchema::Ap203),
        ("AP214", StepSchema::Ap214),
        ("AP242", StepSchema::Ap242),
    ] {
        let path = scratch(&format!("assembly-{schema}.step"));
        let source_faces = write_reference(&path, schema, "MM");
        // 2 boxes x 6 faces + cylinder 3 + sphere 1.
        assert_eq!(source_faces, 16, "{schema}");
        let header = step_import::read_header(&path).unwrap();
        assert_eq!(header.schema, Some(expected), "{schema}");

        let tolerance = 0.1;
        let (report, mesh) = import(&path, tolerance);
        // GEO-02 pass criterion: the face count equals the count in the CAD source.
        assert_eq!(report.faces, source_faces, "{schema}: {report:?}");
        assert_eq!(report.solids, 4, "{schema}");
        assert_eq!(report.untessellated_faces, 0, "{schema}");
        // The two box instances share one definition in the file: 6 + 3 + 1 entities.
        assert_eq!(header.advanced_faces, 10, "{schema}");
        // GEO-02 pass criterion: the deviation is less than the set tolerance, both as the
        // helper measures it and against the exact shapes.
        assert!(report.within_tolerance(), "{schema}: {report:?}");
        assert!(report.sampled_points > 0);
        let (deviation, checked) = analytic_deviation(&mesh);
        assert!(checked > 50, "{schema}: only {checked} curved triangles");
        assert!(
            deviation < tolerance,
            "{schema}: analytic deviation {deviation} mm is not below {tolerance} mm"
        );
        assert_eq!(report.triangles as usize, mesh.triangles.len());
    }
}

#[test]
fn test_geo_02_the_user_tolerance_controls_the_deviation() {
    let path = scratch("tolerance.step");
    write_reference(&path, "AP214", "MM");
    let mut last_triangles = 0;
    for tolerance in [1.0, 0.1, 0.01] {
        let (report, mesh) = import(&path, tolerance);
        let (deviation, _) = analytic_deviation(&mesh);
        assert!(
            deviation < tolerance,
            "tolerance {tolerance} mm: analytic deviation {deviation} mm"
        );
        assert!(report.max_deviation_mm <= tolerance, "{report:?}");
        assert!(
            mesh.triangles.len() > last_triangles,
            "a smaller tolerance makes more triangles"
        );
        last_triangles = mesh.triangles.len();
    }
}

#[test]
fn test_geo_02_the_file_unit_is_converted_to_millimetres() {
    for unit in ["M", "INCH"] {
        let path = scratch(&format!("unit-{unit}.step"));
        write_reference(&path, "AP242", unit);
        let (report, mesh) = import(&path, 0.1);
        assert!(
            report
                .file_unit
                .as_deref()
                .is_some_and(|u| u.to_ascii_uppercase().contains(unit)),
            "{unit}: {report:?}"
        );
        // Sphere from x = -125 mm to the cylinder's far side at x = 210 mm, whatever the unit
        // the file was written in.
        let bb = mesh.bounding_box();
        assert!((bb.min[0] - -125.0).abs() < 0.2, "{unit}: {bb:?}");
        assert!((bb.max[0] - 210.0).abs() < 0.2, "{unit}: {bb:?}");
    }
}

#[test]
fn test_geo_02_the_imported_surface_is_closed() {
    let path = scratch("closed.step");
    write_reference(&path, "AP214", "MM");
    let (_, mesh) = import(&path, 0.1);
    let report = geometry::watertight::watertight_report(&mesh);
    assert_eq!(report.open_edge_loops, 0, "{report:?}");
}

#[test]
fn test_geo_02_a_broken_step_file_fails_with_the_kernel_reason() {
    let path = scratch("broken.step");
    std::fs::write(
        &path,
        "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\nDATA;\n\
         #1 = CARTESIAN_POINT('',(0.,0.,0.));\nENDSEC;\nEND-ISO-10303-21;\n",
    )
    .unwrap();
    let err = step_import::run(
        Path::new(HELPER),
        &step_import::Request {
            input: &path,
            output_stl: &path.with_extension("stl"),
            tolerance_mm: 0.1,
            angle_deg: 20.0,
        },
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert!(matches!(err, StepImportError::Kernel(_)), "{err:?}");

    let not_step = scratch("not-step.step");
    std::fs::write(&not_step, "solid x\nendsolid x\n").unwrap();
    let out = Command::new(HELPER)
        .arg("tessellate")
        .arg(&not_step)
        .args(["--tolerance-mm", "0.1", "--out"])
        .arg(not_step.with_extension("stl"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("Error: the file is not STEP"));
}

#[test]
fn test_geo_02_a_tolerance_too_fine_for_the_part_is_refused_with_a_usable_value() {
    let path = scratch("too-fine.step");
    write_reference(&path, "AP214", "MM");
    let err = step_import::run(
        Path::new(HELPER),
        &step_import::Request {
            input: &path,
            output_stl: &path.with_extension("stl"),
            tolerance_mm: 0.0005,
            angle_deg: 20.0,
        },
        &AtomicBool::new(false),
    )
    .unwrap_err();
    let StepImportError::Kernel(text) = err else {
        panic!("{err:?}")
    };
    assert!(text.contains("too fine"), "{text}");
    assert!(text.contains("mm or more"), "{text}");
}

#[test]
fn test_geo_02_cancel_stops_the_helper() {
    let path = scratch("cancel.step");
    write_reference(&path, "AP214", "MM");
    let start = std::time::Instant::now();
    let err = step_import::run(
        Path::new(HELPER),
        &step_import::Request {
            input: &path,
            output_stl: &path.with_extension("stl"),
            tolerance_mm: 0.0001,
            angle_deg: 1.0,
        },
        &AtomicBool::new(true),
    )
    .unwrap_err();
    assert_eq!(err, StepImportError::Cancelled);
    assert!(start.elapsed() < std::time::Duration::from_secs(2));
}

#[test]
fn test_geo_02_helper_reports_version_and_refuses_bad_arguments() {
    let out = Command::new(HELPER).arg("--version").output().unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        format!("orion-step v{}", env!("CARGO_PKG_VERSION"))
    );
    let bad = Command::new(HELPER)
        .args([
            "tessellate",
            "a.step",
            "--tolerance-mm",
            "-1",
            "--out",
            "a.stl",
        ])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2));
}

/// GEO-03: an IGES file written by OpenCASCADE (two 100 x 50 x 20 mm boxes, the second moved
/// 120 mm along y) loads through the helper and its bounding box is correct within 0.001 %.
#[test]
fn test_geo_03_iges_reference_loads_with_exact_bounding_box() {
    for ext in ["igs", "iges"] {
        let path = scratch(&format!("boxes.{ext}"));
        let source_faces = write_reference(&path, "IGES", "MM");
        assert_eq!(source_faces, 12);
        step_import::read_iges_header(&path).unwrap();
        let (report, mesh) = import(&path, 0.1);
        assert_eq!(report.faces, 12, "{ext}");
        assert_eq!(report.untessellated_faces, 0);
        assert!(!mesh.triangles.is_empty());
        let b = mesh.bounding_box();
        let (min, max) = ([0.0_f64, 0.0, 0.0], [100.0_f64, 170.0, 20.0]);
        for a in 0..3 {
            let size = max[a] - min[a];
            let tol = size * 1.0e-5; // 0.001 %
            assert!(
                (b.min[a] as f64 - min[a]).abs() <= tol,
                "{ext} min axis {a}: {b:?}"
            );
            assert!(
                (b.max[a] as f64 - max[a]).abs() <= tol,
                "{ext} max axis {a}: {b:?}"
            );
        }
    }
}

/// GEO-03: a file that is not IGES is refused with a named problem and fix, and a STEP file
/// given the IGES extension does not crash the helper.
#[test]
fn test_geo_03_non_iges_file_is_refused_cleanly() {
    let path = scratch("fake.igs");
    std::fs::write(&path, "this is not an IGES file\n").unwrap();
    let stl = path.with_extension("stl");
    let err = step_import::run(
        Path::new(HELPER),
        &step_import::Request {
            input: &path,
            output_stl: &stl,
            tolerance_mm: 0.1,
            angle_deg: step_import::DEFAULT_ANGLE_DEG,
        },
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert!(matches!(err, StepImportError::Kernel(_)), "{err:?}");
    assert!(err.to_string().contains("IGES"), "{err}");
    assert!(!err.next_action().is_empty());
}
