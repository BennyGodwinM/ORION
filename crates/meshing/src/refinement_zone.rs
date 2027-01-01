//! MSH-10 refinement zones (TOR-02-MJCfHfs, TOR-02-5mrbAla, TOR-02-vxorSeC): a box, sphere,
//! cylinder, or closed surface, each refined to its own level. Every length is in the project's
//! length unit; `case_writer` converts to metres when it writes the dict (issue #38).
//!
//! Security: nothing here that came from the user reaches `snappyHexMeshDict` as text. Zones are
//! written under generated keys (`zone<i>`), coordinates as validated finite numbers, and a
//! closed surface's STL is re-parsed and re-written under a generated file name.

use crate::case_writer::MAX_SURFACE_LEVEL;
use geometry::mesh::TriangleMesh;
use std::path::{Path, PathBuf};

/// The level a refinement box added on the Geometry Workspace is shown with — labelled
/// "Default: 2" on S-02 until the user edits it (TOR-02-5mrbAla). It is never applied unseen.
pub const DEFAULT_BOX_ZONE_LEVEL: u32 = 2;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ZoneShape {
    Box {
        min: [f64; 3],
        max: [f64; 3],
    },
    Sphere {
        centre: [f64; 3],
        radius: f64,
    },
    Cylinder {
        point1: [f64; 3],
        point2: [f64; 3],
        radius: f64,
    },
    /// A closed (watertight) STL surface; cells inside it are refined.
    ClosedSurface {
        source: PathBuf,
    },
}

impl ZoneShape {
    /// The shape's name as S-02 shows it ("Box", "Sphere", …) — also the first word of a
    /// zone's display name ("Box 1").
    pub fn kind_label(&self) -> &'static str {
        match self {
            ZoneShape::Box { .. } => ui_text::tr!("meshing.refinement_zone.box"),
            ZoneShape::Sphere { .. } => ui_text::tr!("meshing.refinement_zone.sphere"),
            ZoneShape::Cylinder { .. } => ui_text::tr!("meshing.refinement_zone.cylinder"),
            ZoneShape::ClosedSurface { .. } => {
                ui_text::tr!("meshing.refinement_zone.closed_surface")
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RefinementZone {
    pub shape: ZoneShape,
    /// The refinement level for cells inside the zone (0–`MAX_SURFACE_LEVEL`).
    pub level: u32,
}

/// Which input a zone problem belongs next to on S-02.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoneField {
    Level,
    Radius,
    Coordinates,
    /// Shown as a screen-level message rather than next to one field (the not-closed surface
    /// and outside-the-domain cases).
    Zone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZoneProblem {
    pub field: ZoneField,
    pub message: String,
}

impl ZoneProblem {
    fn new(field: ZoneField, message: impl Into<String>) -> Self {
        Self {
            field,
            message: message.into(),
        }
    }
}

/// "Box 1", "Sphere 2", … — the n-th zone of its kind, counted in list order. Display only: the
/// dict uses generated keys.
pub fn display_name(zones: &[RefinementZone], index: usize) -> String {
    let kind = zones[index].shape.kind_label();
    let n = zones[..=index]
        .iter()
        .filter(|z| z.shape.kind_label() == kind)
        .count();
    format!("{kind} {n}")
}

/// TOR-02-vxorSeC: the level message every zone shares.
pub fn level_problem(name: &str) -> String {
    ui_text::tr!(
        "meshing.refinement_zone.refinement_level_for_zone_must_be",
        name = name,
        MAX_SURFACE_LEVEL = MAX_SURFACE_LEVEL
    )
}

pub const SPHERE_RADIUS_PROBLEM: ui_text::Text =
    ui_text::text!("meshing.refinement_zone.sphere_radius_problem");
pub const CYLINDER_RADIUS_PROBLEM: ui_text::Text =
    ui_text::text!("meshing.refinement_zone.cylinder_radius_problem");
pub const NOT_CLOSED_PROBLEM: ui_text::Text =
    ui_text::text!("meshing.refinement_zone.not_closed_problem");
pub const OUTSIDE_DOMAIN_PROBLEM: ui_text::Text =
    ui_text::text!("meshing.refinement_zone.outside_domain_problem");

fn finite3(p: &[f64; 3]) -> bool {
    p.iter().all(|c| c.is_finite())
}

/// Reads a closed-surface zone's STL and checks it is watertight. The mesh is in the file's own
/// numbers, which are taken to be in the project's length unit (the same rule as the imported
/// geometry).
pub fn load_closed_surface(source: &Path) -> Result<TriangleMesh, ZoneProblem> {
    let mesh = geometry::stl::parse(source).map_err(|e| {
        ZoneProblem::new(
            ZoneField::Zone,
            ui_text::tr!(
                "meshing.refinement_zone.could_not_read_the_refinement_zone",
                e = e
            ),
        )
    })?;
    if mesh.triangles.is_empty() || !geometry::watertight::open_edge_loops(&mesh).is_empty() {
        return Err(ZoneProblem::new(ZoneField::Zone, NOT_CLOSED_PROBLEM));
    }
    Ok(mesh)
}

impl RefinementZone {
    /// The zone's axis-aligned bounds (project unit). A closed surface needs its mesh.
    pub fn bounds(&self, surface: Option<&TriangleMesh>) -> Option<([f64; 3], [f64; 3])> {
        match &self.shape {
            ZoneShape::Box { min, max } => Some((*min, *max)),
            ZoneShape::Sphere { centre, radius } => Some((
                [centre[0] - radius, centre[1] - radius, centre[2] - radius],
                [centre[0] + radius, centre[1] + radius, centre[2] + radius],
            )),
            ZoneShape::Cylinder {
                point1,
                point2,
                radius,
            } => {
                let mut min = [0.0; 3];
                let mut max = [0.0; 3];
                for a in 0..3 {
                    min[a] = point1[a].min(point2[a]) - radius;
                    max[a] = point1[a].max(point2[a]) + radius;
                }
                Some((min, max))
            }
            ZoneShape::ClosedSurface { .. } => {
                let bbox = surface?.bounding_box();
                Some((bbox.min.map(f64::from), bbox.max.map(f64::from)))
            }
        }
    }

    /// TOR-02-vxorSeC: everything that would make the zone unmeshable, named with its fix.
    /// `name` is the display name; `domain` the domain box bounds in the project unit. Returns
    /// the loaded surface for a closed-surface zone so the caller need not read it twice.
    pub fn validate(
        &self,
        name: &str,
        domain: ([f64; 3], [f64; 3]),
    ) -> Result<Option<TriangleMesh>, ZoneProblem> {
        if self.level > MAX_SURFACE_LEVEL {
            return Err(ZoneProblem::new(ZoneField::Level, level_problem(name)));
        }
        let mut surface = None;
        match &self.shape {
            ZoneShape::Box { min, max } => {
                if !finite3(min) || !finite3(max) {
                    return Err(ZoneProblem::new(
                        ZoneField::Coordinates,
                        ui_text::tr!("meshing.refinement_zone.box_corners_must_be_numbers_enter"),
                    ));
                }
                if (0..3).any(|a| min[a] >= max[a]) {
                    return Err(ZoneProblem::new(
                        ZoneField::Coordinates,
                        ui_text::tr!("meshing.refinement_zone.box_min_must_be_below_max"),
                    ));
                }
            }
            ZoneShape::Sphere { centre, radius } => {
                if !finite3(centre) {
                    return Err(ZoneProblem::new(
                        ZoneField::Coordinates,
                        ui_text::tr!("meshing.refinement_zone.sphere_centre_must_be_numbers_enter"),
                    ));
                }
                if !(radius.is_finite() && *radius > 0.0) {
                    return Err(ZoneProblem::new(ZoneField::Radius, SPHERE_RADIUS_PROBLEM));
                }
            }
            ZoneShape::Cylinder {
                point1,
                point2,
                radius,
            } => {
                if !finite3(point1) || !finite3(point2) {
                    return Err(ZoneProblem::new(
                        ZoneField::Coordinates,
                        ui_text::tr!(
                            "meshing.refinement_zone.cylinder_axis_points_must_be_numbers"
                        ),
                    ));
                }
                if !(radius.is_finite() && *radius > 0.0) {
                    return Err(ZoneProblem::new(ZoneField::Radius, CYLINDER_RADIUS_PROBLEM));
                }
                if point1 == point2 {
                    return Err(ZoneProblem::new(
                        ZoneField::Coordinates,
                        ui_text::tr!("meshing.refinement_zone.cylinder_axis_has_zero_length_its"),
                    ));
                }
            }
            ZoneShape::ClosedSurface { source } => {
                surface = Some(load_closed_surface(source)?);
            }
        }
        let (min, max) = self
            .bounds(surface.as_ref())
            .expect("bounds exist once the surface is loaded");
        let (dmin, dmax) = domain;
        let overlaps = (0..3).all(|a| min[a] < dmax[a] && max[a] > dmin[a]);
        if !overlaps {
            return Err(ZoneProblem::new(ZoneField::Zone, OUTSIDE_DOMAIN_PROBLEM));
        }
        Ok(surface)
    }

    /// Whether `point` (project unit) lies inside the zone — used by the real-solver
    /// measurement to pick the cells a zone should have refined. A closed surface uses its
    /// bounds (the reference zone is an axis-aligned cube, where the two agree).
    pub fn contains(&self, point: [f64; 3], surface: Option<&TriangleMesh>) -> bool {
        match &self.shape {
            ZoneShape::Box { min, max } => (0..3).all(|a| point[a] >= min[a] && point[a] <= max[a]),
            ZoneShape::Sphere { centre, radius } => {
                let d2: f64 = (0..3).map(|a| (point[a] - centre[a]).powi(2)).sum();
                d2 <= radius * radius
            }
            ZoneShape::Cylinder {
                point1,
                point2,
                radius,
            } => {
                let axis = [
                    point2[0] - point1[0],
                    point2[1] - point1[1],
                    point2[2] - point1[2],
                ];
                let len2: f64 = axis.iter().map(|c| c * c).sum();
                let rel = [
                    point[0] - point1[0],
                    point[1] - point1[1],
                    point[2] - point1[2],
                ];
                let t = (0..3).map(|a| rel[a] * axis[a]).sum::<f64>() / len2;
                if !(0.0..=1.0).contains(&t) {
                    return false;
                }
                let d2: f64 = (0..3).map(|a| (rel[a] - t * axis[a]).powi(2)).sum();
                d2 <= radius * radius
            }
            ZoneShape::ClosedSurface { .. } => match self.bounds(surface) {
                Some((min, max)) => (0..3).all(|a| point[a] >= min[a] && point[a] <= max[a]),
                None => false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The wing box reference case's domain (docs/requirements/fixtures/wing-box.md).
    const DOMAIN: ([f64; 3], [f64; 3]) =
        ([-10000.0, -10000.0, -10000.0], [21000.0, 10100.0, 10200.0]);

    fn zone(shape: ZoneShape, level: u32) -> RefinementZone {
        RefinementZone { shape, level }
    }

    fn temp_stl(name: &str, text: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("orion-zone-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("surface.stl");
        std::fs::write(&path, text).unwrap();
        path
    }

    fn tetra_stl(open: bool) -> String {
        let mut facets = vec![
            "0 0 0|1000 0 0|0 1000 0",
            "0 0 0|0 0 1000|1000 0 0",
            "0 0 0|0 1000 0|0 0 1000",
            "1000 0 0|0 0 1000|0 1000 0",
        ];
        if open {
            facets.pop();
        }
        let mut s = String::from("solid t\n");
        for f in facets {
            s.push_str("facet normal 0 0 0\nouter loop\n");
            for v in f.split('|') {
                s.push_str(&format!("vertex {v}\n"));
            }
            s.push_str("endloop\nendfacet\n");
        }
        s.push_str("endsolid t\n");
        s
    }

    /// TOR-02-vxorSeC: a zone level of 11 is rejected next to that zone's Level field with the
    /// exact text naming the zone.
    #[test]
    fn test_tor_02_vxorsec_level_11_rejected_with_zone_name() {
        let z = zone(
            ZoneShape::Box {
                min: [3000.0, -1000.0, -1000.0],
                max: [5000.0, 1000.0, 1000.0],
            },
            11,
        );
        let err = z.validate("Box 1", DOMAIN).unwrap_err();
        assert_eq!(err.field, ZoneField::Level);
        assert_eq!(
            err.message,
            "Refinement level for zone 'Box 1' must be from 0 to 10. Enter a level from 0 to 10."
        );
    }

    /// TOR-02-vxorSeC: a sphere of radius 0 is rejected next to its Radius field.
    #[test]
    fn test_tor_02_vxorsec_sphere_radius_zero_rejected() {
        let z = zone(
            ZoneShape::Sphere {
                centre: [-3000.0, 0.0, 0.0],
                radius: 0.0,
            },
            3,
        );
        let err = z.validate("Sphere 1", DOMAIN).unwrap_err();
        assert_eq!(err.field, ZoneField::Radius);
        assert_eq!(
            err.message,
            "Sphere radius must be greater than 0. Enter a positive radius."
        );
    }

    /// TOR-02-vxorSeC: a closed-surface zone from an STL with open edges is rejected.
    #[test]
    fn test_tor_02_vxorsec_open_surface_rejected() {
        let path = temp_stl("open", &tetra_stl(true));
        let z = zone(ZoneShape::ClosedSurface { source: path }, 1);
        let err = z.validate("Closed surface 1", DOMAIN).unwrap_err();
        assert_eq!(err.field, ZoneField::Zone);
        assert_eq!(
            err.message,
            "Cannot use this surface as a refinement zone: it is not closed. Repair it on the \
             Geometry Workspace or choose a closed surface."
        );
    }

    /// A closed STL is accepted and returned for writing.
    #[test]
    fn test_closed_surface_accepted() {
        let path = temp_stl("closed", &tetra_stl(false));
        let z = zone(ZoneShape::ClosedSurface { source: path }, 1);
        let surface = z.validate("Closed surface 1", DOMAIN).unwrap();
        assert_eq!(surface.unwrap().triangles.len(), 4);
    }

    /// TOR-02-vxorSeC: a box wholly outside the domain is rejected.
    #[test]
    fn test_tor_02_vxorsec_box_outside_domain_rejected() {
        let z = zone(
            ZoneShape::Box {
                min: [30000.0, 0.0, 0.0],
                max: [31000.0, 100.0, 100.0],
            },
            2,
        );
        let err = z.validate("Box 1", DOMAIN).unwrap_err();
        assert_eq!(err.field, ZoneField::Zone);
        assert_eq!(
            err.message,
            "This refinement zone lies outside the domain, so it would refine no cells. Move it \
             inside the domain box or remove it."
        );
    }

    #[test]
    fn test_display_names_count_per_kind() {
        let zones = vec![
            zone(
                ZoneShape::Box {
                    min: [0.0; 3],
                    max: [1.0; 3],
                },
                1,
            ),
            zone(
                ZoneShape::Sphere {
                    centre: [0.0; 3],
                    radius: 1.0,
                },
                1,
            ),
            zone(
                ZoneShape::Box {
                    min: [0.0; 3],
                    max: [1.0; 3],
                },
                1,
            ),
        ];
        assert_eq!(display_name(&zones, 0), "Box 1");
        assert_eq!(display_name(&zones, 1), "Sphere 1");
        assert_eq!(display_name(&zones, 2), "Box 2");
    }

    #[test]
    fn test_contains_each_shape() {
        let b = zone(
            ZoneShape::Box {
                min: [3000.0, -1000.0, -1000.0],
                max: [5000.0, 1000.0, 1000.0],
            },
            2,
        );
        assert!(b.contains([4000.0, 0.0, 0.0], None));
        assert!(!b.contains([2000.0, 0.0, 0.0], None));
        let s = zone(
            ZoneShape::Sphere {
                centre: [-3000.0, 0.0, 0.0],
                radius: 1000.0,
            },
            3,
        );
        assert!(s.contains([-3000.0, 900.0, 0.0], None));
        assert!(!s.contains([-3000.0, 800.0, 800.0], None));
        let c = zone(
            ZoneShape::Cylinder {
                point1: [8000.0, 0.0, 0.0],
                point2: [10000.0, 0.0, 0.0],
                radius: 800.0,
            },
            2,
        );
        assert!(c.contains([9000.0, 700.0, 0.0], None));
        assert!(!c.contains([10500.0, 0.0, 0.0], None));
        assert!(!c.contains([9000.0, 600.0, 600.0], None));
    }
}
