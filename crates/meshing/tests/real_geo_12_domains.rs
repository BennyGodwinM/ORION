//! GEO-12, opt-in: the box, cylinder and half-space domains `write_case` writes mesh with the
//! real `blockMesh` and pass `checkMesh`.
//!
//! Needs `blockMesh` and `checkMesh` on PATH (an OpenFOAM environment sourced). Run with
//! `cargo test -p meshing --test real_geo_12_domains -- --ignored --nocapture`.

use geometry::domain::{DomainBox, DomainShape};
use geometry::mesh::TriangleMesh;
use geometry::patch::PatchSet;
use meshing::case_writer::{write_case, LengthUnit, MeshSettings};
use std::process::Command;

fn body() -> TriangleMesh {
    // A closed unit-ish box (12 triangles), 2 x 1 x 1.
    let v = |x, y, z| [x, y, z];
    TriangleMesh {
        vertices: vec![
            v(0.0, 0.0, 0.0),
            v(2.0, 0.0, 0.0),
            v(2.0, 1.0, 0.0),
            v(0.0, 1.0, 0.0),
            v(0.0, 0.0, 1.0),
            v(2.0, 0.0, 1.0),
            v(2.0, 1.0, 1.0),
            v(0.0, 1.0, 1.0),
        ],
        triangles: vec![
            [0, 3, 2],
            [0, 2, 1],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [1, 2, 6],
            [1, 6, 5],
            [2, 3, 7],
            [2, 7, 6],
            [3, 0, 4],
            [3, 4, 7],
        ],
    }
}

#[test]
#[ignore = "needs blockMesh and checkMesh on PATH"]
fn real_geo_12_each_domain_shape_meshes_and_passes_check_mesh() {
    for (label, shape) in [
        ("box", DomainShape::Box),
        ("cylinder", DomainShape::Cylinder),
        ("half", DomainShape::HalfSpace),
    ] {
        let case =
            std::env::temp_dir().join(format!("orion-real-geo12-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&case);
        let mesh = body();
        let patches = PatchSet::default();
        let base = meshing::resolution_defaults::default_base_cell_size(&mesh);
        let settings = MeshSettings {
            base_cell_size: Some(base),
            base_cell_size_derived: true,
            surface_levels: meshing::resolution_defaults::default_surface_levels(
                &mesh, &patches, base,
            ),
            ..MeshSettings::default()
        };
        let domain = DomainBox {
            upstream_chords: 2.0,
            downstream_chords: 4.0,
            shape,
        };
        write_case(
            &case,
            &mesh,
            LengthUnit::Metre,
            &domain,
            &[],
            &patches,
            [-1.0, 0.5, 0.5],
            &settings,
        )
        .unwrap();
        for app in ["blockMesh", "checkMesh"] {
            let out = Command::new(app).arg("-case").arg(&case).output().unwrap();
            let log = String::from_utf8_lossy(&out.stdout);
            assert!(out.status.success(), "{label}: {app} failed:\n{log}");
            if app == "checkMesh" {
                assert!(log.contains("Mesh OK"), "{label}: {log}");
            }
        }
        let _ = std::fs::remove_dir_all(&case);
    }
}
