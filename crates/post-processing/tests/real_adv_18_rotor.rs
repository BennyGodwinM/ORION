//! ADV-18.3 on the real solver: the MRF stirred vessel of OpenFOAM v2406's tutorials
//! (`incompressible/simpleFoam/mixerVessel2D`, a rotor of radius 0.06 m after the mesh scaling)
//! is run at 1000 and at 2000 rpm with a `forces` function object on the rotor, and
//! `rotor_performance::case_performance` reads thrust, torque, power and the coefficients.
//!
//! In turbulent flow the torque grows with the square of the speed, so the power coefficient
//! `CP = P / (rho A (Omega R)^3)` stays the same: the two runs must agree within 5 percent, the
//! torque ratio must be 4 within 5 percent, and the axial thrust of a 2D stirrer is zero. (No
//! published reference exists for this tutorial; the propeller reference is ADV-18.1/.2.)
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell (`FOAM_TUTORIALS` set), then
//! `cargo test -p post-processing --test real_adv_18_rotor -- --ignored --nocapture` (2 minutes).

use post_processing::rotor_performance::{case_performance, RotorSetup};
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(dir: &Path, program: &str, args: &[&str]) {
    let out = Command::new(program)
        .args(args)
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

fn solve(omega: f64) -> (PathBuf, RotorSetup) {
    let tutorials = std::env::var("FOAM_TUTORIALS").expect("source OpenFOAM v2406 first");
    let dir = std::env::temp_dir().join(format!("orion-adv18-{omega}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    copy_dir(
        &Path::new(&tutorials).join("incompressible/simpleFoam/mixerVessel2D"),
        &dir,
    );
    copy_dir(&dir.join("0.orig"), &dir.join("0"));
    let m4 = Command::new("m4")
        .arg("system/blockMeshDict.m4")
        .current_dir(&dir)
        .output()
        .expect("m4");
    std::fs::write(dir.join("system/blockMeshDict"), m4.stdout).unwrap();
    run(&dir, "blockMesh", &[]);
    let mrf = std::fs::read_to_string(dir.join("constant/MRFProperties")).unwrap();
    std::fs::write(
        dir.join("constant/MRFProperties"),
        mrf.replace("omega     104.72;", &format!("omega     {omega};")),
    )
    .unwrap();
    let cd = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
    std::fs::write(
        dir.join("system/controlDict"),
        cd.replace(
            "runTimeModifiable true;",
            "runTimeModifiable true;\n\nfunctions\n{\n    rotor_forces\n    {\n        type forces;\n        libs (\"libforces.so\");\n        patches (rotor);\n        rho rhoInf;\n        rhoInf 1;\n        CofR (0 0 0);\n        writeControl timeStep;\n        writeInterval 10;\n    }\n}\n",
        ),
    )
    .unwrap();
    run(&dir, "simpleFoam", &[]);
    (
        dir,
        RotorSetup {
            radius_m: 0.06,
            omega_rad_s: omega,
            axis: [0.0, 0.0, 1.0],
            axial_speed_m_s: 0.0,
            density_kg_m3: 1.0,
        },
    )
}

#[test]
#[ignore = "needs OpenFOAM v2406; about 2 minutes"]
fn real_adv_18_mixer_rotor_outputs_scale_as_turbulent_flow_does() {
    let (d1, r1) = solve(104.72);
    let (d2, r2) = solve(209.44);
    let patches = vec!["rotor".to_string()];
    let p1 = case_performance(&d1, &patches, [0.0; 3], &r1).expect("1000 rpm");
    let p2 = case_performance(&d2, &patches, [0.0; 3], &r2).expect("2000 rpm");
    println!(
        "ADV-18.3 torque {:.4e} -> {:.4e} N m (ratio {:.3}), CP {:.4e} -> {:.4e}, thrust {:.1e}",
        p1.torque_nm,
        p2.torque_nm,
        p2.torque_nm / p1.torque_nm,
        p1.power_coefficient,
        p2.power_coefficient,
        p2.thrust_n
    );
    assert!(p1.torque_nm > 0.0 && p1.power_w > 0.0);
    assert!((p2.torque_nm / p1.torque_nm / 4.0 - 1.0).abs() < 0.05);
    assert!((p2.power_coefficient / p1.power_coefficient - 1.0).abs() < 0.05);
    assert!(p2.thrust_n.abs() < 1e-6 * p2.torque_nm.abs().max(1e-30) + 1e-12);
    std::fs::remove_dir_all(d1).ok();
    std::fs::remove_dir_all(d2).ok();
}
