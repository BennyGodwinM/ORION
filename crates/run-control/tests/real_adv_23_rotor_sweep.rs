//! ADV-23 on the real solver: the MRF stirred vessel of OpenFOAM v2406's tutorials
//! (`incompressible/simpleFoam/mixerVessel2D`) becomes an 8-value rotation rate sweep with a
//! `forces` function object on the rotor. `rotor_sweep::generate` writes the 8 cases, each is run
//! with `simpleFoam`, and `rotor_sweep::curve` reads the 8 points of the power coefficient curve.
//!
//! - ADV-23.1: 8 values make 8 cases, each with its own rotation rate in `MRFProperties`.
//! - ADV-23.2: the curve has 8 points, and the SVG plot has 8 markers.
//! - In turbulent flow `CP` is the same at every speed: the 8 values must lie within 8 percent.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell (`FOAM_TUTORIALS` set), then
//! `cargo test -p run-control --test real_adv_23_rotor_sweep -- --ignored --nocapture` (2 minutes).

use run_control::rotor_sweep::{curve, curve_csv, curve_svg, generate, RotorSweep, SweepKind};
use std::path::Path;
use std::process::Command;

fn run(dir: &Path, program: &str) {
    let out = Command::new(program)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("could not start {program}: {e}. Source OpenFOAM v2406 first."));
    assert!(
        out.status.success(),
        "{program} failed:\n{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if src.is_dir() {
            copy_dir(&src, &dst);
        } else {
            std::fs::copy(&src, &dst).unwrap();
        }
    }
}

#[test]
#[ignore = "needs OpenFOAM v2406; about 2 minutes"]
fn real_adv_23_eight_rpm_values_make_eight_cases_and_a_flat_power_coefficient_curve() {
    let tutorials = std::env::var("FOAM_TUTORIALS").expect("source OpenFOAM v2406 first");
    let root = std::env::temp_dir().join(format!("orion-adv23-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    let base = root.join("base");
    copy_dir(
        &Path::new(&tutorials).join("incompressible/simpleFoam/mixerVessel2D"),
        &base,
    );
    copy_dir(&base.join("0.orig"), &base.join("0"));
    let m4 = Command::new("m4")
        .arg("system/blockMeshDict.m4")
        .current_dir(&base)
        .output()
        .expect("m4");
    std::fs::write(base.join("system/blockMeshDict"), m4.stdout).unwrap();
    run(&base, "blockMesh");
    let cd = std::fs::read_to_string(base.join("system/controlDict")).unwrap();
    std::fs::write(
        base.join("system/controlDict"),
        cd.replace(
            "runTimeModifiable true;",
            "runTimeModifiable true;\n\nfunctions\n{\n    rotor_forces\n    {\n        type forces;\n        libs (\"libforces.so\");\n        patches (rotor);\n        rho rhoInf;\n        rhoInf 1;\n        CofR (0 0 0);\n        writeControl timeStep;\n        writeInterval 10;\n    }\n}\n",
        ),
    )
    .unwrap();
    let sweep = RotorSweep {
        kind: SweepKind::RotationRate,
        values: vec![400.0, 600.0, 800.0, 1000.0, 1200.0, 1500.0, 1800.0, 2000.0],
        radius_m: 0.06,
        fixed: 0.0,
    };
    let out = root.join("cases");
    let cases = generate(&base, &out, &sweep).expect("cases");
    assert_eq!(cases.len(), 8);
    for (dir, case) in &cases {
        let mrf = std::fs::read_to_string(dir.join("constant/MRFProperties")).unwrap();
        assert!(
            mrf.contains(&format!("omega       {};", case.omega_rad_s)),
            "{mrf}"
        );
        run(dir, "simpleFoam");
    }
    let points = curve(
        &out,
        &sweep,
        &["rotor".to_string()],
        [0.0; 3],
        [0.0, 0.0, 1.0],
        1.0,
    )
    .expect("curve");
    assert_eq!(points.len(), 8);
    let cps: Vec<f64> = points
        .iter()
        .map(|p| p.performance.power_coefficient)
        .collect();
    println!("ADV-23 CP over 400..2000 rpm: {cps:?}");
    let mean = cps.iter().sum::<f64>() / 8.0;
    for cp in &cps {
        assert!(*cp > 0.0 && (cp / mean - 1.0).abs() < 0.08, "{cps:?}");
    }
    let svg = curve_svg(sweep.kind, &points);
    assert_eq!(svg.matches("<circle").count(), 8);
    assert_eq!(curve_csv(sweep.kind, &points).lines().count(), 9);
    std::fs::write(std::env::temp_dir().join("orion-adv23-curve.svg"), svg).ok();
    std::fs::remove_dir_all(&root).ok();
}
