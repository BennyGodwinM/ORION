//! PST-04: the pressure force on each wall patch, integrated from the result field over the
//! patch's faces (`sum (p - pRef) * area * outward normal`), and its comparison with the forces
//! output OpenFOAM's force function object wrote, so the surface pressure ORION shows can be
//! checked against the solver's own integral.
//!
//! The face pressure is the owner cell's value — exactly the face value for the `zeroGradient`
//! pressure condition walls use.

use crate::forces_reader::{ForceBreakdown, ForceUnits};
use crate::poly_mesh::PolyMesh;

/// PST-04: one wall patch's integrated pressure force, in the field's units times m².
#[derive(Clone, Debug, PartialEq)]
pub struct PatchPressureForce {
    pub patch: String,
    pub force: [f64; 3],
    /// Total face area, m².
    pub area: f64,
}

/// PST-04: every wall patch's pressure force from the cell pressure `p` (one value per cell),
/// relative to `p_ref`, in patch name order. `None` when `p` has the wrong length.
pub fn pressure_forces(mesh: &PolyMesh, p: &[f64], p_ref: f64) -> Option<Vec<PatchPressureForce>> {
    if p.len() != mesh.cell_centers.len() {
        return None;
    }
    mesh.wall_faces
        .iter()
        .map(|(patch, faces)| {
            let mut force = [0.0; 3];
            let mut area = 0.0;
            for face in faces {
                let value = (p.get(face.owner_cell)? - p_ref) * face.area;
                for (f, n) in force.iter_mut().zip(face.normal) {
                    *f += value * n;
                }
                area += face.area;
            }
            Some(PatchPressureForce {
                patch: patch.clone(),
                force,
                area,
            })
        })
        .collect()
}

/// PST-04: one patch's integrated pressure force beside the forces output's pressure force,
/// both in the forces output's units.
#[derive(Clone, Debug, PartialEq)]
pub struct PressureComparison {
    pub patch: String,
    pub integrated: [f64; 3],
    pub forces_output: [f64; 3],
    /// `|integrated - forces_output| / |forces_output|`, percent; `None` when the forces output
    /// is zero.
    pub difference_percent: Option<f64>,
}

fn magnitude(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// PST-04: pairs each integrated patch force with the forces output's pressure force for the
/// same patch, scaled into the output's units (`rhoInf` for kinematic pressure). Patches the
/// forces output does not list are left out.
pub fn compare(ours: &[PatchPressureForce], breakdown: &ForceBreakdown) -> Vec<PressureComparison> {
    let scale = match breakdown.units {
        ForceUnits::ScaledByRhoInf(rho) => rho,
        ForceUnits::PerUnitDensity | ForceUnits::Newtons => 1.0,
    };
    ours.iter()
        .filter_map(|o| {
            let row = breakdown.rows.iter().find(|r| r.patch == o.patch)?;
            let integrated = o.force.map(|f| f * scale);
            let theirs = row.force.pressure;
            let diff = [
                integrated[0] - theirs[0],
                integrated[1] - theirs[1],
                integrated[2] - theirs[2],
            ];
            let reference = magnitude(theirs);
            Some(PressureComparison {
                patch: o.patch.clone(),
                integrated,
                forces_output: theirs,
                difference_percent: (reference > 0.0).then(|| 100.0 * magnitude(diff) / reference),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::poly_mesh::WallFace;

    fn face(owner_cell: usize, normal: [f64; 3], area: f64) -> WallFace {
        WallFace {
            owner_cell,
            normal,
            distance: 0.1,
            centre: [0.0; 3],
            area,
        }
    }

    /// PST-04: a closed box under uniform pressure has zero net force; a pressure difference
    /// across it gives (p_low - p_high) * area along the axis; pRef shifts nothing on a closed
    /// surface but does on an open one.
    #[test]
    fn test_pst_04_integrated_pressure_force_on_simple_surfaces() {
        let mut mesh = PolyMesh {
            cell_centers: vec![[0.0; 3]; 2],
            ..Default::default()
        };
        mesh.wall_faces.insert(
            "box".into(),
            vec![
                face(0, [-1.0, 0.0, 0.0], 2.0),
                face(1, [1.0, 0.0, 0.0], 2.0),
            ],
        );
        mesh.wall_faces
            .insert("plate".into(), vec![face(0, [0.0, 1.0, 0.0], 3.0)]);
        let forces = pressure_forces(&mesh, &[5.0, 5.0], 0.0).unwrap();
        assert_eq!(forces[0].patch, "box");
        assert_eq!(forces[0].force, [0.0, 0.0, 0.0]);
        assert_eq!(forces[0].area, 4.0);
        let forces = pressure_forces(&mesh, &[10.0, 4.0], 0.0).unwrap();
        assert_eq!(forces[0].force, [-12.0, 0.0, 0.0]);
        assert_eq!(forces[1].force, [0.0, 30.0, 0.0]);
        let shifted = pressure_forces(&mesh, &[10.0, 4.0], 1.0).unwrap();
        assert_eq!(shifted[0].force, [-12.0, 0.0, 0.0]);
        assert_eq!(shifted[1].force, [0.0, 27.0, 0.0]);
        assert!(pressure_forces(&mesh, &[1.0], 0.0).is_none());
    }

    #[test]
    fn test_pst_04_compare_scales_by_rho_inf_and_reports_percent() {
        use crate::forces_reader::{ForceMomentComponents, PatchForces};
        let ours = vec![PatchPressureForce {
            patch: "wing".into(),
            force: [1.0, 2.0, 0.0],
            area: 1.0,
        }];
        let breakdown = ForceBreakdown {
            rows: vec![PatchForces {
                patch: "wing".into(),
                force: ForceMomentComponents {
                    pressure: [1.2, 2.4, 0.0],
                    viscous: [0.5, 0.0, 0.0],
                },
                moment: ForceMomentComponents {
                    pressure: [0.0; 3],
                    viscous: [0.0; 3],
                },
            }],
            moment_centre: [0.0; 3],
            units: ForceUnits::ScaledByRhoInf(1.2),
            axes: None,
            references: None,
        };
        let rows = compare(&ours, &breakdown);
        assert_eq!(rows.len(), 1);
        assert!((rows[0].integrated[0] - 1.2).abs() < 1e-12);
        assert!(rows[0].difference_percent.unwrap() < 1e-9);
    }
}
