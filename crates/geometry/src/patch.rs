//! Named patches: a patch is a user-named group of face (triangle) indices.
//! TOR-01-38BVSPM / TOR-01-HVR247g.

use crate::mesh::TriangleMesh;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Patch {
    pub name: String,
    pub face_indices: Vec<u32>,
    /// GEO-08: what the patch is in the flow. A project saved before patch types existed reads
    /// every patch as a wall, which is what the mesher made of them then.
    #[serde(default)]
    pub kind: PatchKind,
}

/// GEO-08: the type the user gives a named patch — written into `snappyHexMeshDict` as the
/// region's `patchInfo` type, and the role the Case Setup wizard starts it with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PatchKind {
    #[default]
    Wall,
    Inlet,
    Outlet,
    Symmetry,
}

impl PatchKind {
    pub const ALL: [PatchKind; 4] = [
        PatchKind::Wall,
        PatchKind::Inlet,
        PatchKind::Outlet,
        PatchKind::Symmetry,
    ];

    /// The name shown on screen.
    pub fn label(self) -> &'static str {
        match self {
            PatchKind::Wall => ui_text::tr!("geometry.patch.wall"),
            PatchKind::Inlet => ui_text::tr!("geometry.patch.inlet"),
            PatchKind::Outlet => ui_text::tr!("geometry.patch.outlet"),
            PatchKind::Symmetry => ui_text::tr!("geometry.patch.symmetry"),
        }
    }

    /// The OpenFOAM patch type the mesh gets: an inlet or outlet is a plain `patch` (its
    /// boundary conditions make it one), a symmetry patch the `symmetry` constraint type.
    pub fn openfoam_type(self) -> &'static str {
        match self {
            PatchKind::Wall => "wall",
            PatchKind::Inlet | PatchKind::Outlet => "patch",
            PatchKind::Symmetry => "symmetry",
        }
    }

    /// Only walls get boundary layers.
    pub fn has_layers(self) -> bool {
        self == PatchKind::Wall
    }
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PatchSet {
    pub patches: Vec<Patch>,
}

impl PatchSet {
    /// Names the given selection (a clicked face, or a box-selected region) as a new patch.
    pub fn name_patch(&mut self, selected: &[u32], name: &str) -> &Patch {
        self.patches.push(Patch {
            name: name.to_string(),
            face_indices: selected.to_vec(),
            kind: PatchKind::default(),
        });
        self.patches.last().unwrap()
    }
}

/// Faces whose centroid, projected orthographically onto the (`u_axis`, `v_axis`) plane, lies
/// inside the rectangle `[min, max]` (model coordinates, inclusive). TOR-01-HVR247g.
pub fn faces_in_box(
    mesh: &TriangleMesh,
    u_axis: usize,
    v_axis: usize,
    min: [f32; 2],
    max: [f32; 2],
) -> Vec<u32> {
    mesh.triangles
        .iter()
        .enumerate()
        .filter_map(|(i, tri)| {
            let c = mesh.triangle_centroid(tri);
            let (u, v) = (c[u_axis], c[v_axis]);
            (u >= min[0] && u <= max[0] && v >= min[1] && v <= max[1]).then_some(i as u32)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TOR-01-HVR247g: a box drawn around one of two spatially separate clusters selects
    /// exactly that cluster's faces, regardless of how their indices are interleaved.
    #[test]
    fn test_box_select_picks_faces_by_position() {
        let mut mesh = TriangleMesh::default();
        for i in 0..10u32 {
            // Even faces near x=0, odd faces near x=100 — index order says nothing about place.
            let x = if i % 2 == 0 { 0.0 } else { 100.0 };
            let y = i as f32;
            let base = mesh.vertices.len() as u32;
            mesh.vertices.push([x, y, 0.0]);
            mesh.vertices.push([x + 1.0, y, 0.0]);
            mesh.vertices.push([x, y + 0.5, 0.0]);
            mesh.triangles.push([base, base + 1, base + 2]);
        }

        let selected = faces_in_box(&mesh, 0, 1, [-1.0, -1.0], [5.0, 20.0]);

        assert_eq!(selected, vec![0, 2, 4, 6, 8]);
    }

    /// TOR-01-38BVSPM: naming a single selected face produces a patch with exactly that one
    /// face.
    #[test]
    fn test_name_single_selection_as_patch() {
        let mut patches = PatchSet::default();
        patches.name_patch(&[42], "inlet");
        assert_eq!(patches.patches.len(), 1);
        assert_eq!(patches.patches[0].name, "inlet");
        assert_eq!(patches.patches[0].face_indices, vec![42]);
    }

    /// TOR-01-HVR247g: a box-selected set of faces names one patch with exactly that count.
    #[test]
    fn test_name_range_selection_as_one_patch() {
        let mut patches = PatchSet::default();
        let box_selected: Vec<u32> = (100..150).collect(); // 50 faces
        patches.name_patch(&box_selected, "wing");
        assert_eq!(patches.patches.len(), 1);
        assert_eq!(patches.patches[0].face_indices.len(), 50);
    }

    /// GEO-08: a patch saved before patch types existed reads as a wall; each type maps to its
    /// OpenFOAM patch type.
    #[test]
    fn patch_kinds_default_to_wall_and_map_to_openfoam_types() {
        let old: Patch = serde_json::from_str(r#"{"name":"wing","face_indices":[1]}"#).unwrap();
        assert_eq!(old.kind, PatchKind::Wall);
        let types: Vec<_> = PatchKind::ALL.iter().map(|k| k.openfoam_type()).collect();
        assert_eq!(types, ["wall", "patch", "patch", "symmetry"]);
        assert!(PatchKind::Wall.has_layers() && !PatchKind::Inlet.has_layers());
    }
}
