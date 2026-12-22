//! PHY-25 / PHY-29: deflecting a control surface in a written case before it is meshed again.
//!
//! The case's surface (`constant/triSurface/geometry.stl`, one `solid` per patch, in metres) has
//! every vertex of the named patch's solid turned about the hinge line
//! (`geometry::transform::rotation_about_line`). The feature-edge file snappyHexMesh snaps to
//! (`geometry.eMesh`) has the same points turned: a feature point is moved when its written
//! coordinates are those of a vertex of the patch, so the flap's own edges follow it while
//! points on the hinge line (shared with the fixed surface) stay where they are. Every other
//! line of both files is kept as written. Then the case's old mesh is removed
//! (`constant/polyMesh` and `processor*` folders) so the run meshes it again with the case's
//! own, unchanged meshing dictionaries.

use std::collections::HashSet;
use std::path::Path;

use crate::case_writer::FEATURE_EDGE_FILE;

/// The surface file a written case's patches are in.
pub const SURFACE_FILE: &str = "constant/triSurface/geometry.stl";

/// One control surface's hinge: the patch that moves, a point on the hinge line and its
/// direction, in the case's metres. A positive angle turns the surface right-handed about
/// `direction`.
#[derive(Clone, Debug, PartialEq)]
pub struct Hinge {
    pub patch: String,
    pub point_m: [f64; 3],
    pub direction: [f64; 3],
}

/// ADV-22: the pitch hinges of a rotor's `blades` blades. Blade k (k = 1..N) is the patch
/// `<hinge.patch>k`; its pitch axis is `hinge`'s axis turned by (k - 1) x 360 / N degrees about
/// the rotor axis (through `rotor_point_m`, direction `rotor_axis`), so one pitch angle turns every
/// blade the same way about its own axis. Fewer than 2 blades give `hinge` itself. The error
/// names the problem and the next action.
pub fn blade_hinges(
    hinge: &Hinge,
    blades: u32,
    rotor_point_m: [f64; 3],
    rotor_axis: [f64; 3],
) -> Result<Vec<Hinge>, String> {
    if blades < 2 {
        return Ok(vec![hinge.clone()]);
    }
    let add = |a: [f64; 3], b: [f64; 3]| [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
    (0..blades)
        .map(|k| {
            let turn = geometry::transform::rotation_about_line(
                rotor_point_m,
                rotor_axis,
                360.0 * f64::from(k) / f64::from(blades),
            )
            .ok_or_else(|| {
                "The rotor axis has no direction. Enter a rotor axis such as 0 0 1 in the blade \
                 pitch parameter's settings."
                    .to_string()
            })?;
            let point = turn.apply(hinge.point_m);
            let tip = turn.apply(add(hinge.point_m, hinge.direction));
            Ok(Hinge {
                patch: format!("{}{}", hinge.patch, k + 1),
                point_m: point,
                direction: [tip[0] - point[0], tip[1] - point[1], tip[2] - point[2]],
            })
        })
        .collect()
}

/// `x y z` → numbers.
fn parse3(text: &str) -> Option<[f64; 3]> {
    let v: Vec<f64> = text
        .split_whitespace()
        .map(|t| t.parse().ok())
        .collect::<Option<_>>()?;
    (v.len() == 3).then(|| [v[0], v[1], v[2]])
}

fn fmt3(p: [f64; 3]) -> String {
    format!("{} {} {}", p[0], p[1], p[2])
}

/// Turns the vertices of `patch`'s solid in an ASCII STL's text by `affine`. Returns the new
/// text, the written coordinates of every vertex it moved (before the move), and the count.
fn rotate_solid(
    text: &str,
    patch: &str,
    affine: &geometry::transform::Affine,
) -> (String, HashSet<String>, usize) {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    let mut moved = HashSet::new();
    let mut count = 0;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let ending = &line[body.len()..];
        let trimmed = body.trim_start();
        if let Some(name) = trimmed.strip_prefix("solid ") {
            inside = name.trim() == patch;
        } else if trimmed.starts_with("endsolid") {
            inside = false;
        } else if inside {
            if let Some(p) = trimmed.strip_prefix("vertex ").and_then(parse3) {
                let indent = &body[..body.len() - trimmed.len()];
                moved.insert(fmt3(p));
                count += 1;
                out.push_str(&format!("{indent}vertex {}{ending}", fmt3(affine.apply(p))));
                continue;
            }
        }
        out.push_str(line);
    }
    (out, moved, count)
}

/// Turns the `(x y z)` point lines of a featureEdgeMesh's text that are in `moved`.
fn rotate_feature_points(
    text: &str,
    moved: &HashSet<String>,
    affine: &geometry::transform::Affine,
) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let ending = &line[body.len()..];
        let inner = body
            .trim()
            .strip_prefix('(')
            .and_then(|r| r.strip_suffix(')'));
        if let Some(p) = inner.and_then(parse3) {
            if moved.contains(&fmt3(p)) {
                out.push_str(&format!("({}){ending}", fmt3(affine.apply(p))));
                continue;
            }
        }
        out.push_str(line);
    }
    out
}

/// Removes `case_dir`'s mesh (`constant/polyMesh` and every `processor*` folder) so the next
/// run meshes the case again.
pub fn remove_mesh(case_dir: &Path) -> std::io::Result<()> {
    let poly = case_dir.join("constant/polyMesh");
    if poly.exists() {
        std::fs::remove_dir_all(&poly)?;
    }
    for entry in std::fs::read_dir(case_dir)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("processor") && entry.path().is_dir() {
            std::fs::remove_dir_all(entry.path())?;
        }
    }
    Ok(())
}

/// Deflects `hinge.patch` by `degrees` in the written case at `case_dir` and removes the old
/// mesh. Returns how many surface vertices moved. The error names the problem and the next
/// action, and no path.
pub fn deflect(case_dir: &Path, hinge: &Hinge, degrees: f64) -> Result<usize, String> {
    let affine = geometry::transform::rotation_about_line(hinge.point_m, hinge.direction, degrees)
        .ok_or_else(|| {
            format!(
                "The hinge axis of '{}' has no direction or the angle {degrees} is not a number. \
                 Enter a hinge axis such as 0 1 0 in the parameter's settings.",
                hinge.patch
            )
        })?;
    let stl_path = case_dir.join(SURFACE_FILE);
    let stl = std::fs::read_to_string(&stl_path).map_err(|e| {
        format!("The case's surface file could not be read ({e}). Write the case again from Case Setup.")
    })?;
    let (new_stl, moved, count) = rotate_solid(&stl, &hinge.patch, &affine);
    if count == 0 {
        return Err(format!(
            "The surface has no patch named '{}', so it cannot be deflected. Choose one of the \
             geometry's patches as the control surface.",
            hinge.patch
        ));
    }
    let edges_path = case_dir.join("constant/triSurface").join(FEATURE_EDGE_FILE);
    let new_edges = match std::fs::read_to_string(&edges_path) {
        Ok(text) => Some(rotate_feature_points(&text, &moved, &affine)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            return Err(format!(
                "The case's feature-edge file could not be read ({e}). Write the case again \
                 from Case Setup."
            ))
        }
    };
    let write =
        |path: &Path, text: &str| {
            let tmp = path.with_extension("orion-tmp");
            std::fs::write(&tmp, text)
            .and_then(|()| std::fs::rename(&tmp, path))
            .map_err(|e| {
            format!("The deflected surface could not be written ({e}). Check the free disk space.")
        })
        };
    write(&stl_path, &new_stl)?;
    if let Some(text) = new_edges {
        write(&edges_path, &text)?;
    }
    remove_mesh(case_dir).map_err(|e| {
        format!("The case's old mesh could not be removed ({e}). Close any program using the case.")
    })?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(v: [f64; 3]) -> [f64; 3] {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        v.map(|c| c / l)
    }

    fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }

    fn vertices_of(text: &str, solid: &str) -> Vec<[f64; 3]> {
        let mut inside = false;
        let mut out = Vec::new();
        for line in text.lines() {
            let t = line.trim();
            if let Some(n) = t.strip_prefix("solid ") {
                inside = n == solid;
            } else if let (true, Some(p)) = (inside, t.strip_prefix("vertex ").and_then(parse3)) {
                out.push(p);
            }
        }
        out
    }

    fn facet(out: &mut String, a: [f64; 3], b: [f64; 3], c: [f64; 3]) {
        out.push_str("facet normal 0 0 0\n  outer loop\n");
        for p in [a, b, c] {
            out.push_str(&format!("    vertex {}\n", fmt3(p)));
        }
        out.push_str("  endloop\nendfacet\n");
    }

    /// A wing panel (z = 0, x 0..0.75) and a flap panel behind it (x 0.75..1) sharing the hinge
    /// line x = 0.75, z = 0, with the flap's edges in the feature-edge file; a meshed case.
    fn write_case(dir: &Path) {
        std::fs::create_dir_all(dir.join("constant/triSurface")).unwrap();
        std::fs::create_dir_all(dir.join("constant/polyMesh")).unwrap();
        std::fs::write(dir.join("constant/polyMesh/faces"), "x").unwrap();
        std::fs::create_dir_all(dir.join("processor0")).unwrap();
        let mut stl = "solid wing\n".to_string();
        facet(
            &mut stl,
            [0.0, 0.0, 0.0],
            [0.75, 0.0, 0.0],
            [0.75, 2.0, 0.0],
        );
        facet(&mut stl, [0.0, 0.0, 0.0], [0.75, 2.0, 0.0], [0.0, 2.0, 0.0]);
        stl.push_str("endsolid wing\nsolid flap\n");
        facet(&mut stl, [0.75, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 2.0, 0.0]);
        facet(
            &mut stl,
            [0.75, 0.0, 0.0],
            [1.0, 2.0, 0.0],
            [0.75, 2.0, 0.0],
        );
        stl.push_str("endsolid flap\n");
        std::fs::write(dir.join(SURFACE_FILE), stl).unwrap();
        std::fs::write(
            dir.join("constant/triSurface").join(FEATURE_EDGE_FILE),
            "FoamFile\n{\n}\n\n// points:\n4\n(\n(0 0 0)\n(0.75 0 0)\n(1 0 0)\n(1 2 0)\n)\n\n\
             // edges:\n3\n(\n(0 1)\n(1 2)\n(2 3)\n)\n",
        )
        .unwrap();
    }

    /// PHY-25: a 20-degree flap deflection turns the flap's surface about its hinge line: the
    /// measured angle between the flap's plane before and after is 20 degrees within 0.01;
    /// every flap point keeps its distance from the hinge; points on the hinge line, the wing
    /// and every other line stay as written; the feature points follow; the old mesh is gone.
    #[test]
    fn test_phy_25_flap_deflection_measures_twenty_degrees() {
        let dir = std::env::temp_dir().join(format!("orion-flap-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write_case(&dir);
        let before = std::fs::read_to_string(dir.join(SURFACE_FILE)).unwrap();
        let hinge = Hinge {
            patch: "flap".into(),
            point_m: [0.75, 0.0, 0.0],
            direction: [0.0, 1.0, 0.0],
        };
        // A right-handed turn about +y takes (x, z) to (x cos + z sin, -x sin + z cos) about
        // the hinge: trailing edge down.
        assert_eq!(deflect(&dir, &hinge, 20.0).unwrap(), 6);
        let after = std::fs::read_to_string(dir.join(SURFACE_FILE)).unwrap();
        assert_eq!(vertices_of(&after, "wing"), vertices_of(&before, "wing"));
        let (b, a) = (vertices_of(&before, "flap"), vertices_of(&after, "flap"));
        let normal = |v: &[[f64; 3]]| unit(cross(sub(v[1], v[0]), sub(v[2], v[0])));
        let (n0, n1) = (normal(&b), normal(&a));
        let angle = (n0[0] * n1[0] + n0[1] * n1[1] + n0[2] * n1[2])
            .clamp(-1.0, 1.0)
            .acos()
            .to_degrees();
        assert!((angle - 20.0).abs() < 0.01, "measured {angle}");
        // The trailing edge (x = 1) went down by 0.25 sin 20.
        let te = a.iter().find(|p| p[1] == 0.0 && p[0] > 0.9).unwrap();
        assert!(
            (te[2] + 0.25 * 20f64.to_radians().sin()).abs() < 1e-12,
            "{te:?}"
        );
        for (p, q) in b.iter().zip(&a) {
            let d = |v: [f64; 3]| (v[0] - 0.75).hypot(v[2]);
            assert!((d(*p) - d(*q)).abs() < 1e-12);
            if p[0] == 0.75 {
                assert!(
                    sub(*p, *q).iter().all(|c| c.abs() < 1e-15),
                    "{p:?} -> {q:?}"
                );
            }
        }
        let edges =
            std::fs::read_to_string(dir.join("constant/triSurface").join(FEATURE_EDGE_FILE))
                .unwrap();
        assert!(edges.contains("\n(0 0 0)\n"));
        assert!(!edges.contains("\n(1 0 0)\n"), "{edges}");
        assert!(edges.contains("\n(0 1)\n(1 2)\n(2 3)\n"));
        assert!(!dir.join("constant/polyMesh").exists());
        assert!(!dir.join("processor0").exists());
        assert!(deflect(
            &dir,
            &Hinge {
                patch: "slat".into(),
                ..hinge.clone()
            },
            5.0
        )
        .unwrap_err()
        .contains("no patch named 'slat'"));
        let bad = Hinge {
            direction: [0.0; 3],
            ..hinge
        };
        assert!(deflect(&dir, &bad, 5.0).unwrap_err().contains("hinge axis"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADV-22: a pitch change of 2 degrees on a 3-blade rotor turns each blade by 2 degrees
    /// about its own pitch axis (measured within 0.01 degrees), every blade the same way, and
    /// the hub points on each pitch axis stay where they were. The blades are flat plates
    /// radiating from the rotor axis (z), 120 degrees apart, each from r = 0.1 to 1.
    #[test]
    fn test_adv_22_pitch_change_turns_each_blade_about_its_own_axis() {
        let dir = std::env::temp_dir().join(format!("orion-pitch-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("constant/triSurface")).unwrap();
        let blades = 3u32;
        let plate = |k: u32| {
            let th = (360.0 * f64::from(k) / f64::from(blades)).to_radians();
            let r = [th.cos(), th.sin(), 0.0];
            let t = [-th.sin(), th.cos(), 0.0];
            // Radial span 0.1..1, chord 0.2 across (tangential), blade lying in z = 0.
            let at = |s: f64, c: f64| [r[0] * s + t[0] * c, r[1] * s + t[1] * c, 0.0];
            [at(0.1, -0.1), at(1.0, -0.1), at(1.0, 0.1), at(0.1, 0.1)]
        };
        let mut stl = String::new();
        for k in 0..blades {
            let q = plate(k);
            stl.push_str(&format!("solid blade{}\n", k + 1));
            facet(&mut stl, q[0], q[1], q[2]);
            facet(&mut stl, q[0], q[2], q[3]);
            stl.push_str(&format!("endsolid blade{}\n", k + 1));
        }
        std::fs::write(dir.join(SURFACE_FILE), &stl).unwrap();
        // The first blade lies along +x: its pitch axis is the x axis through the hub.
        let first = Hinge {
            patch: "blade".into(),
            point_m: [0.0; 3],
            direction: [1.0, 0.0, 0.0],
        };
        let hinges = blade_hinges(&first, blades, [0.0; 3], [0.0, 0.0, 1.0]).unwrap();
        assert_eq!(hinges.len(), 3);
        for h in &hinges {
            assert_eq!(deflect(&dir, h, 2.0).unwrap(), 6);
        }
        let after = std::fs::read_to_string(dir.join(SURFACE_FILE)).unwrap();
        for (k, h) in hinges.iter().enumerate() {
            let name = format!("blade{}", k + 1);
            let before_v = vertices_of(&stl, &name);
            let after_v = vertices_of(&after, &name);
            let normal = |v: &[[f64; 3]]| unit(cross(sub(v[1], v[0]), sub(v[2], v[0])));
            let (n0, n1) = (normal(&before_v), normal(&after_v));
            let angle = (n0[0] * n1[0] + n0[1] * n1[1] + n0[2] * n1[2])
                .clamp(-1.0, 1.0)
                .acos()
                .to_degrees();
            assert!((angle - 2.0).abs() < 0.01, "{name} turned {angle} degrees");
            // The turn is about the blade's own axis: the normals' change is along it, and the
            // sense is the same for every blade (right-handed about its axis).
            let along = unit(cross(n0, n1));
            let axis = unit(h.direction);
            let dot = along[0] * axis[0] + along[1] * axis[1] + along[2] * axis[2];
            assert!((dot - 1.0).abs() < 1e-9, "{name}: axis dot {dot}");
            // The inner edge is on the pitch axis' foot at the hub: points on the axis stay.
            for (p, q) in before_v.iter().zip(&after_v) {
                let cross_axis = cross(sub(*p, h.point_m), axis);
                let off = cross_axis.iter().map(|c| c * c).sum::<f64>().sqrt();
                let moved = sub(*p, *q).iter().map(|c| c * c).sum::<f64>().sqrt();
                if off < 1e-12 {
                    assert!(moved < 1e-12, "{name}: axis point moved {moved}");
                }
                // Every point keeps its distance from the axis.
                let off_after = cross(sub(*q, h.point_m), axis)
                    .iter()
                    .map(|c| c * c)
                    .sum::<f64>()
                    .sqrt();
                assert!((off - off_after).abs() < 1e-12);
            }
        }
        // One blade or none: the hinge itself; a bad rotor axis names the fix.
        assert_eq!(
            blade_hinges(&first, 1, [0.0; 3], [0.0; 3]).unwrap(),
            vec![first.clone()]
        );
        assert!(blade_hinges(&first, 3, [0.0; 3], [0.0; 3])
            .unwrap_err()
            .contains("rotor axis"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
