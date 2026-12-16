//! MSH-02, opt-in: the 3-block O-grid around a cylinder, written by `block_mesh`, meshes with
//! the real `blockMesh`, passes `checkMesh`, and its radial expansion ratio is the one in the
//! dictionary.
//!
//! Needs `blockMesh` and `checkMesh` on PATH (an OpenFOAM environment sourced). Run with
//! `cargo test -p meshing --test real_o_grid -- --ignored --nocapture`.

use meshing::block_mesh::{graded_lengths, o_grid_cylinder, radial_line, OGrid};
use std::process::Command;

#[test]
#[ignore = "needs blockMesh and checkMesh on PATH"]
fn real_msh_02_three_block_o_grid_passes_check_mesh_with_exact_grading() {
    let case = std::env::temp_dir().join(format!("orion-real-o-grid-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);
    std::fs::create_dir_all(case.join("system")).unwrap();
    std::fs::write(
        case.join("system/controlDict"),
        "FoamFile\n{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    object \
         controlDict;\n}\napplication blockMesh;\nstartFrom startTime;\nstartTime 0;\nstopAt \
         endTime;\nendTime 1;\ndeltaT 1;\nwriteControl timeStep;\nwriteInterval 1;\n\
         writePrecision 15;\n",
    )
    .unwrap();
    // checkMesh reads these; empty ones are enough.
    for (name, body) in [
        (
            "fvSchemes",
            "ddtSchemes {}\ngradSchemes {}\ndivSchemes {}\nlaplacianSchemes {}\n\
                       interpolationSchemes {}\nsnGradSchemes {}\n",
        ),
        ("fvSolution", ""),
    ] {
        std::fs::write(
            case.join("system").join(name),
            format!(
                "FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    \
                 object {name};\n}}\n{body}"
            ),
        )
        .unwrap();
    }
    let g = OGrid {
        radius: 0.5,
        outer_radius: 5.0,
        span: 0.1,
        sectors: 3,
        radial_cells: 20,
        cells_per_sector: 16,
        span_cells: 1,
        radial_grading: 12.0,
    };
    let mesh = o_grid_cylinder(&g).unwrap();
    std::fs::write(case.join("system/blockMeshDict"), mesh.dict_text()).unwrap();
    for app in ["blockMesh", "checkMesh"] {
        let out = Command::new(app).arg("-case").arg(&case).output().unwrap();
        let log = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{app} failed:\n{log}");
        if app == "checkMesh" {
            for line in log.lines().filter(|l| {
                l.contains("cells:")
                    || l.contains("Mesh OK")
                    || l.contains("***")
                    || l.contains("Max skewness")
                    || l.contains("non-orthogonality Max")
            }) {
                eprintln!("{line}");
            }
            assert!(log.contains("Mesh OK."), "checkMesh found problems:\n{log}");
            assert!(!log.contains("***"), "checkMesh flagged a check:\n{log}");
            assert!(
                log.contains(&format!("cells:            {}", 3 * 20 * 16)),
                "{log}"
            );
        }
    }
    let points = meshing::foam_files::read_points(&case.join("constant/polyMesh/points")).unwrap();
    let line = radial_line(&points, 1e-9);
    assert_eq!(line.len(), 21, "{line:?}");
    let lengths: Vec<f64> = line.windows(2).map(|w| w[1] - w[0]).collect();
    let expected = graded_lengths(4.5, 20, 12.0);
    let ratio = lengths[19] / lengths[0];
    eprintln!("radial expansion ratio in the mesh {ratio:.12}, dictionary 12");
    assert!((ratio - 12.0).abs() < 1e-9, "{ratio}");
    for (got, want) in lengths.iter().zip(&expected) {
        assert!((got - want).abs() < 1e-12, "{got} vs {want}");
    }
    let _ = std::fs::remove_dir_all(&case);
}
