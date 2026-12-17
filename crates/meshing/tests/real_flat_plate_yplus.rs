//! MSH-13, opt-in: a turbulent flat plate (Re_L = 1e6, U = 15 m/s, L = 1 m) is meshed with a
//! wall-normal grading whose first layer is the thickness the y-plus calculator
//! (`meshing::yplus`) gives for a target y-plus of 1, then solved with the real `simpleFoam`
//! (kOmegaSST, low-Re wall treatment). The solved y-plus, taken from the real wall shear
//! stress as `u_tau * h / nu` with `h` the first-layer thickness (the calculator's own
//! definition: y-plus at the outer face of the first layer), must be within 10 percent of the
//! target at the trailing edge (x = L, where Re_x = Re_L) and on average over the plate.
//!
//! The same run also records the finding that OpenFOAM's `yPlus` function object reports the
//! value at the first cell *centre*, which is half of that for the same cell height.
//!
//! The case is written by hand (ORION has no flat-plate case writer); only the first-layer
//! height comes from ORION code. Needs `blockMesh`, `checkMesh` and `simpleFoam` on PATH (an
//! OpenFOAM environment sourced). Run with
//! `cargo test -p meshing --test real_flat_plate_yplus -- --ignored --nocapture`.

use meshing::yplus::{first_layer_thickness_m, YPlusInputs};
use std::path::Path;
use std::process::Command;

const U: f64 = 15.0;
const NU: f64 = 1.5e-5;
const LENGTH: f64 = 1.0;
const LAYERS: u32 = 44;
const GROWTH: f64 = 1.2;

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

fn run(case: &Path, program: &str, args: &[&str], log: &str) -> String {
    let out = Command::new(program)
        .args(args)
        .arg("-case")
        .arg(case)
        .output()
        .unwrap_or_else(|e| panic!("{program} did not start: {e}"));
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    std::fs::write(case.join(log), &text).unwrap();
    assert!(out.status.success(), "{program} failed:\n{text}");
    text
}

/// The boundary values of `patch` in a written field: the `value` list of that patch.
fn patch_values(path: &Path, patch: &str) -> Vec<f64> {
    let text = std::fs::read_to_string(path).unwrap();
    let from = text.find(&format!("\n    {patch}\n")).unwrap();
    let rest = &text[from..];
    let list = &rest[rest.find("nonuniform").unwrap()..];
    let mut lines = list.lines().skip(1);
    let n: usize = lines.next().unwrap().trim().parse().unwrap();
    lines
        .skip(1)
        .take(n)
        .map(|l| {
            // Scalars are one number; vectors are "(x y z)": the first component is the
            // streamwise wall shear stress.
            l.trim()
                .trim_matches(|c| c == '(' || c == ')')
                .split_whitespace()
                .next()
                .unwrap()
                .parse()
                .unwrap()
        })
        .collect()
}

fn latest_time(case: &Path) -> String {
    let mut best: Option<(f64, String)> = None;
    for e in std::fs::read_dir(case).unwrap().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if let Ok(t) = name.parse::<f64>() {
            if best.as_ref().is_none_or(|(b, _)| t > *b) {
                best = Some((t, name));
            }
        }
    }
    best.unwrap().1
}

#[test]
#[ignore = "needs blockMesh, checkMesh and simpleFoam on PATH"]
fn real_msh_13_calculator_height_gives_solved_y_plus_within_10_percent_of_target() {
    let case = std::env::temp_dir().join(format!("orion-real-flat-plate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);

    // The first-layer thickness from the calculator, for y-plus 1.
    let target = 1.0;
    let h = first_layer_thickness_m(&YPlusInputs {
        freestream_speed_mps: U,
        reference_length_m: LENGTH,
        density_kg_m3: 1.0,
        kinematic_viscosity_m2s: NU,
        target_y_plus: target,
    })
    .unwrap();
    // 44 layers growing by 1.2 from h; the block height follows from the geometric sum.
    let height = h * (GROWTH.powi(LAYERS as i32) - 1.0) / (GROWTH - 1.0);
    let ratio = GROWTH.powi(LAYERS as i32 - 1);

    write(
        &case,
        "system/blockMeshDict",
        "dictionary",
        &format!(
            "convertToMeters 1;\nvertices ((-0.2 0 0) (0 0 0) (1 0 0) (-0.2 {height} 0) \
             (0 {height} 0) (1 {height} 0) (-0.2 0 0.01) (0 0 0.01) (1 0 0.01) \
             (-0.2 {height} 0.01) (0 {height} 0.01) (1 {height} 0.01));\n\
             blocks (hex (0 1 4 3 6 7 10 9) (20 {LAYERS} 1) simpleGrading (1 {ratio} 1) \
             hex (1 2 5 4 7 8 11 10) (200 {LAYERS} 1) simpleGrading (1 {ratio} 1));\n\
             edges ();\nboundary (\n inlet {{ type patch; faces ((0 6 9 3)); }}\n \
             outlet {{ type patch; faces ((2 5 11 8)); }}\n \
             top {{ type symmetryPlane; faces ((3 9 10 4) (4 10 11 5)); }}\n \
             plate {{ type wall; faces ((1 7 8 2)); }}\n \
             sym {{ type symmetryPlane; faces ((0 1 7 6)); }}\n \
             frontAndBack {{ type empty; faces ((0 1 4 3) (1 2 5 4) (6 9 10 7) (7 10 11 8)); }}\n\
             );\n"
        ),
    );
    write(
        &case,
        "system/controlDict",
        "dictionary",
        "application simpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\n\
         endTime 3000;\ndeltaT 1;\nwriteControl timeStep;\nwriteInterval 3000;\n\
         writeFormat ascii;\nwritePrecision 8;\n",
    );
    write(
        &case,
        "system/fvSchemes",
        "dictionary",
        "ddtSchemes { default steadyState; }\ngradSchemes { default Gauss linear; }\n\
         divSchemes { default none; div(phi,U) bounded Gauss linearUpwind grad(U); \
         div(phi,k) bounded Gauss upwind; div(phi,omega) bounded Gauss upwind; \
         div((nuEff*dev2(T(grad(U))))) Gauss linear; }\n\
         laplacianSchemes { default Gauss linear corrected; }\n\
         interpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\n\
         wallDist { method meshWave; }\n",
    );
    write(
        &case,
        "system/fvSolution",
        "dictionary",
        "solvers { p { solver GAMG; smoother GaussSeidel; tolerance 1e-8; relTol 0.05; }\n \
         \"(U|k|omega)\" { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-10; \
         relTol 0.1; } }\n\
         SIMPLE { nNonOrthogonalCorrectors 0; consistent yes; residualControl { p 1e-6; \
         U 1e-7; \"(k|omega)\" 1e-7; } }\n\
         relaxationFactors { equations { U 0.9; \".*\" 0.9; } }\n",
    );
    write(
        &case,
        "constant/transportProperties",
        "dictionary",
        &format!("transportModel Newtonian;\nnu {NU};\n"),
    );
    write(
        &case,
        "constant/turbulenceProperties",
        "dictionary",
        "simulationType RAS;\nRAS { model kOmegaSST; turbulence on; printCoeffs on; }\n",
    );
    let k = 1.5 * (0.01 * U).powi(2);
    let omega = k.sqrt() / (0.09f64.powf(0.25) * 0.01);
    let field = |name: &str, class: &str, dims: &str, internal: &str, bcs: &[(&str, String)]| {
        let mut body =
            format!("dimensions {dims};\ninternalField uniform {internal};\nboundaryField\n{{\n");
        for (patch, bc) in bcs {
            body.push_str(&format!("    {patch} {{ {bc} }}\n"));
        }
        body.push_str("    frontAndBack { type empty; }\n}\n");
        write(&case, &format!("0/{name}"), class, &body);
    };
    let sym = |extra: Vec<(&'static str, String)>| {
        let mut v = vec![
            ("top", "type symmetryPlane;".to_string()),
            ("sym", "type symmetryPlane;".to_string()),
        ];
        v.extend(extra);
        v
    };
    field(
        "U",
        "volVectorField",
        "[0 1 -1 0 0 0 0]",
        &format!("({U} 0 0)"),
        &sym(vec![
            (
                "inlet",
                format!("type fixedValue; value uniform ({U} 0 0);"),
            ),
            ("outlet", "type zeroGradient;".into()),
            ("plate", "type noSlip;".into()),
        ]),
    );
    field(
        "p",
        "volScalarField",
        "[0 2 -2 0 0 0 0]",
        "0",
        &sym(vec![
            ("inlet", "type zeroGradient;".into()),
            ("outlet", "type fixedValue; value uniform 0;".into()),
            ("plate", "type zeroGradient;".into()),
        ]),
    );
    field(
        "k",
        "volScalarField",
        "[0 2 -2 0 0 0 0]",
        &k.to_string(),
        &sym(vec![
            ("inlet", format!("type fixedValue; value uniform {k};")),
            ("outlet", "type zeroGradient;".into()),
            (
                "plate",
                format!("type kLowReWallFunction; value uniform {k};"),
            ),
        ]),
    );
    field(
        "omega",
        "volScalarField",
        "[0 0 -1 0 0 0 0]",
        &omega.to_string(),
        &sym(vec![
            ("inlet", format!("type fixedValue; value uniform {omega};")),
            ("outlet", "type zeroGradient;".into()),
            (
                "plate",
                format!("type omegaWallFunction; value uniform {omega};"),
            ),
        ]),
    );
    field(
        "nut",
        "volScalarField",
        "[0 2 -1 0 0 0 0]",
        "0",
        &sym(vec![
            ("inlet", "type calculated; value uniform 0;".into()),
            ("outlet", "type calculated; value uniform 0;".into()),
            (
                "plate",
                "type nutUSpaldingWallFunction; value uniform 0;".into(),
            ),
        ]),
    );

    run(&case, "blockMesh", &[], "blockMesh.log");
    let check = run(&case, "checkMesh", &[], "checkMesh.log");
    assert!(check.contains("Mesh OK"), "{check}");
    let solve = run(&case, "simpleFoam", &[], "simpleFoam.log");
    assert!(
        solve.contains("SIMPLE solution converged"),
        "simpleFoam did not converge:\n{}",
        &solve[solve.len().saturating_sub(1500)..]
    );
    let time = latest_time(&case);
    run(
        &case,
        "simpleFoam",
        &["-postProcess", "-func", "yPlus", "-latestTime"],
        "yPlus.log",
    );
    run(
        &case,
        "simpleFoam",
        &["-postProcess", "-func", "wallShearStress", "-latestTime"],
        "wallShearStress.log",
    );

    // Solved y-plus at the outer face of the first layer: u_tau * h / nu, with the friction
    // velocity from the solver's wall shear stress (kinematic, so tau_w is already tau/rho).
    let tau = patch_values(&case.join(&time).join("wallShearStress"), "plate");
    let solved: Vec<f64> = tau.iter().map(|t| t.abs().sqrt() * h / NU).collect();
    let trailing = *solved.last().unwrap();
    // The first 5 % of the plate is the leading-edge transient; the average skips it.
    let skip = solved.len() / 20;
    let average = solved[skip..].iter().sum::<f64>() / (solved.len() - skip) as f64;
    // OpenFOAM's own yPlus is taken at the first cell centre.
    let centre = patch_values(&case.join(&time).join("yPlus"), "plate");
    let centre_trailing = *centre.last().unwrap();
    println!(
        "first layer {h:.4e} m, solved y+ at trailing edge {trailing:.3}, plate average \
         {average:.3}; OpenFOAM yPlus (cell centre) at trailing edge {centre_trailing:.3}"
    );
    assert!(
        (trailing - target).abs() / target <= 0.10,
        "trailing-edge y+ {trailing}"
    );
    assert!(
        (average - target).abs() / target <= 0.10,
        "average y+ {average}"
    );
    // The finding: the solver's cell-centre y+ is half the layer-outer-face y+.
    assert!(
        (centre_trailing / trailing - 0.5).abs() < 0.05,
        "centre {centre_trailing} vs {trailing}"
    );
}
