//! NUM-18 on the real solver: a circular cylinder at Re = 20 (steady, laminar, symmetric) solved
//! by OpenFOAM v2406 `simpleFoam` on a mesh that is symmetric about y = 0. The force on the
//! upper half of the cylinder over the force on the lower half is within 0.5 percent of 1, and the
//! mirrored forces agree within 0.5 percent. The same mesh with a 3 degree inflow angle (not a
//! symmetric setup) must be found asymmetric.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p post-processing --test real_num18_symmetric_cylinder -- --ignored --nocapture`.

use post_processing::symmetry_check::{check_case, SymmetryPlane, DEFAULT_TOLERANCE_PERCENT};
use std::f64::consts::FRAC_PI_4;
use std::path::Path;
use std::process::Command;

const R: f64 = 0.5; // D = 1 m
const W: f64 = 20.0; // domain half width
const U: f64 = 1.0;
const RE: f64 = 20.0;
const NR: usize = 70;
const NT: usize = 30;
const Z: f64 = 0.1;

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

/// Vertex ids: inner ring 0..4 (45, 135, 225, 315 degrees counter-clockwise from the first
/// quadrant), outer ring 4..8, then the same at z = Z (+8).
fn vertices() -> Vec<[f64; 3]> {
    let a = R * FRAC_PI_4.cos();
    let inner = [(a, a), (-a, a), (-a, -a), (a, -a)];
    let outer = [(W, W), (-W, W), (-W, -W), (W, -W)];
    let mut v = Vec::new();
    for z in [0.0, Z] {
        for (x, y) in inner.iter().chain(outer.iter()) {
            v.push([*x, *y, z]);
        }
    }
    v
}

/// The grading ratio (last cell over first) that makes `n` cells with a first cell of `first`
/// cover `length`.
fn grading(first: f64, length: f64, n: usize) -> f64 {
    let (mut lo, mut hi) = (1.0001f64, 1.5f64);
    for _ in 0..200 {
        let q = (lo + hi) / 2.0;
        let total = first * (q.powi(n as i32) - 1.0) / (q - 1.0);
        if total < length {
            lo = q;
        } else {
            hi = q;
        }
    }
    ((lo + hi) / 2.0).powi(n as i32 - 1)
}

fn write_mesh(dir: &Path) {
    let pts = vertices();
    let gr = grading(0.005, W - R, NR);
    // Four blocks, one per side of the O (right, top, left, bottom), radial direction first.
    // Block k joins inner vertices (i0, i1) and the outer vertices above them.
    let ring = [(0, 1), (1, 2), (2, 3), (3, 0)];
    let mut blocks = String::new();
    for (i0, i1) in ring {
        // x1 = radial, x2 = tangential: (inner i0, outer i0, outer i1, inner i1) at both z.
        let ids = [i0, i0 + 4, i1 + 4, i1, i0 + 8, i0 + 12, i1 + 12, i1 + 8];
        blocks.push_str(&format!(
            "hex ({}) ({NR} {NT} 1) simpleGrading ({gr:.6} 1 1)\n",
            ids.map(|i| i.to_string()).join(" ")
        ));
    }
    let mut edges = String::new();
    let mids = [(0.0, R), (-R, 0.0), (0.0, -R), (R, 0.0)];
    for (k, (i0, i1)) in ring.iter().enumerate() {
        for (layer, z) in [(0usize, 0.0), (8, Z)] {
            edges.push_str(&format!(
                "arc {} {} ({} {} {z})\n",
                i0 + layer,
                i1 + layer,
                mids[k].0,
                mids[k].1
            ));
        }
    }
    // Quads are ordered so the right-hand normal points out of the fluid.
    let quad = |ids: [usize; 4], want: [f64; 3]| -> String {
        let p: Vec<[f64; 3]> = ids.iter().map(|i| pts[*i]).collect();
        let e1 = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
        let e2 = [p[2][0] - p[1][0], p[2][1] - p[1][1], p[2][2] - p[1][2]];
        let n = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        let dot: f64 = (0..3).map(|i| n[i] * want[i]).sum();
        let ids = if dot > 0.0 {
            ids
        } else {
            [ids[3], ids[2], ids[1], ids[0]]
        };
        format!("({} {} {} {})", ids[0], ids[1], ids[2], ids[3])
    };
    // The outer side of block k is vertices (i0 + 4, i1 + 4): right block (k = 0) is the
    // upper-right to upper-left side... the O's blocks are, in order, top-right to top-left
    // (top), top-left to bottom-left (left), bottom-left to bottom-right (bottom) and
    // bottom-right to top-right (right).
    let side =
        |(i0, i1): (usize, usize), want: [f64; 3]| quad([i0 + 4, i1 + 4, i1 + 12, i0 + 12], want);
    let top = side(ring[0], [0.0, 1.0, 0.0]);
    let left = side(ring[1], [-1.0, 0.0, 0.0]);
    let bottom = side(ring[2], [0.0, -1.0, 0.0]);
    let right = side(ring[3], [1.0, 0.0, 0.0]);
    let mut cyl = String::new();
    for (k, (i0, i1)) in ring.iter().enumerate() {
        let want = [-mids[k].0, -mids[k].1, 0.0];
        cyl.push_str(&quad([*i0, *i1, i1 + 8, i0 + 8], want));
        cyl.push(' ');
    }
    let mut fb = String::new();
    for (i0, i1) in ring {
        fb.push_str(&quad([i0, i0 + 4, i1 + 4, i1], [0.0, 0.0, -1.0]));
        fb.push(' ');
        fb.push_str(&quad([i0 + 8, i1 + 8, i1 + 12, i0 + 12], [0.0, 0.0, 1.0]));
        fb.push(' ');
    }
    let verts: String = pts
        .iter()
        .map(|p| format!("({} {} {})\n", p[0], p[1], p[2]))
        .collect();
    write(
        dir,
        "system/blockMeshDict",
        &format!(
            "convertToMeters 1;\nvertices\n(\n{verts});\nblocks\n(\n{blocks});\nedges\n(\n{edges});\n\
             boundary\n(\ninlet {{ type patch; faces ({left}); }}\noutlet {{ type patch; faces ({right}); }}\n\
             sides {{ type patch; faces ({top} {bottom}); }}\ncylinder {{ type wall; faces ({cyl}); }}\n\
             frontAndBack {{ type empty; faces ({fb}); }}\n);\nmergePatchPairs ();\n"
        ),
    );
}

/// The case at inflow angle `angle_deg` (0 for the symmetric setup).
fn write_case(dir: &Path, angle_deg: f64) {
    write_mesh(dir);
    write(
        dir,
        "constant/transportProperties",
        &format!(
            "transportModel Newtonian;\nnu [0 2 -1 0 0 0 0] {};\n",
            U * 2.0 * R / RE
        ),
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
        "system/controlDict",
        "application simpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\nendTime 6000;\n\
         deltaT 1;\nwriteControl timeStep;\nwriteInterval 6000;\npurgeWrite 0;\nwriteFormat ascii;\n\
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
         SIMPLE { nNonOrthogonalCorrectors 1; consistent yes; residualControl { p 1e-9; U 1e-10; } }\n\
         relaxationFactors { equations { U 0.9; \".*\" 0.9; } }\n",
    );
    let (c, s) = (
        angle_deg.to_radians().cos() * U,
        angle_deg.to_radians().sin() * U,
    );
    write(
        dir,
        "0/U",
        &format!(
            "dimensions [0 1 -1 0 0 0 0];\ninternalField uniform ({c} {s} 0);\nboundaryField\n{{\n\
             inlet {{ type fixedValue; value uniform ({c} {s} 0); }}\noutlet {{ type zeroGradient; }}\n\
             sides {{ type slip; }}\ncylinder {{ type noSlip; }}\nfrontAndBack {{ type empty; }}\n}}\n"
        ),
    );
    write(
        dir,
        "0/p",
        "dimensions [0 2 -2 0 0 0 0];\ninternalField uniform 0;\nboundaryField\n{\n\
         inlet { type zeroGradient; }\noutlet { type fixedValue; value uniform 0; }\n\
         sides { type zeroGradient; }\ncylinder { type zeroGradient; }\nfrontAndBack { type empty; }\n}\n",
    );
}

fn solve(dir: &Path, angle: f64) {
    std::fs::remove_dir_all(dir).ok();
    write_case(dir, angle);
    run(dir, "blockMesh", &[]);
    let log = run(dir, "simpleFoam", &[]);
    assert!(
        log.contains("SIMPLE solution converged"),
        "did not converge"
    );
    run(
        dir,
        "simpleFoam",
        &["-postProcess", "-func", "wallShearStress", "-latestTime"],
    );
}

/// NUM-18 — Given a steady symmetric cylinder at Re = 20 on a symmetric mesh, When the force
/// on its upper half is compared with the lower half, Then the ratio is within 0.5 percent of
/// 1; And Given the same case at a 3 degree inflow angle, Then the check finds it asymmetric.
#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_num_18_symmetric_cylinder_has_a_left_right_force_ratio_of_one() {
    let plane = SymmetryPlane::new([0.0; 3], [0.0, 1.0, 0.0]).unwrap();
    let base = std::env::temp_dir().join(format!("orion-num18-{}", std::process::id()));
    let symmetric = base.join("symmetric");
    solve(&symmetric, 0.0);
    let c = check_case(&symmetric, &[], 1.0, plane, DEFAULT_TOLERANCE_PERCENT).expect("check");
    println!("{}", c.report());
    assert!(c.viscous_included);
    assert!(
        (c.area_ratio - 1.0).abs() < 1e-9,
        "the mesh is symmetric: {}",
        c.area_ratio
    );
    assert!(
        (c.force_ratio - 1.0).abs() * 100.0 <= DEFAULT_TOLERANCE_PERCENT,
        "force ratio {}",
        c.force_ratio
    );
    assert!(c.symmetric);
    // The forces are real: a cylinder at Re 20 has a drag coefficient of about 2.05 to 2.09
    // (Tritton 1959; Dennis and Chang 1970), here per 0.1 m of depth, D = 1 m, U = 1 m/s.
    let drag = c.positive.force[0] + c.negative.force[0];
    let cd = drag / (0.5 * U * U * 2.0 * R * Z);
    println!("drag coefficient {cd:.4}");
    assert!((1.9..2.3).contains(&cd), "Cd {cd}");

    let angled = base.join("angled");
    solve(&angled, 3.0);
    let a = check_case(&angled, &[], 1.0, plane, DEFAULT_TOLERANCE_PERCENT).expect("check");
    println!("{}", a.report());
    assert!(
        !a.symmetric,
        "a 3 degree inflow angle must be found asymmetric: {}",
        a.force_ratio
    );
    assert!(a.mirrored_difference_percent > 10.0 * c.mirrored_difference_percent + 1.0);
    if std::env::var_os("ORION_KEEP_CASE").is_some() {
        println!("cases kept in {}", base.display());
    } else {
        std::fs::remove_dir_all(&base).ok();
    }
}
