//! NUM-18: a symmetry check. A body that is mirror-symmetric about a plane, in a symmetric
//! flow, must give the same force on its two halves (mirrored): the check splits the wall faces
//! by the plane, adds up each half's pressure and viscous force, and compares them. A ratio of
//! the two force magnitudes that is not within the tolerance of 1 finds a symmetric setup that
//! gave an asymmetric result (a one-sided mesh, a stray boundary condition, an unsteady wake, a
//! solver that did not converge), and the report says so.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use crate::surface_loads::{read_wall_shear_stress, surface_loads, LoadInputs, SurfaceLoads};

/// The default tolerance of the force ratio from 1, percent (NUM-18.1).
pub const DEFAULT_TOLERANCE_PERCENT: f64 = 0.5;

/// A mirror plane: a point on it and its unit normal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SymmetryPlane {
    pub point: [f64; 3],
    pub normal: [f64; 3],
}

impl SymmetryPlane {
    /// The plane through `point` with the given `normal` (any non-zero vector).
    pub fn new(point: [f64; 3], normal: [f64; 3]) -> Result<Self, String> {
        let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        if !len.is_finite() || len == 0.0 || point.iter().any(|c| !c.is_finite()) {
            return Err(
                "the symmetry plane needs a finite point and a normal with a length. Give a \
                 normal such as y and a point such as 0,0,0"
                    .to_string(),
            );
        }
        Ok(Self {
            point,
            normal: normal.map(|c| c / len),
        })
    }

    /// The signed distance of `x` from the plane, positive on the normal's side.
    pub fn distance(&self, x: [f64; 3]) -> f64 {
        (0..3)
            .map(|i| (x[i] - self.point[i]) * self.normal[i])
            .sum()
    }

    /// `v` reflected in the plane (a vector, so the point does not matter).
    pub fn mirror(&self, v: [f64; 3]) -> [f64; 3] {
        let d: f64 = (0..3).map(|i| v[i] * self.normal[i]).sum();
        [0, 1, 2].map(|i| v[i] - 2.0 * d * self.normal[i])
    }
}

/// One side of the plane.
#[derive(Clone, Debug, PartialEq)]
pub struct Half {
    pub faces: usize,
    pub area: f64,
    pub force: [f64; 3],
}

impl Half {
    pub fn magnitude(&self) -> f64 {
        let f = self.force;
        (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt()
    }
}

/// The result of the check.
#[derive(Clone, Debug, PartialEq)]
pub struct SymmetryCheck {
    pub plane: SymmetryPlane,
    /// The side the normal points to.
    pub positive: Half,
    pub negative: Half,
    /// `|F positive| / |F negative|` (1 for a symmetric result).
    pub force_ratio: f64,
    /// `|F positive - mirror(F negative)|` over the larger of the two magnitudes, percent.
    pub mirrored_difference_percent: f64,
    /// `area positive / area negative`: not 1 means the geometry or mesh is not symmetric.
    pub area_ratio: f64,
    pub tolerance_percent: f64,
    /// Whether `|force_ratio - 1|` and `mirrored_difference_percent` are both within the
    /// tolerance. The ratio of magnitudes alone misses a force that has turned (a cylinder in a
    /// slightly angled flow keeps its ratio near 1), so the mirrored difference counts too.
    pub symmetric: bool,
    /// Whether the viscous force is in the halves' forces.
    pub viscous_included: bool,
}

fn half(loads: &SurfaceLoads, plane: &SymmetryPlane, positive: bool) -> Half {
    let mut h = Half {
        faces: 0,
        area: 0.0,
        force: [0.0; 3],
    };
    for f in &loads.faces {
        if (plane.distance(f.centre) > 0.0) == positive {
            h.faces += 1;
            h.area += f.area;
            let force = f.force();
            for (total, part) in h.force.iter_mut().zip(force) {
                *total += part;
            }
        }
    }
    h
}

/// Compares the force on the two sides of `plane` (see the module text). An error names the
/// problem when one side has no wall face.
pub fn check_loads(
    loads: &SurfaceLoads,
    plane: SymmetryPlane,
    tolerance_percent: f64,
) -> Result<SymmetryCheck, String> {
    if !tolerance_percent.is_finite() || tolerance_percent < 0.0 {
        return Err("the tolerance must be a percentage of 0 or more".to_string());
    }
    let positive = half(loads, &plane, true);
    let negative = half(loads, &plane, false);
    if positive.faces == 0 || negative.faces == 0 {
        return Err(format!(
            "all {} wall faces lie on one side of the symmetry plane. Move the plane with \
             --point so that it cuts through the body, or choose another --normal",
            loads.faces.len()
        ));
    }
    let (fp, fn_) = (positive.magnitude(), negative.magnitude());
    let force_ratio = if fn_ > 0.0 { fp / fn_ } else { f64::INFINITY };
    let mirrored = plane.mirror(negative.force);
    let diff = [0, 1, 2].map(|i| positive.force[i] - mirrored[i]);
    let diff = (diff[0] * diff[0] + diff[1] * diff[1] + diff[2] * diff[2]).sqrt();
    let scale = fp.max(fn_);
    let mirrored_difference_percent = if scale > 0.0 {
        diff / scale * 100.0
    } else {
        0.0
    };
    let symmetric = fn_ > 0.0
        && (force_ratio - 1.0).abs() * 100.0 <= tolerance_percent
        && mirrored_difference_percent <= tolerance_percent;
    let area_ratio = positive.area / negative.area;
    Ok(SymmetryCheck {
        plane,
        positive,
        negative,
        force_ratio,
        mirrored_difference_percent,
        area_ratio,
        tolerance_percent,
        symmetric,
        viscous_included: loads.viscous_included,
    })
}

impl SymmetryCheck {
    /// The report: the two forces, the ratio, and a verdict. An asymmetric result names the
    /// usual causes.
    pub fn report(&self) -> String {
        let n = self.plane.normal;
        let v = |f: [f64; 3]| format!("({:.5e}, {:.5e}, {:.5e}) N", f[0], f[1], f[2]);
        let mut out = format!(
            "Symmetry check about the plane with normal ({:.3}, {:.3}, {:.3}) through ({:.4}, {:.4}, {:.4}):\n\
             \x20 Positive side: {} faces, area {:.6e} m2, force {}\n\
             \x20 Negative side: {} faces, area {:.6e} m2, force {}\n\
             \x20 Force ratio (positive / negative): {:.6} (difference from 1: {:.4} percent)\n\
             \x20 Mirrored force difference: {:.4} percent of the larger force\n\
             \x20 Area ratio: {:.6}\n",
            n[0],
            n[1],
            n[2],
            self.plane.point[0],
            self.plane.point[1],
            self.plane.point[2],
            self.positive.faces,
            self.positive.area,
            v(self.positive.force),
            self.negative.faces,
            self.negative.area,
            v(self.negative.force),
            self.force_ratio,
            (self.force_ratio - 1.0).abs() * 100.0,
            self.mirrored_difference_percent,
            self.area_ratio
        );
        if self.symmetric {
            out.push_str(&format!(
                "Symmetric: the force ratio and the mirrored force difference are within {} \
                 percent.\n",
                self.tolerance_percent
            ));
        } else {
            out.push_str(&format!(
                "ASYMMETRIC: the force ratio or the mirrored force difference is not within {} \
                 percent. A symmetric setup gave an asymmetric result. Check that the mesh and \
                 the boundary conditions are symmetric. Check that the flow is steady, as a wake \
                 that sheds vortices is not. Check that the solver converged.\n",
                self.tolerance_percent
            ));
        }
        if (self.area_ratio - 1.0).abs() > 1e-3 {
            out.push_str(
                "The two sides have different wall areas, so the geometry or the mesh is not \
                 symmetric about this plane.\n",
            );
        }
        if !self.viscous_included {
            out.push_str(
                "The forces are the pressure part only, as there is no wallShearStress field. \
                 Run 'postProcess -func wallShearStress -latestTime' for the viscous part.\n",
            );
        }
        out
    }
}

/// The check of `case_dir`'s latest result: its wall patches (all when `patches` is empty), the
/// pressure scaled by `density` for a kinematic pressure (1 for a compressible solver's Pa).
pub fn check_case(
    case_dir: &Path,
    patches: &[String],
    density: f64,
    plane: SymmetryPlane,
    tolerance_percent: f64,
) -> Result<SymmetryCheck, String> {
    let loaded = crate::case_loader::load_case(case_dir, &AtomicBool::new(false))
        .map_err(|e| format!("the case results could not be loaded ({e:?}). Run the case first"))?;
    let n = loaded.poly_mesh.cell_centers.len();
    let p = loaded.fields.scalar_values("p", n).ok_or(
        "the latest time has no pressure field p that matches the mesh. Run the case first",
    )?;
    let names: Vec<String> = if patches.is_empty() {
        loaded.poly_mesh.wall_faces.keys().cloned().collect()
    } else {
        patches.to_vec()
    };
    let scale = if loaded.fields.unit("p") == crate::derived_fields::KINEMATIC_PRESSURE_UNIT {
        density
    } else {
        1.0
    };
    let wss = read_wall_shear_stress(&case_dir.join(&loaded.time_name), &names)?;
    let loads = surface_loads(
        &loaded.poly_mesh,
        &names,
        &LoadInputs {
            p: &p,
            p_ref: 0.0,
            scale,
            wall_shear_stress: wss.as_ref(),
        },
    )?;
    check_loads(&loads, plane, tolerance_percent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface_loads::FaceLoad;

    fn face(y: f64, force: [f64; 3]) -> FaceLoad {
        FaceLoad {
            patch: "body".into(),
            centre: [0.0, y, 0.0],
            area_vector: [0.0; 3],
            area: 1.0,
            pressure_pa: 0.0,
            force_pressure: force,
            force_viscous: [0.0; 3],
        }
    }

    fn loads(faces: Vec<FaceLoad>) -> SurfaceLoads {
        SurfaceLoads {
            faces,
            viscous_included: true,
        }
    }

    fn plane_y() -> SymmetryPlane {
        SymmetryPlane::new([0.0; 3], [0.0, 3.0, 0.0]).unwrap()
    }

    #[test]
    fn test_plane_normalises_and_mirrors() {
        let p = plane_y();
        assert_eq!(p.normal, [0.0, 1.0, 0.0]);
        assert_eq!(p.mirror([2.0, 3.0, -1.0]), [2.0, -3.0, -1.0]);
        assert_eq!(p.distance([5.0, -2.0, 1.0]), -2.0);
        assert!(SymmetryPlane::new([0.0; 3], [0.0; 3]).is_err());
        assert!(SymmetryPlane::new([f64::NAN, 0.0, 0.0], [0.0, 1.0, 0.0]).is_err());
    }

    /// NUM-18: equal drag and opposite lift on the two halves is symmetric (ratio 1, mirrored
    /// difference 0); a half that carries 2 percent more is found and the report says so.
    #[test]
    fn test_num_18_symmetric_halves_pass_and_an_asymmetric_one_is_found() {
        let sym = loads(vec![
            face(1.0, [2.0, 3.0, 0.0]),
            face(-1.0, [2.0, -3.0, 0.0]),
        ]);
        let c = check_loads(&sym, plane_y(), DEFAULT_TOLERANCE_PERCENT).unwrap();
        assert!(c.symmetric);
        assert!((c.force_ratio - 1.0).abs() < 1e-12);
        assert!(c.mirrored_difference_percent < 1e-12);
        assert!(c
            .report()
            .contains("Symmetric: the force ratio and the mirrored"));

        let skew = loads(vec![
            face(1.0, [2.0, 3.06, 0.0]),
            face(-1.0, [2.0, -3.0, 0.0]),
        ]);
        let c = check_loads(&skew, plane_y(), DEFAULT_TOLERANCE_PERCENT).unwrap();
        assert!(!c.symmetric, "{c:?}");
        assert!(c.force_ratio > 1.0);
        let report = c.report();
        assert!(report.contains("ASYMMETRIC"), "{report}");
        assert!(
            report.contains("A symmetric setup gave an asymmetric result"),
            "{report}"
        );
        // A looser tolerance accepts it.
        assert!(check_loads(&skew, plane_y(), 5.0).unwrap().symmetric);
    }

    /// NUM-18: forces of equal size that have turned (ratio 1, but not mirror images) are
    /// found by the mirrored difference.
    #[test]
    fn test_num_18_a_turned_force_with_ratio_one_is_still_asymmetric() {
        let turned = loads(vec![
            face(1.0, [3.0, 2.0, 0.0]),
            face(-1.0, [2.0, -3.0, 0.0]),
        ]);
        let c = check_loads(&turned, plane_y(), DEFAULT_TOLERANCE_PERCENT).unwrap();
        assert!((c.force_ratio - 1.0).abs() < 1e-12);
        assert!(c.mirrored_difference_percent > 20.0);
        assert!(!c.symmetric);
    }

    #[test]
    fn test_num_18_a_body_on_one_side_and_a_bad_tolerance_are_refused_with_the_next_action() {
        let one_sided = loads(vec![face(1.0, [1.0, 0.0, 0.0]), face(2.0, [1.0, 0.0, 0.0])]);
        let e = check_loads(&one_sided, plane_y(), 0.5).unwrap_err();
        assert!(e.contains("Move the plane with --point"), "{e}");
        let ok = loads(vec![
            face(1.0, [1.0, 0.0, 0.0]),
            face(-1.0, [1.0, 0.0, 0.0]),
        ]);
        assert!(check_loads(&ok, plane_y(), -1.0).is_err());
    }

    #[test]
    fn test_num_18_unequal_areas_are_named() {
        let mut big = face(1.0, [1.0, 0.0, 0.0]);
        big.area = 2.0;
        let c = check_loads(
            &loads(vec![big, face(-1.0, [1.0, 0.0, 0.0])]),
            plane_y(),
            0.5,
        )
        .unwrap();
        assert!(c.report().contains("different wall areas"));
    }
}
