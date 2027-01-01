//! UIX-35: the query panel under the 3D view. A click in any pick mode (with no input armed to
//! take it) lists what was picked; for a cell it lists the six items the requirement names: the
//! cell's ID, the coordinates of the click, the patch of the face clicked, the cell's size
//! (volume), its mesh quality (largest non-orthogonality of its faces), and the value of every
//! loaded result field in that cell.

use crate::picking::{PickScene, Picked, Selection};
use meshing::patch_faces::BoundaryPatch;
use meshing::poly_topology::PolyTopology;

/// The six items a cell's query lists, in order (UIX-35.3 counts them).
pub const CELL_ITEMS: [ui_text::Text; 6] = [
    ui_text::text!("cell_query.cell_id"),
    ui_text::text!("cell_query.coordinates"),
    ui_text::text!("cell_query.patch"),
    ui_text::text!("cell_query.size"),
    ui_text::text!("cell_query.mesh_quality"),
    ui_text::text!("cell_query.field_values"),
];

/// The panel's heading.
pub const QUERY_HEADING: ui_text::Text = ui_text::text!("cell_query.query_heading");

/// What the panel shows when no results are loaded for this mesh.
pub const NO_RESULTS: ui_text::Text = ui_text::text!("cell_query.no_results");

/// A coordinate triple to 6 decimals in the project's unit (a micrometre in metres).
pub fn coordinates_text(p: [f64; 3], unit: &str) -> String {
    format!("({:.6}, {:.6}, {:.6}) {unit}", p[0], p[1], p[2])
        .trim_end()
        .to_string()
}

/// The patch holding boundary face `face`, or "internal face" when the face is inside the mesh.
pub fn patch_of_face(face: usize, patches: &[BoundaryPatch]) -> String {
    patches
        .iter()
        .find(|p| face >= p.start_face && face < p.start_face + p.n_faces)
        .map_or_else(
            || ui_text::tr!("cell_query.internal_face").to_string(),
            |p| p.name.clone(),
        )
}

/// The rows of the query panel for `selection`. `topology` (in the project's unit), `patches`
/// and `fields` are what is known about the mesh and its results; `fields` is `None` while no
/// results are loaded for this mesh.
pub fn rows(
    selection: &Selection,
    scene: Option<&PickScene>,
    topology: Option<&PolyTopology>,
    patches: &[BoundaryPatch],
    unit: &str,
    fields: Option<Vec<(String, String)>>,
) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut push = |label: &str, value: String| out.push((label.to_string(), value));
    match &selection.picked {
        Picked::Cell(cell) => {
            push(CELL_ITEMS[0].get(), cell.to_string());
            push(
                CELL_ITEMS[1].get(),
                selection
                    .hit
                    .map_or("unknown".to_string(), |p| coordinates_text(p, unit)),
            );
            push(
                CELL_ITEMS[2].get(),
                selection
                    .cell_face
                    .map_or("unknown".to_string(), |f| patch_of_face(f, patches)),
            );
            match topology.map(|t| t.cell_query(*cell)) {
                Some(Ok(facts)) => {
                    push(
                        CELL_ITEMS[3].get(),
                        ui_text::tr!(
                            "cell_query.volume",
                            volume = format_significant(facts.volume),
                            unit = unit
                        ),
                    );
                    push(
                        CELL_ITEMS[4].get(),
                        ui_text::tr!(
                            "cell_query.largest_non_orthogonality_faces",
                            max_non_orthogonality_deg =
                                format!("{:.2}", facts.max_non_orthogonality_deg),
                            faces = facts.faces.len()
                        ),
                    );
                }
                Some(Err(problem)) => {
                    push(
                        CELL_ITEMS[3].get(),
                        ui_text::tr!("cell_query.unavailable", problem = problem),
                    );
                    push(
                        CELL_ITEMS[4].get(),
                        ui_text::tr!("cell_query.unavailable", problem = problem),
                    );
                }
                None => {
                    push(
                        CELL_ITEMS[3].get(),
                        ui_text::tr!("cell_query.unavailable_no_mesh_loaded").to_string(),
                    );
                    push(
                        CELL_ITEMS[4].get(),
                        ui_text::tr!("cell_query.unavailable_no_mesh_loaded").to_string(),
                    );
                }
            }
            push(
                CELL_ITEMS[5].get(),
                match fields {
                    Some(values) if !values.is_empty() => values
                        .iter()
                        .map(|(name, value)| format!("{name} = {value}"))
                        .collect::<Vec<_>>()
                        .join("; "),
                    _ => NO_RESULTS.to_string(),
                },
            );
        }
        Picked::Point(p) => {
            push(
                ui_text::tr!("cell_query.coordinates"),
                coordinates_text(*p, unit),
            );
        }
        Picked::Edge { a, b } => {
            push(ui_text::tr!("cell_query.from"), coordinates_text(*a, unit));
            push(ui_text::tr!("cell_query.to"), coordinates_text(*b, unit));
            let length = (0..3).map(|i| (b[i] - a[i]).powi(2)).sum::<f64>().sqrt();
            push(
                ui_text::tr!("cell_query.length"),
                format!("{} {unit}", format_significant(length)),
            );
        }
        Picked::Face(t) => {
            push(ui_text::tr!("cell_query.face_id"), t.to_string());
            if let Some(p) = selection.hit {
                push(
                    ui_text::tr!("cell_query.coordinates"),
                    coordinates_text(p, unit),
                );
            }
            if let Some(scene) = scene {
                let part = scene
                    .part_of(*t)
                    .and_then(|i| scene.parts.get(i))
                    .map_or("none".to_string(), |p| p.name.clone());
                push(ui_text::tr!("cell_query.part"), part);
                if let Some(area) = triangle_area(scene, *t) {
                    push(
                        ui_text::tr!("cell_query.area"),
                        format!("{} {unit}²", format_significant(area)),
                    );
                }
            }
        }
        Picked::Part(i) => {
            if let Some(part) = scene.and_then(|s| s.parts.get(*i)) {
                push(ui_text::tr!("cell_query.part"), part.name.clone());
                push(
                    ui_text::tr!("cell_query.faces"),
                    part.triangles.len().to_string(),
                );
                let area: f64 = part
                    .triangles
                    .iter()
                    .filter_map(|&t| scene.and_then(|s| triangle_area(s, t)))
                    .sum();
                push(
                    ui_text::tr!("cell_query.area"),
                    format!("{} {unit}²", format_significant(area)),
                );
            }
            if let Some(p) = selection.hit {
                push(
                    ui_text::tr!("cell_query.coordinates"),
                    coordinates_text(p, unit),
                );
            }
        }
        Picked::Region {
            triangles,
            cells,
            min,
            max,
        } => {
            push(ui_text::tr!("cell_query.cells"), cells.len().to_string());
            push(
                ui_text::tr!("cell_query.surface_faces"),
                triangles.len().to_string(),
            );
            push(
                ui_text::tr!("cell_query.from"),
                coordinates_text(*min, unit),
            );
            push(ui_text::tr!("cell_query.to"), coordinates_text(*max, unit));
        }
    }
    out
}

fn triangle_area(scene: &PickScene, t: u32) -> Option<f64> {
    let tri = scene.mesh.triangles.get(t as usize)?;
    let v = |i: u32| scene.mesh.vertices[i as usize].map(f64::from);
    let (a, b, c) = (v(tri[0]), v(tri[1]), v(tri[2]));
    let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let x = [
        e1[1] * e2[2] - e1[2] * e2[1],
        e1[2] * e2[0] - e1[0] * e2[2],
        e1[0] * e2[1] - e1[1] * e2[0],
    ];
    Some(0.5 * (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt())
}

fn format_significant(v: f64) -> String {
    crate::screens::post_processing::format_significant(v)
}

/// The rows as one text block (for the panel's copy button and tests).
pub fn rows_text(rows: &[(String, String)]) -> String {
    rows.iter()
        .map(|(k, v)| format!("{k}: {v}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picking::{CellScene, PickMode};
    use std::sync::Arc;

    fn row(n: usize) -> PolyTopology {
        let (points, faces, owner, neighbour) = stub_backend::fixtures::block_row_topology(n);
        PolyTopology {
            points,
            faces,
            owner,
            neighbour,
        }
    }

    fn scene(topology: &PolyTopology) -> PickScene {
        let empty = geometry::mesh::TriangleMesh {
            vertices: Vec::new(),
            triangles: Vec::new(),
        };
        PickScene::new(empty, &[], Some(CellScene::new(Arc::new(topology.clone()))))
    }

    fn domain_patch(topology: &PolyTopology) -> Vec<BoundaryPatch> {
        vec![BoundaryPatch {
            name: "domain".to_string(),
            n_faces: topology.faces.len() - topology.neighbour.len(),
            start_face: topology.neighbour.len(),
            patch_type: "patch".to_string(),
        }]
    }

    /// UIX-35: a click on a cell lists all 6 items, with the click's coordinates exact to well
    /// under 0.001 mm, the clicked face's patch, the cell's volume and quality, and the field
    /// values of that cell as the case file holds them.
    #[test]
    fn test_uix_35_cell_query_lists_the_six_items() {
        let topology = row(6);
        let scene = scene(&topology);
        // Straight down onto the top (z = 1) face of cell 2, which spans x = 2..3.
        let selection = scene
            .pick_ray(PickMode::Cell, [2.3, 0.4, 5.0], [0.0, 0.0, -1.0])
            .unwrap();
        assert_eq!(selection.picked, Picked::Cell(2));
        let hit = selection.hit.unwrap();
        for (got, want) in hit.iter().zip([2.3, 0.4, 1.0]) {
            assert!((got - want).abs() < 1e-6, "{hit:?}");
        }
        let fields = vec![
            ("p".to_string(), "-142.3 m²/s²".to_string()),
            ("U".to_string(), "(18.1, 0.2, -0.4) m/s".to_string()),
        ];
        let rows = rows(
            &selection,
            Some(&scene),
            Some(&topology),
            &domain_patch(&topology),
            "m",
            Some(fields),
        );
        let labels: Vec<&str> = rows.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(labels, CELL_ITEMS);
        let text = rows_text(&rows);
        assert!(text.contains("Cell ID: 2"), "{text}");
        assert!(
            text.contains("Coordinates: (2.300000, 0.400000, 1.000000) m"),
            "{text}"
        );
        assert!(text.contains("Patch: domain"), "{text}");
        assert!(text.contains("Size: volume 1 m³"), "{text}");
        assert!(
            text.contains("Mesh quality: largest non-orthogonality 0.00° (6 faces)"),
            "{text}"
        );
        assert!(
            text.contains("Field values: p = -142.3 m²/s²; U = (18.1, 0.2, -0.4) m/s"),
            "{text}"
        );

        // With no results loaded the field item says so and what to do.
        let rows = super::rows(&selection, Some(&scene), Some(&topology), &[], "m", None);
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[5].1, NO_RESULTS);
        assert_eq!(
            rows[2].1, "internal face",
            "no boundary file: no patch known"
        );
    }

    /// UIX-35.4 (timing): building a cell's query on a 10-million-cell mesh. Run in release:
    /// `cargo test --release -p app --lib uix_35_query_time -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn test_uix_35_query_time_on_ten_million_cells() {
        let topology = row(10_000_000);
        let began = std::time::Instant::now();
        let facts = topology.cell_query(5_000_000).unwrap();
        let took = began.elapsed();
        println!("cell query on 10M cells: {took:?}");
        assert!((facts.volume - 1.0).abs() < 1e-9);
        assert!(took < std::time::Duration::from_millis(200), "{took:?}");
    }
}
