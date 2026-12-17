//! ADV-27 / MIL-11, opt-in: on a real solved OpenFOAM case with a `forces` function object per
//! wall patch, the pressure force the face export integrates to equals the pressure force the
//! function object wrote for that time, per patch, within 0.5 percent; and 20 sectional strips
//! add up to the total.
//!
//! Make the case first (OpenFOAM v2406 simpleFoam pitzDaily with `<patch>_forces` objects, `rho
//! rhoInf; rhoInf 1.2;`, written every step), then run
//! `ORION_REAL_LOADS_CASE=<case> cargo test -p post-processing --test real_surface_loads --
//! --ignored --nocapture`. `ORION_REAL_LOADS_AXIS` (x, y or z; default x, pitzDaily's long
//! axis) picks the axis the strips are cut along.
//!
//! MIL-11 on a real 3D wing: `real_mil_11_wing_sections_sum_to_the_forces_lift` takes a solved
//! finite-wing case (a `wing` wall patch, flow along x, lift along z, span along y) with
//! `wallShearStress` written in the last time, and checks 20 spanwise strips against the lift
//! the OpenFOAM `forces` function object reports (`ORION_REAL_WING_CASE`; recipe in the PR that
//! added it and in `/mnt/project-files/validation/wing-case`).

use std::sync::atomic::AtomicBool;

use post_processing::forces_reader::{ForceBreakdownState, ForceUnits};
use post_processing::surface_loads::{
    read_wall_shear_stress, sectional_loads, surface_loads, LoadInputs, SectionParams,
};

fn norm(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

#[test]
#[ignore = "needs a solved OpenFOAM case with forces output (ORION_REAL_LOADS_CASE)"]
fn real_adv_27_face_export_integrates_to_the_forces_output() {
    let case = std::path::PathBuf::from(
        std::env::var("ORION_REAL_LOADS_CASE").expect("set ORION_REAL_LOADS_CASE"),
    );
    let axis = match std::env::var("ORION_REAL_LOADS_AXIS").as_deref() {
        Ok("y") => 1,
        Ok("z") => 2,
        _ => 0,
    };
    let loaded = post_processing::case_loader::load_case(&case, &AtomicBool::new(false))
        .expect("the case loads");
    let ForceBreakdownState::Ready(breakdown) = &loaded.forces else {
        panic!(
            "the case has no readable forces output: {:?}",
            loaded.forces
        );
    };
    let scale = match breakdown.units {
        ForceUnits::ScaledByRhoInf(rho) => rho,
        ForceUnits::PerUnitDensity | ForceUnits::Newtons => 1.0,
    };
    let n = loaded.poly_mesh.cell_centers.len();
    let p = loaded
        .fields
        .scalar_values("p", n)
        .expect("p matches the mesh");
    let all = surface_loads(
        &loaded.poly_mesh,
        &[],
        &LoadInputs {
            p: &p,
            p_ref: 0.0,
            scale,
            wall_shear_stress: None,
        },
    )
    .expect("loads");
    let mut checked = 0;
    for row in breakdown.rows.iter().filter(|r| r.patch != "Total") {
        let mut mine = [0.0; 3];
        for f in all.faces.iter().filter(|f| f.patch == row.patch) {
            for (m, v) in mine.iter_mut().zip(f.force_pressure) {
                *m += v;
            }
        }
        let theirs = row.force.pressure;
        let diff = norm([
            mine[0] - theirs[0],
            mine[1] - theirs[1],
            mine[2] - theirs[2],
        ]);
        let percent = 100.0 * diff / norm(theirs);
        eprintln!(
            "{}: face export {mine:?} vs forces FO {theirs:?}: {percent:.3e} %",
            row.patch
        );
        assert!(percent < 0.5, "{}: {percent} %", row.patch);
        checked += 1;
    }
    assert!(checked > 0, "no wall patch had forces output");
    // With a wallShearStress field in the result time (`simpleFoam -postProcess -func
    // wallShearStress -latestTime`), pressure plus viscous matches the forces output's total.
    let patches: Vec<String> = loaded.poly_mesh.wall_faces.keys().cloned().collect();
    if let Some(wss) = read_wall_shear_stress(&case.join(&loaded.time_name), &patches).unwrap() {
        let with = surface_loads(
            &loaded.poly_mesh,
            &[],
            &LoadInputs {
                p: &p,
                p_ref: 0.0,
                scale,
                wall_shear_stress: Some(&wss),
            },
        )
        .unwrap();
        for row in breakdown.rows.iter().filter(|r| r.patch != "Total") {
            let mut mine = [0.0; 3];
            for f in with.faces.iter().filter(|f| f.patch == row.patch) {
                for (m, v) in mine.iter_mut().zip(f.force()) {
                    *m += v;
                }
            }
            let theirs = row.force.total();
            let percent = 100.0
                * norm([
                    mine[0] - theirs[0],
                    mine[1] - theirs[1],
                    mine[2] - theirs[2],
                ])
                / norm(theirs);
            eprintln!("{} with viscous: {percent:.3e} %", row.patch);
            assert!(percent < 0.5, "{}: {percent} %", row.patch);
        }
    }
    let sl = sectional_loads(
        &all,
        &SectionParams {
            axis,
            sections: 20,
            reference_point: breakdown.moment_centre,
            lift_dir: [0.0, 1.0, 0.0],
            chord_dir: [1.0, 0.0, 0.0],
        },
    )
    .expect("sections");
    assert_eq!(sl.sections.len(), 20);
    let total = all.total_force();
    let mut sum = [0.0; 3];
    for s in &sl.sections {
        for (a, f) in sum.iter_mut().zip(s.force) {
            *a += f;
        }
    }
    let rel = norm([sum[0] - total[0], sum[1] - total[1], sum[2] - total[2]]) / norm(total);
    eprintln!("sum of 20 sections {sum:?} vs total {total:?}: {rel:.3e} relative");
    assert!(rel < 1e-9);
}

#[test]
#[ignore = "needs a solved finite-wing OpenFOAM case with forces output (ORION_REAL_WING_CASE)"]
fn real_mil_11_wing_sections_sum_to_the_forces_lift() {
    let case = std::path::PathBuf::from(
        std::env::var("ORION_REAL_WING_CASE").expect("set ORION_REAL_WING_CASE"),
    );
    let loaded = post_processing::case_loader::load_case(&case, &AtomicBool::new(false))
        .expect("the case loads");
    let ForceBreakdownState::Ready(breakdown) = &loaded.forces else {
        panic!("the case has no readable forces output");
    };
    let scale = match breakdown.units {
        ForceUnits::ScaledByRhoInf(rho) => rho,
        ForceUnits::PerUnitDensity | ForceUnits::Newtons => 1.0,
    };
    let n = loaded.poly_mesh.cell_centers.len();
    let p = loaded.fields.scalar_values("p", n).expect("p");
    let patches = ["wing".to_string()];
    let wss = read_wall_shear_stress(&case.join(&loaded.time_name), &patches)
        .expect("wallShearStress reads")
        .expect("run `simpleFoam -postProcess -func wallShearStress -latestTime` first");
    let loads = surface_loads(
        &loaded.poly_mesh,
        &patches,
        &LoadInputs {
            p: &p,
            p_ref: 0.0,
            scale,
            wall_shear_stress: Some(&wss),
        },
    )
    .expect("loads");
    let sl = sectional_loads(
        &loads,
        &SectionParams {
            axis: 1,
            sections: 20,
            reference_point: breakdown.moment_centre,
            lift_dir: [0.0, 0.0, 1.0],
            chord_dir: [1.0, 0.0, 0.0],
        },
    )
    .expect("sections");
    assert_eq!(sl.sections.len(), 20);
    let wing = breakdown
        .rows
        .iter()
        .find(|r| r.patch == "wing")
        .expect("forces output for the wing patch");
    let theirs = wing.force.total();
    let mut sum = [0.0; 3];
    for s in &sl.sections {
        for (a, f) in sum.iter_mut().zip(s.force) {
            *a += f;
        }
    }
    let lift_percent = 100.0 * (sum[2] - theirs[2]).abs() / theirs[2].abs();
    let drag_percent = 100.0 * (sum[0] - theirs[0]).abs() / theirs[0].abs();
    eprintln!(
        "sum of 20 sections: lift {:.5} N, drag {:.5} N; forces FO: lift {:.5} N, drag {:.5} N; \
         lift differs {lift_percent:.3e} %, drag {drag_percent:.3e} %",
        sum[2], sum[0], theirs[2], theirs[0]
    );
    assert!(lift_percent < 0.5, "lift: {lift_percent} %");
    assert!(drag_percent < 0.5, "drag: {drag_percent} %");
    // The lift loading falls towards the tip, and every strip carries lift.
    assert!(sl.sections.iter().all(|s| s.force[2] > 0.0));
    assert!(sl.sections[0].force[2] > sl.sections[19].force[2]);
}
