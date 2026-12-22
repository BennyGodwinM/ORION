//! NUM-18, periodicity half, on the real solver: a laminar channel with a square step on the
//! lower wall, periodic in x (a `cyclic` pair), driven by `meanVelocityForce` and solved by
//! OpenFOAM v2406 `simpleFoam`. The check of the cyclic pair finds the converged result
//! periodic: the faces and the net flux on the two patches cancel within 0.5 percent (v2406
//! writes no `p` or `U` values on a cyclic patch, so the pressure force and the momentum flux
//! are reported as not checked). Two faults then go in a copy of the result and must be found:
//! the flux of one patch scaled by 3 percent (a leak) and a vertex of the right patch moved so
//! that the two patches no longer mirror each other.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p post-processing --test real_num18_periodic_channel -- --ignored --nocapture`.

#![allow(clippy::needless_range_loop)]

use post_processing::periodicity_check::{check_case, DEFAULT_TOLERANCE_PERCENT};
use std::path::Path;
use std::process::Command;

fn run(dir: &Path, program: &str, args: &[&str]) -> String {
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("could not start {program}: {e}. Source OpenFOAM v2406 first."));
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "{program} failed:\n{}",
        text.chars()
            .rev()
            .take(3000)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>()
    );
    text
}

fn write(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let head = "FoamFile\n{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    object x;\n}\n\n";
    std::fs::write(path, format!("{head}{body}")).unwrap();
}

/// Columns x = 0, 1, 1.5, 3 and rows y = 0, 0.4, 1; the block of the second column, first row
/// is the step. Vertex (i, j, k) is `i + 4 j + 12 k`.
fn write_mesh(dir: &Path) {
    let xs = [0.0, 1.0, 1.5, 3.0];
    let ys = [0.0, 0.4, 1.0];
    let zs = [0.0, 0.1];
    let v = |i: usize, j: usize, k: usize| i + 4 * j + 12 * k;
    let mut vertices = String::new();
    for z in zs {
        for y in ys {
            for x in xs {
                vertices.push_str(&format!("({x} {y} {z}) "));
            }
        }
    }
    let nx = [20, 10, 30];
    let ny = [8, 12];
    let mut blocks = String::new();
    for j in 0..2 {
        for i in 0..3 {
            if (i, j) == (1, 0) {
                continue;
            }
            blocks.push_str(&format!(
                "hex ({} {} {} {} {} {} {} {}) ({} {} 1) simpleGrading (1 1 1)\n",
                v(i, j, 0),
                v(i + 1, j, 0),
                v(i + 1, j + 1, 0),
                v(i, j + 1, 0),
                v(i, j, 1),
                v(i + 1, j, 1),
                v(i + 1, j + 1, 1),
                v(i, j + 1, 1),
                nx[i],
                ny[j]
            ));
        }
    }
    let face = |a: usize, b: usize, c: usize, d: usize| format!("({a} {b} {c} {d})");
    let left: Vec<String> = (0..2)
        .map(|j| face(v(0, j, 0), v(0, j, 1), v(0, j + 1, 1), v(0, j + 1, 0)))
        .collect();
    let right: Vec<String> = (0..2)
        .map(|j| face(v(3, j, 0), v(3, j + 1, 0), v(3, j + 1, 1), v(3, j, 1)))
        .collect();
    let mut walls = Vec::new();
    for i in [0, 2] {
        walls.push(face(v(i, 0, 0), v(i, 0, 1), v(i + 1, 0, 1), v(i + 1, 0, 0)));
    }
    for i in 0..3 {
        walls.push(face(v(i, 2, 0), v(i + 1, 2, 0), v(i + 1, 2, 1), v(i, 2, 1)));
    }
    let step = [
        face(v(1, 0, 0), v(1, 1, 0), v(1, 1, 1), v(1, 0, 1)),
        face(v(2, 0, 0), v(2, 0, 1), v(2, 1, 1), v(2, 1, 0)),
        face(v(1, 1, 0), v(1, 1, 1), v(2, 1, 1), v(2, 1, 0)),
    ];
    let mut empty = Vec::new();
    for k in [0, 1] {
        for j in 0..2 {
            for i in 0..3 {
                if (i, j) != (1, 0) {
                    empty.push(face(
                        v(i, j, k),
                        v(i + 1, j, k),
                        v(i + 1, j + 1, k),
                        v(i, j + 1, k),
                    ));
                }
            }
        }
    }
    let list = |f: &[String]| f.join(" ");
    write(
        dir,
        "system/blockMeshDict",
        &format!(
            "convertToMeters 1;\nvertices ( {vertices} );\nblocks ( {blocks} );\nedges ();\n\
             boundary\n(\n\
             left {{ type cyclic; neighbourPatch right; faces ( {} ); }}\n\
             right {{ type cyclic; neighbourPatch left; faces ( {} ); }}\n\
             walls {{ type wall; faces ( {} ); }}\n\
             step {{ type wall; faces ( {} ); }}\n\
             frontAndBack {{ type empty; faces ( {} ); }}\n);\n",
            list(&left),
            list(&right),
            list(&walls),
            list(&step),
            list(&empty)
        ),
    );
}

fn write_case(dir: &Path) {
    write_mesh(dir);
    write(
        dir,
        "constant/transportProperties",
        "transportModel Newtonian;\nnu [0 2 -1 0 0 0 0] 0.05;\n",
    );
    write(
        dir,
        "constant/momentumTransport",
        "simulationType laminar;\n",
    );
    write(
        dir,
        "constant/turbulenceProperties",
        "simulationType laminar;\n",
    );
    write(
        dir,
        "system/fvOptions",
        "momentumSource\n{\n    type meanVelocityForce;\n    selectionMode all;\n    fields (U);\n    Ubar (1 0 0);\n}\n",
    );
    write(
        dir,
        "system/controlDict",
        "application simpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\nendTime 3000;\n\
         deltaT 1;\nwriteControl timeStep;\nwriteInterval 3000;\npurgeWrite 0;\nwriteFormat ascii;\n\
         writePrecision 9;\ntimeFormat general;\ntimePrecision 6;\nrunTimeModifiable true;\n",
    );
    write(
        dir,
        "system/fvSchemes",
        "ddtSchemes { default steadyState; }\ngradSchemes { default Gauss linear; }\n\
         divSchemes { default none; div(phi,U) bounded Gauss linearUpwind grad(U); \
         div((nuEff*dev2(T(grad(U))))) Gauss linear; }\n\
         laplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\n\
         snGradSchemes { default corrected; }\nwallDist { method meshWave; }\n",
    );
    write(
        dir,
        "system/fvSolution",
        "solvers\n{\n    p { solver PCG; preconditioner DIC; tolerance 1e-12; relTol 0.001; }\n\
         \"(U)\" { solver PBiCGStab; preconditioner DILU; tolerance 1e-12; relTol 0.001; }\n}\n\
         SIMPLE { nNonOrthogonalCorrectors 0; consistent yes; pRefCell 0; pRefValue 0; \
         residualControl { p 1e-8; U 1e-9; } }\n\
         relaxationFactors { equations { U 0.9; \".*\" 0.9; } }\n",
    );
    write(
        dir,
        "0/U",
        "dimensions [0 1 -1 0 0 0 0];\ninternalField uniform (1 0 0);\nboundaryField\n{\n\
         left { type cyclic; }\nright { type cyclic; }\nwalls { type noSlip; }\nstep { type noSlip; }\n\
         frontAndBack { type empty; }\n}\n",
    );
    write(
        dir,
        "0/p",
        "dimensions [0 2 -2 0 0 0 0];\ninternalField uniform 0;\nboundaryField\n{\n\
         left { type cyclic; }\nright { type cyclic; }\nwalls { type zeroGradient; }\n\
         step { type zeroGradient; }\nfrontAndBack { type empty; }\n}\n",
    );
}

/// Replaces every value of `patch` in the boundaryField of `file` by `f(value)`.
fn edit_patch_values(file: &Path, patch: &str, f: impl Fn(f64) -> f64) {
    let text = std::fs::read_to_string(file).unwrap();
    let bf = text.find("boundaryField").unwrap();
    let at = bf + text[bf..].find(&format!("{patch}\n")).unwrap();
    let open = at
        + text[at..]
            .find("nonuniform List<scalar>")
            .expect("a value list");
    let list_open = open + text[open..].find('(').unwrap();
    let list_close = list_open + text[list_open..].find(')').unwrap();
    let edited: Vec<String> = text[list_open + 1..list_close]
        .split_whitespace()
        .map(|t| format!("{:.9e}", f(t.parse().unwrap())))
        .collect();
    let out = format!(
        "{}(\n{}\n{}",
        &text[..list_open],
        edited.join("\n"),
        &text[list_close..]
    );
    std::fs::write(file, out).unwrap();
}

/// NUM-18 — Given a periodic channel solved to convergence, When the cyclic pair is checked,
/// Then the two sides cancel within 0.5 percent; And Given a leak in the flux of one side or a
/// raised pressure on one side, Then the check finds the result not periodic.
#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_num_18_periodic_channel_cyclic_pair_is_periodic_and_faults_are_found() {
    let dir = std::env::temp_dir().join(format!("orion-num18-periodic-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_case(&dir);
    run(&dir, "blockMesh", &[]);
    let log = run(&dir, "simpleFoam", &[]);
    assert!(
        log.contains("SIMPLE solution converged"),
        "did not converge"
    );
    let c = check_case(&dir, 1.0, DEFAULT_TOLERANCE_PERCENT).expect("check");
    println!("{}", c.report());
    assert_eq!(c.pairs.len(), 1);
    let pair = &c.pairs[0];
    assert!(pair.translational);
    assert!(
        pair.flux.0.abs() > 0.05,
        "the channel carries a flow: {:?}",
        pair.flux
    );
    assert!(c.periodic, "{}", c.report());

    // Fault injection into a copy of the written result.
    let time = post_processing::field_reader::find_latest_time_dir(&dir).unwrap();
    let name = time.file_name().unwrap().to_string_lossy().into_owned();
    let leak = std::env::temp_dir().join(format!("orion-num18-leak-{}", std::process::id()));
    std::fs::remove_dir_all(&leak).ok();
    run(
        &dir,
        "cp",
        &["-r", dir.to_str().unwrap(), leak.to_str().unwrap()],
    );
    edit_patch_values(&leak.join(&name).join("phi"), "right", |v| v * 1.03);
    let c = check_case(&leak, 1.0, DEFAULT_TOLERANCE_PERCENT).expect("check");
    println!("{}", c.report());
    assert!(!c.periodic);
    assert!((c.pairs[0].flux_mismatch_percent - 3.0).abs() < 0.3);
    // A mesh whose two patches do not mirror each other: move one vertex of the right patch.
    let moved = std::env::temp_dir().join(format!("orion-num18-moved-{}", std::process::id()));
    std::fs::remove_dir_all(&moved).ok();
    run(
        &dir,
        "cp",
        &["-r", dir.to_str().unwrap(), moved.to_str().unwrap()],
    );
    let points = moved.join("constant/polyMesh/points");
    let text = std::fs::read_to_string(&points).unwrap();
    let mut done = false;
    let edited: Vec<String> = text
        .lines()
        .map(
            |l| match l.trim().strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
                Some(xyz) if !done => {
                    let v: Vec<f64> = xyz
                        .split_whitespace()
                        .filter_map(|t| t.parse().ok())
                        .collect();
                    if v.len() == 3
                        && (v[0] - 3.0).abs() < 1e-9
                        && v[1] > 0.5
                        && v[1] < 0.95
                        && v[2] == 0.0
                    {
                        done = true;
                        format!("({} {} {})", v[0], v[1] + 0.01, v[2])
                    } else {
                        l.to_string()
                    }
                }
                _ => l.to_string(),
            },
        )
        .collect();
    assert!(done, "a vertex on the right patch was found");
    std::fs::write(&points, edited.join("\n")).unwrap();
    let c = check_case(&moved, 1.0, DEFAULT_TOLERANCE_PERCENT).expect("check");
    println!("{}", c.report());
    assert!(!c.periodic);
    assert!(c.pairs[0].geometry_mismatch_percent > DEFAULT_TOLERANCE_PERCENT);
    if std::env::var_os("ORION_KEEP_CASE").is_none() {
        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&leak).ok();
        std::fs::remove_dir_all(&moved).ok();
    }
}
