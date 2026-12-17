//! MSH-15, opt-in: adaptive refinement at a shock on real OpenFOAM v2406. The Sod shock tube
//! (the `rhoCentralFoam` tutorial's states: 1e5 Pa and 348.4 K on the left, 1e4 Pa and 278.7 K
//! on the right, to 0.007 s) is run on a 400-cell mesh, once on the fixed mesh and once with
//! the `dynamicMeshDict` that `meshing::adaptive` writes (the driver field is `p`, refined
//! where it is between 1.5e4 and 2.5e4 Pa, which is the middle of the shock's rise, two levels,
//! most 100,000 cells). The run with refinement
//!
//! - refines at the shock: the cell count rises from 400 and never passes the limit;
//! - gives a shock at least 50 percent thinner: its density rise from 10 to 90 percent of the
//!   jump takes at most half the distance it does on the fixed mesh (MSH-15's criterion).
//!
//! The case is a 100 x 2 x 2 box (the refinement needs a 3D mesh; the sides are `symmetry`
//! patches), written by hand. Needs OpenFOAM v2406 on PATH (source its `etc/bashrc`). Run with
//! `cargo test -p meshing --test real_shock_refinement -- --ignored --nocapture`.

use meshing::adaptive::{peak_and_overshoots, AdaptiveRefinement};
use std::path::Path;
use std::process::Command;

const HDR: &str = "FoamFile { version 2.0; format ascii; class dictionary; object x; }\n";
const LIMIT: u64 = 100_000;
const START_CELLS: u64 = 400;

fn run(app: &str, args: &[&str], case: &Path) -> String {
    let out = Command::new(app)
        .args(args)
        .arg("-case")
        .arg(case)
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap_or_else(|e| panic!("{app} did not start: {e}"));
    let log = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "{app} failed:\n{log}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    log
}

fn write(case: &Path, rel: &str, body: &str) {
    let path = case.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("{HDR}{body}")).unwrap();
}

fn field(case: &Path, name: &str, class: &str, dims: &str, value: &str, sides: &str) {
    let path = case.join("0").join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        path,
        format!(
            "FoamFile {{ version 2.0; format ascii; class {class}; object {name}; }}\n\
             dimensions {dims};\ninternalField uniform {value};\nboundaryField\n{{\n    \
             sides {{ type {sides}; }}\n    walls {{ type symmetry; }}\n}}\n"
        ),
    )
    .unwrap();
}

fn write_case(case: &Path) {
    write(
        case,
        "system/blockMeshDict",
        "scale 1;\nvertices ((-5 -0.1 -0.1) (5 -0.1 -0.1) (5 0.1 -0.1) (-5 0.1 -0.1) \
         (-5 -0.1 0.1) (5 -0.1 0.1) (5 0.1 0.1) (-5 0.1 0.1));\n\
         blocks (hex (0 1 2 3 4 5 6 7) (100 2 2) simpleGrading (1 1 1));\nedges ();\n\
         boundary (sides { type patch; faces ((1 2 6 5) (0 4 7 3)); } \
         walls { type symmetry; faces ((0 1 5 4) (5 6 7 4) (3 7 6 2) (0 3 2 1)); });\n",
    );
    write(
        case,
        "system/controlDict",
        "application rhoCentralFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\n\
         endTime 0.007;\ndeltaT 1e-06;\nwriteControl adjustable;\nwriteInterval 0.007;\n\
         writeFormat ascii;\nwritePrecision 8;\ntimeFormat general;\ntimePrecision 6;\n\
         runTimeModifiable true;\nadjustTimeStep yes;\nmaxCo 0.2;\nmaxDeltaT 1;\n",
    );
    write(
        case,
        "system/fvSchemes",
        "fluxScheme Kurganov;\nddtSchemes { default Euler; }\ngradSchemes { default Gauss linear; }\n\
         divSchemes { default none; div(tauMC) Gauss linear; }\n\
         laplacianSchemes { default Gauss linear corrected; }\n\
         interpolationSchemes { default linear; reconstruct(rho) vanLeer; \
         reconstruct(U) vanLeerV; reconstruct(T) vanLeer; }\n\
         snGradSchemes { default corrected; }\n",
    );
    write(
        case,
        "system/fvSolution",
        "solvers\n{\n    \"(rho|rhoU|rhoE)\" { solver diagonal; }\n    U { solver smoothSolver; \
         smoother GaussSeidel; nSweeps 2; tolerance 1e-09; relTol 0.01; }\n    \
         h { solver smoothSolver; smoother GaussSeidel; nSweeps 2; tolerance 1e-10; relTol 0; }\n}\n",
    );
    write(
        case,
        "system/setFieldsDict",
        "defaultFieldValues ( volVectorFieldValue U (0 0 0) volScalarFieldValue T 348.432 \
         volScalarFieldValue p 100000 );\nregions ( boxToCell { box (0 -1 -1) (5 1 1); \
         fieldValues ( volScalarFieldValue T 278.746 volScalarFieldValue p 10000 ); } );\n",
    );
    write(
        case,
        "constant/thermophysicalProperties",
        "thermoType { type hePsiThermo; mixture pureMixture; transport const; thermo hConst; \
         equationOfState perfectGas; specie specie; energy sensibleInternalEnergy; }\n\
         mixture { specie { molWeight 28.96; } thermodynamics { Cp 1004.5; Hf 2.544e+06; } \
         transport { mu 0; Pr 1; } }\n",
    );
    write(
        case,
        "constant/turbulenceProperties",
        "simulationType laminar;\n",
    );
    field(
        case,
        "p",
        "volScalarField",
        "[1 -1 -2 0 0 0 0]",
        "0",
        "zeroGradient",
    );
    field(
        case,
        "T",
        "volScalarField",
        "[0 0 0 1 0 0 0]",
        "1",
        "zeroGradient",
    );
    field(
        case,
        "U",
        "volVectorField",
        "[0 1 -1 0 0 0 0]",
        "(0 0 0)",
        "zeroGradient",
    );
    run("blockMesh", &[], case);
    run("setFields", &[], case);
}

/// A written field's `nonuniform` internal values, one row per cell (vectors as 3 numbers).
fn internal(case: &Path, name: &str) -> Vec<Vec<f64>> {
    let text = std::fs::read_to_string(case.join("0.007").join(name)).unwrap();
    let rest = &text[text.find("internalField").unwrap()..];
    let mut lines = rest.lines().skip(1);
    let n: usize = lines.next().unwrap().trim().parse().unwrap();
    lines
        .skip(1)
        .take(n)
        .map(|l| {
            l.trim()
                .trim_matches(|c| c == '(' || c == ')')
                .split_whitespace()
                .map(|v| v.parse().unwrap())
                .collect()
        })
        .collect()
}

/// The shock's 10 to 90 percent density rise length in m and its position, from the cells of
/// the run at 0.007 s.
fn shock_thickness(case: &Path) -> (f64, f64, usize) {
    run(
        "postProcess",
        &["-func", "writeCellCentres", "-latestTime"],
        case,
    );
    let x: Vec<f64> = internal(case, "C").iter().map(|c| c[0]).collect();
    let rho: Vec<f64> = internal(case, "rho").iter().map(|r| r[0]).collect();
    let mut pts: Vec<(f64, f64)> = x.into_iter().zip(rho).collect();
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let low = 0.125; // the undisturbed density on the right
    let guess_high = 0.2656; // Sod's post-shock density
    let middle = (low + guess_high) / 2.0;
    let at = pts.iter().rev().find(|p| p.1 >= middle).unwrap().0;
    let plateau: Vec<f64> = pts
        .iter()
        .filter(|p| p.0 >= at - 0.8 && p.0 <= at - 0.4)
        .map(|p| p.1)
        .collect();
    let high = plateau.iter().sum::<f64>() / plateau.len() as f64;
    let crossing = |fraction: f64| {
        let level = low + fraction * (high - low);
        pts.iter().rev().find(|p| p.1 >= level).unwrap().0
    };
    (crossing(0.1) - crossing(0.9), at, pts.len())
}

#[test]
#[ignore = "needs OpenFOAM v2406 on PATH"]
fn real_msh_15_refinement_at_the_shock_thins_it_by_half_within_the_cell_limit() {
    let root = std::env::temp_dir().join(format!("orion-real-shock-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let fixed = root.join("fixed");
    write_case(&fixed);
    run("rhoCentralFoam", &[], &fixed);
    let (fixed_thickness, fixed_at, fixed_cells) = shock_thickness(&fixed);

    let adaptive_case = root.join("adaptive");
    write_case(&adaptive_case);
    let adaptive = AdaptiveRefinement {
        field: "p".into(),
        lower: 15_000.0,
        upper: 25_000.0,
        refine_interval: 1,
        max_cells: LIMIT,
        buffer_layers: 1,
        max_levels: 2,
        unrefine_below: None,
        fluxes: vec![("phi".into(), "none".into())],
    };
    adaptive.write_file(&adaptive_case).unwrap();
    let log = run("rhoCentralFoam", &[], &adaptive_case);
    let (peak, overshoots) = peak_and_overshoots(START_CELLS, &log, LIMIT);
    let (thickness, at, cells) = shock_thickness(&adaptive_case);
    println!(
        "fixed mesh: {fixed_cells} cells, shock at {fixed_at:.4} m, 10-90 rise {fixed_thickness:.4} m; \
         refined: {cells} cells (peak {peak}, {overshoots} steps over {LIMIT}), shock at \
         {at:.4} m, 10-90 rise {thickness:.4} m"
    );
    assert_eq!(fixed_cells as u64, START_CELLS);
    assert!(cells as u64 > START_CELLS, "the mesh did not refine");
    assert_eq!(overshoots, 0, "the mesh passed the limit: peak {peak}");
    assert!(peak <= LIMIT);
    assert!(
        (at - fixed_at).abs() < 0.2,
        "the shock moved: {at} vs {fixed_at}"
    );
    assert!(
        thickness <= 0.5 * fixed_thickness,
        "the shock is {thickness} m thick against {fixed_thickness} m without refinement"
    );
    let _ = std::fs::remove_dir_all(&root);
}
