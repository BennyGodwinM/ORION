//! GEO-08.1: ten named face groups exported into a meshing case come out as ten correctly named
//! regions. The exported files are read back here with a plain line scan, independent of the
//! writer's own code.

use geometry::domain::DomainBox;
use geometry::patch::{PatchKind, PatchSet};
use meshing::case_writer::{write_case, LengthUnit, MeshSettings};

#[test]
fn test_geo_08_ten_face_groups_export_as_ten_named_regions() {
    let mesh = geometry::fixtures::icosphere(1.0, 1);
    assert!(
        mesh.triangles.len() >= 40,
        "the sphere has enough faces for ten groups"
    );
    let per_group = mesh.triangles.len() / 10;
    let names: Vec<String> = (0..10).map(|i| format!("group_{i}")).collect();
    let mut patches = PatchSet::default();
    for (i, name) in names.iter().enumerate() {
        let faces: Vec<u32> = (0..per_group as u32)
            .map(|f| (i * per_group) as u32 + f)
            .collect();
        let patch = patches.name_patch(&faces, name);
        assert_eq!(patch.name, *name);
    }
    for (i, patch) in patches.patches.iter_mut().enumerate() {
        patch.kind = PatchKind::ALL[i % 4];
    }
    let base = meshing::resolution_defaults::default_base_cell_size(&mesh);
    let settings = MeshSettings {
        base_cell_size: Some(base),
        base_cell_size_derived: true,
        surface_levels: meshing::resolution_defaults::default_surface_levels(&mesh, &patches, base),
        ..MeshSettings::default()
    };
    let case = std::env::temp_dir().join(format!("orion-geo08-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);
    write_case(
        &case,
        &mesh,
        LengthUnit::Metre,
        &DomainBox {
            upstream_chords: 2.0,
            downstream_chords: 4.0,
            ..DomainBox::default()
        },
        &[],
        &patches,
        [5.0, 5.0, 5.0],
        &settings,
    )
    .unwrap();

    // The exported surface: one `solid <name>` per group, each with its faces, nothing else
    // (every face is in a group, so no unnamed region).
    let stl = std::fs::read_to_string(case.join("constant/triSurface/geometry.stl")).unwrap();
    let mut regions: Vec<(String, usize)> = Vec::new();
    for line in stl.lines() {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("solid") => regions.push((words.next().unwrap().to_string(), 0)),
            Some("facet") => regions.last_mut().unwrap().1 += 1,
            _ => {}
        }
    }
    let region_names: Vec<&str> = regions.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        region_names,
        names.iter().map(String::as_str).collect::<Vec<_>>()
    );
    assert_eq!(regions.len(), 10, "GEO-08.1: correctly named regions");
    assert!(regions.iter().all(|(_, faces)| *faces == per_group));

    // snappyHexMeshDict names the same ten regions, each with its patch type.
    let dict = std::fs::read_to_string(case.join("system/snappyHexMeshDict")).unwrap();
    for (i, name) in names.iter().enumerate() {
        let kind = PatchKind::ALL[i % 4].openfoam_type();
        let block = format!("{name}\n");
        assert!(
            dict.contains(&block),
            "{name} missing from snappyHexMeshDict"
        );
        assert!(
            dict.contains(&format!(
                "{name}\n                {{\n                    level"
            )),
            "{name}: no region entry"
        );
        assert!(
            dict.contains(&format!("patchInfo {{ type {kind}; }}")),
            "{name}: {kind}"
        );
    }
    let _ = std::fs::remove_dir_all(&case);
}
