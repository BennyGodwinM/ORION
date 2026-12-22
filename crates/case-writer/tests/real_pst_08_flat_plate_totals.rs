//! PST-08.1 on the real solver: the Force Breakdown's force and moment totals for a flat plate
//! equal the analytic values within 1 percent, per named patch and for the whole model, in a
//! moment centre and axes the user chose.
//!
//! The flat plate is plane Couette flow: a fixed plate (`plate`, z = 0) under a lid (`lid`,
//! z = h) moving at `U` along x, periodic along x, one cell deep along y. The steady laminar
//! solution is exact: a linear velocity profile, so the wall shear stress on the plate is
//! `rho nu U / h` along +x (and the opposite on the lid), and a uniform kinematic pressure
//! (`pRefValue`), so the gauge pressure force on each wall is `(rho p - pRef) A` along the wall's
//! outward normal into the wall. The moment of a uniform traction about a centre `c` is
//! `(centroid - c) x F`. A linear profile is reproduced exactly by the finite-volume scheme, so
//! any difference is in how the totals are formed, moved and projected, which is what PST-08
//! asks of ORION.
//!
//! ORION code in the loop: the `<patch>_forces` function objects are written by
//! `case_writer::forces_function_object::write_forces_function_objects` (the Solve step's own
//! writer, with a non-zero `pRef` and density); the results are read by
//! `post_processing::case_loader::load_case` (the Post-Processing screen's loader), moved with
//! `ForceBreakdown::in_frame` to the user's centre and axes (`ForceAxes::from_drag_lift`), and
//! projected with `ForceAxes::components`.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p case-writer --test real_pst_08_flat_plate_totals -- --ignored --nocapture`.

use case_writer::dict_writer::{append_force_coeffs_function_object, ForceCoeffsConfig};
use case_writer::forces_function_object::write_forces_function_objects;
use case_writer::wizard_state::ForceReferences;
use post_processing::forces_reader::{ForceAxes, ForceBreakdownState, PatchForces};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;

/// Plate length along x, span along y and gap height along z, m.
const LX: f64 = 2.0;
const LY: f64 = 1.0;
const H: f64 = 0.1;
/// Lid speed, m/s; kinematic viscosity, m^2/s (Re = U h / nu = 2: laminar).
const U: f64 = 2.0;
const NU: f64 = 0.1;
/// The kinematic pressure the solver pins (`pRefValue`), m^2/s^2.
const P_KINEMATIC: f64 = 1.0;
/// The density and reference pressure ORION writes into the forces function objects.
const RHO: f64 = 1.2;
const P_REF_PA: f64 = 0.6;

fn header(class: &str, object: &str) -> String {
    format!(
        "FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class {class};\n    object \
         {object};\n}}\n"
    )
}

fn write(case: &Path, name: &str, class: &str, body: &str) {
    let path = case.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let object = path.file_name().unwrap().to_string_lossy().to_string();
    std::fs::write(path, header(class, &object) + body).unwrap();
}

fn run(case: &Path, program: &str) -> String {
    let out = Command::new(program)
        .arg("-case")
        .arg(case)
        .output()
        .unwrap_or_else(|e| panic!("could not start {program}: {e}. Source OpenFOAM v2406 first."));
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    std::fs::write(case.join(format!("log.{program}")), &text).unwrap();
    assert!(
        out.status.success(),
        "{program} failed:\n{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    text
}

fn write_case(case: &Path) {
    write(
        case,
        "system/blockMeshDict",
        "dictionary",
        &format!(
            "scale 1;\nvertices\n(\n (0 0 0) ({LX} 0 0) ({LX} {LY} 0) (0 {LY} 0)\n (0 0 {H}) \
             ({LX} 0 {H}) ({LX} {LY} {H}) (0 {LY} {H})\n);\nblocks\n(\n hex (0 1 2 3 4 5 6 7) \
             (8 1 16) simpleGrading (1 1 1)\n);\nboundary\n(\n plate {{ type wall; faces ((0 \
             3 2 1)); }}\n lid {{ type wall; faces ((4 5 6 7)); }}\n inlet {{ type cyclic; \
             neighbourPatch outlet; faces ((0 4 7 3)); }}\n outlet {{ type cyclic; \
             neighbourPatch inlet; faces ((1 2 6 5)); }}\n sides {{ type empty; faces ((0 1 \
             5 4) (3 7 6 2)); }}\n);\n"
        ),
    );
    write(
        case,
        "system/controlDict",
        "dictionary",
        "application simpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\n\
         endTime 2000;\ndeltaT 1;\nwriteControl timeStep;\nwriteInterval 2000;\n\
         purgeWrite 0;\nwriteFormat ascii;\nwritePrecision 12;\nwriteCompression off;\n\
         timeFormat general;\ntimePrecision 6;\nrunTimeModifiable true;\n\nfunctions\n{\n}\n",
    );
    write(
        case,
        "system/fvSchemes",
        "dictionary",
        "ddtSchemes { default steadyState; }\ngradSchemes { default Gauss linear; }\n\
         divSchemes { default none; div(phi,U) bounded Gauss linear; \
         div((nuEff*dev2(T(grad(U))))) Gauss linear; }\nlaplacianSchemes { default Gauss \
         linear corrected; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { \
         default corrected; }\n",
    );
    write(
        case,
        "system/fvSolution",
        "dictionary",
        &format!(
            "solvers\n{{\n    p {{ solver PCG; preconditioner DIC; tolerance 1e-14; relTol 0; \
             }}\n    U {{ solver PBiCGStab; preconditioner DILU; tolerance 1e-14; relTol 0; \
             }}\n}}\nSIMPLE\n{{\n    nNonOrthogonalCorrectors 0;\n    consistent yes;\n    \
             pRefCell 0;\n    pRefValue {P_KINEMATIC};\n    residualControl {{ p 1e-11; U \
             1e-11; }}\n}}\nrelaxationFactors {{ equations {{ U 0.9; \".*\" 0.9; }} }}\n"
        ),
    );
    write(
        case,
        "constant/transportProperties",
        "dictionary",
        &format!("transportModel Newtonian;\nnu {NU};\n"),
    );
    write(
        case,
        "constant/momentumTransport",
        "dictionary",
        "simulationType laminar;\n",
    );
    write(
        case,
        "constant/turbulenceProperties",
        "dictionary",
        "simulationType laminar;\n",
    );
    write(
        case,
        "0/U",
        "volVectorField",
        &format!(
            "dimensions [0 1 -1 0 0 0 0];\ninternalField uniform (0 0 0);\nboundaryField\n{{\n    \
             plate {{ type noSlip; }}\n    lid {{ type fixedValue; value uniform ({U} 0 0); \
             }}\n    inlet {{ type cyclic; }}\n    outlet {{ type cyclic; }}\n    sides {{ type \
             empty; }}\n}}\n"
        ),
    );
    write(
        case,
        "0/p",
        "volScalarField",
        &format!(
            "dimensions [0 2 -2 0 0 0 0];\ninternalField uniform {P_KINEMATIC};\nboundaryField\n{{\n    \
             plate {{ type zeroGradient; }}\n    lid {{ type zeroGradient; }}\n    inlet {{ \
             type cyclic; }}\n    outlet {{ type cyclic; }}\n    sides {{ type empty; }}\n}}\n"
        ),
    );
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Checks `ours` against `exact`, component by component, within 1 percent of `scale` (the
/// magnitude of the analytic vector, or of the plate's when the total cancels to zero).
fn assert_within_1_percent(what: &str, ours: [f64; 3], exact: [f64; 3], scale: f64) {
    for i in 0..3 {
        let error = (ours[i] - exact[i]).abs() / scale;
        println!(
            "PST-08.1 {what}[{i}]: ORION {:+.9e}, analytic {:+.9e}, error {:.2e} percent",
            ours[i],
            exact[i],
            100.0 * error
        );
        assert!(
            error < 0.01,
            "{what}[{i}]: ORION {} vs analytic {} ({:.3} percent of {scale})",
            ours[i],
            exact[i],
            100.0 * error
        );
    }
}

fn norm(v: [f64; 3]) -> f64 {
    dot(v, v).sqrt()
}

#[test]
#[ignore = "needs OpenFOAM v2406 (blockMesh, simpleFoam) sourced in the shell"]
fn real_pst_08_flat_plate_totals_equal_the_analytic_values() {
    let case = std::env::temp_dir().join(format!("orion-pst08-plate-{}", std::process::id()));
    std::fs::remove_dir_all(&case).ok();
    write_case(&case);
    // The Solve step's own writer: moments about the Case Setup centre (the origin here), the
    // user's density and reference pressure.
    let walls = vec!["lid".to_string(), "plate".to_string()];
    write_forces_function_objects(
        &case,
        &walls,
        &ForceReferences {
            moment_centre_m: [0.0, 0.0, 0.0],
            rho_inf: RHO,
            l_ref_m: 1.0,
            a_ref_m2: 1.0,
            drag_dir: [1.0, 0.0, 0.0],
            lift_dir: [0.0, 0.0, 1.0],
            p_ref_pa: P_REF_PA,
            pitch_axis: [0.0, 1.0, 0.0],
        },
    )
    .expect("forces function objects");
    run(&case, "blockMesh");
    let log = run(&case, "simpleFoam");
    println!(
        "simpleFoam: {}",
        log.lines()
            .rfind(|l| l.contains("converged") || l.starts_with("Time = "))
            .unwrap_or("")
    );

    let loaded = post_processing::case_loader::load_case(&case, &AtomicBool::new(false))
        .expect("the case loads");
    let ForceBreakdownState::Ready(breakdown) = &loaded.forces else {
        panic!("no Force Breakdown: {:?}", loaded.forces);
    };

    // The user's frame: a moment centre away from every wall and axes rotated 30 degrees about y.
    let centre = [-1.0, 0.25, 2.0];
    let a = 30.0_f64.to_radians();
    let axes =
        ForceAxes::from_drag_lift([a.cos(), 0.0, a.sin()], [-a.sin(), 0.0, a.cos()]).expect("axes");
    let framed = breakdown.in_frame(centre, Some(axes));

    // Analytic loads. The plate is dragged along +x and pushed down (-z) by the gauge pressure;
    // the lid takes the opposite of both.
    let area = LX * LY;
    let shear = RHO * NU * U / H * area;
    let gauge = (RHO * P_KINEMATIC - P_REF_PA) * area;
    let plate_force = [shear, 0.0, -gauge];
    let lid_force = [-shear, 0.0, gauge];
    let plate_moment = cross(sub([LX / 2.0, LY / 2.0, 0.0], centre), plate_force);
    let lid_moment = cross(sub([LX / 2.0, LY / 2.0, H], centre), lid_force);
    let scale_f = norm(plate_force);
    let scale_m = norm(plate_moment).max(norm(lid_moment));
    println!(
        "analytic: shear {shear} N, gauge pressure force {gauge} N on each wall (A = {area} m^2)"
    );

    let row = |name: &str| -> &PatchForces {
        framed
            .rows
            .iter()
            .find(|r| r.patch == name)
            .unwrap_or_else(|| panic!("no row {name}: {:?}", framed.rows))
    };
    let total_name = &framed.rows.last().expect("a Total row").patch;
    let expected = [
        ("plate", plate_force, plate_moment),
        ("lid", lid_force, lid_moment),
        (
            total_name.as_str(),
            add(plate_force, lid_force),
            add(plate_moment, lid_moment),
        ),
    ];
    for (name, force, moment) in expected {
        let r = row(name);
        assert_within_1_percent(&format!("{name} force"), r.force.total(), force, scale_f);
        assert_within_1_percent(&format!("{name} moment"), r.moment.total(), moment, scale_m);
        // The pressure and viscous parts separately: shear is viscous, gauge pressure is
        // pressure.
        let viscous = [force[0], 0.0, 0.0];
        let pressure = [0.0, 0.0, force[2]];
        assert_within_1_percent(
            &format!("{name} viscous force"),
            r.force.viscous,
            viscous,
            scale_f,
        );
        assert_within_1_percent(
            &format!("{name} pressure force"),
            r.force.pressure,
            pressure,
            scale_f,
        );
        // Drag, lift and pitching moment along the user's axes.
        let c = axes.components(r);
        let exact = [
            dot(force, axes.drag),
            dot(force, axes.lift),
            dot(moment, axes.pitch),
        ];
        let ours = [c.drag, c.lift, c.pitching_moment];
        for (i, label) in ["drag", "lift", "pitching moment"].iter().enumerate() {
            let scale = if i == 2 { scale_m } else { scale_f };
            let error = (ours[i] - exact[i]).abs() / scale;
            println!(
                "PST-08.1 {name} {label}: ORION {:+.9e}, analytic {:+.9e}, error {:.2e} percent",
                ours[i],
                exact[i],
                100.0 * error
            );
            assert!(error < 0.01, "{name} {label}: {} vs {}", ours[i], exact[i]);
        }
    }
    std::fs::remove_dir_all(&case).ok();
}

/// The last row of `forceCoeffs`'s `coefficient.dat` as header name -> value.
fn last_coefficients(case: &Path) -> std::collections::HashMap<String, f64> {
    let dir = case.join("postProcessing/forceCoeffs1");
    let mut file = None;
    for entry in std::fs::read_dir(&dir).expect("postProcessing/forceCoeffs1") {
        let candidate = entry.unwrap().path().join("coefficient.dat");
        if candidate.is_file() {
            file = Some(candidate);
        }
    }
    let text = std::fs::read_to_string(file.expect("coefficient.dat")).unwrap();
    let names: Vec<String> = text
        .lines()
        .rfind(|l| l.starts_with("# Time"))
        .expect("a header")
        .trim_start_matches('#')
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let row: Vec<f64> = text
        .lines()
        .rfind(|l| !l.starts_with('#') && !l.trim().is_empty())
        .expect("a data row")
        .split_whitespace()
        .map(|v| v.parse().unwrap())
        .collect();
    names.into_iter().zip(row).collect()
}

/// PHY-20 on the real solver: the force coefficients written from the user's reference values
/// (area, length, moment centre, freestream speed and density) equal the analytic flat-plate
/// values within 1 percent: drag from the wall shear (`rho nu U / h`), lift from the gauge
/// pressure on the plate and the pitching moment about the moment centre, each divided by
/// `1/2 rho U^2 Aref` (and `lRef` for the moment). ORION code in the loop is
/// `append_force_coeffs_function_object`, the writer the Solve step calls.
#[test]
#[ignore = "needs OpenFOAM v2406 (blockMesh, simpleFoam) sourced in the shell"]
fn real_phy_20_flat_plate_force_coefficients_equal_the_analytic_values() {
    let case = std::env::temp_dir().join(format!("orion-phy20-plate-{}", std::process::id()));
    std::fs::remove_dir_all(&case).ok();
    write_case(&case);
    // Reference values as a user types them: a reference area and length that are not 1, a
    // moment centre away from the plate, a freestream speed that is the lid speed.
    let a_ref = LX * LY;
    let l_ref = LX;
    let cof_r = [0.5, 0.0, 0.25];
    let config = ForceCoeffsConfig {
        patches: vec!["plate".to_string()],
        lift_dir: [0.0, 0.0, 1.0],
        drag_dir: [1.0, 0.0, 0.0],
        pitch_axis: [0.0, 1.0, 0.0],
        mag_u_inf: U,
        rho_inf: RHO,
        l_ref,
        a_ref,
        cof_r,
        p_ref: P_REF_PA,
    };
    append_force_coeffs_function_object(&case, &config).expect("forceCoeffs function object");
    run(&case, "blockMesh");
    run(&case, "simpleFoam");
    let got = last_coefficients(&case);
    println!("forceCoeffs columns: {got:?}");

    let q = 0.5 * RHO * U * U;
    let shear = RHO * NU * U / H * (LX * LY);
    let gauge = (RHO * P_KINEMATIC - P_REF_PA) * (LX * LY);
    let force = [shear, 0.0, -gauge];
    let moment = cross(sub([LX / 2.0, LY / 2.0, 0.0], cof_r), force);
    let exact = [
        ("Cd", force[0] / (q * a_ref)),
        ("Cl", force[2] / (q * a_ref)),
        ("CmPitch", moment[1] / (q * a_ref * l_ref)),
    ];
    for (name, want) in exact {
        let have = *got
            .get(name)
            .or_else(|| {
                if name == "CmPitch" {
                    got.get("Cm")
                } else {
                    None
                }
            })
            .unwrap_or_else(|| panic!("no {name} column in {got:?}"));
        let error = (have - want).abs() / want.abs().max(1e-12);
        println!(
            "PHY-20 {name}: ORION {have:+.9e}, analytic {want:+.9e}, error {:.2e} percent",
            100.0 * error
        );
        assert!(
            error < 0.01,
            "{name}: ORION {have} vs analytic {want} ({:.3} percent)",
            100.0 * error
        );
    }
    std::fs::remove_dir_all(&case).ok();
}
