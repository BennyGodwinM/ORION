//! ADV-27 / MIL-11: the surface loads of a solved case as a structural tool can read them, and
//! the same loads summed into sectional loads along a span or body axis.
//!
//! Per wall face the force is the pressure traction on the face, `(p - pRef) * rho * A * n`
//! with `n` the unit normal pointing out of the fluid (into the body) — the convention of
//! PST-04 (`surface_pressure`) and of OpenFOAM's `forces` function object — plus, when the time
//! directory holds a `wallShearStress` field, the viscous traction. `rho` is the freestream
//! density for a kinematic (incompressible) pressure and 1 for a pressure in pascals.
//!
//! Every strip sum is the sum of face values, so the sectional loads add up to the total to
//! rounding error by construction; `sectional_loads` still checks it.

use std::collections::BTreeMap;
use std::path::Path;

use crate::poly_mesh::PolyMesh;

/// The sign that turns a `wallShearStress` value (the stress the wall puts on the fluid, as
/// OpenFOAM v2406 writes it) into the viscous force on the body: the force on the body is
/// `-wallShearStress * area` (verified against the forces function object's viscous force).
pub const VISCOUS_SIGN: f64 = -1.0;

/// One wall face's load, SI units.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceLoad {
    pub patch: String,
    /// Face centre, m.
    pub centre: [f64; 3],
    /// Area vector (unit normal out of the fluid times area), m².
    pub area_vector: [f64; 3],
    pub area: f64,
    /// `(p - pRef) * rho`, Pa.
    pub pressure_pa: f64,
    pub force_pressure: [f64; 3],
    pub force_viscous: [f64; 3],
}

impl FaceLoad {
    pub fn force(&self) -> [f64; 3] {
        add(self.force_pressure, self.force_viscous)
    }
}

/// The face loads of the chosen wall patches.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceLoads {
    pub faces: Vec<FaceLoad>,
    /// Whether the viscous traction is in the face forces (a `wallShearStress` field was found).
    pub viscous_included: bool,
}

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The inputs `surface_loads` needs besides the mesh.
pub struct LoadInputs<'a> {
    /// Cell pressure, one value per cell, in the field's own units.
    pub p: &'a [f64],
    pub p_ref: f64,
    /// Multiplies the pressure (and wall shear stress) into SI: `rhoInf` for a kinematic
    /// pressure, 1 for pascals.
    pub scale: f64,
    /// Per patch, the `wallShearStress` value of each face (the patch's face order).
    pub wall_shear_stress: Option<&'a BTreeMap<String, Vec<[f64; 3]>>>,
}

/// The face loads of `patches` (all wall patches when empty). Errors name the problem and the
/// next action; an unknown patch lists the wall patches there are.
pub fn surface_loads(
    mesh: &PolyMesh,
    patches: &[String],
    inputs: &LoadInputs,
) -> Result<SurfaceLoads, String> {
    if inputs.p.len() != mesh.cell_centers.len() {
        return Err(ui_text::tr!(
            "post_processing.surface_loads.the_pressure_field_does_not_match"
        )
        .into());
    }
    let names: Vec<String> = if patches.is_empty() {
        mesh.wall_faces.keys().cloned().collect()
    } else {
        patches.to_vec()
    };
    if names.is_empty() {
        return Err(
            ui_text::tr!("post_processing.surface_loads.the_case_has_no_wall_patch").into(),
        );
    }
    let mut faces = Vec::new();
    for name in &names {
        let wall = mesh.wall_faces.get(name).ok_or_else(|| {
            let have: Vec<&str> = mesh.wall_faces.keys().map(String::as_str).collect();
            ui_text::tr!(
                "post_processing.surface_loads.is_not_a_wall_patch_of",
                name = name,
                have = have.join(", ")
            )
        })?;
        let shear = inputs
            .wall_shear_stress
            .and_then(|m| m.get(name))
            .filter(|s| s.len() == wall.len());
        if inputs.wall_shear_stress.is_some() && shear.is_none() {
            return Err(ui_text::tr!(
                "post_processing.surface_loads.the_wallshearstress_field_has_no_matching",
                name = name
            ));
        }
        for (i, f) in wall.iter().enumerate() {
            let p = inputs.p.get(f.owner_cell).ok_or(ui_text::tr!(
                "post_processing.surface_loads.a_wall_face_has_an_owner"
            ))?;
            let pressure_pa = (p - inputs.p_ref) * inputs.scale;
            let area_vector = f.normal.map(|n| n * f.area);
            let force_pressure = area_vector.map(|a| a * pressure_pa);
            let force_viscous = shear.map_or([0.0; 3], |s| {
                s[i].map(|t| VISCOUS_SIGN * t * inputs.scale * f.area)
            });
            faces.push(FaceLoad {
                patch: name.clone(),
                centre: f.centre,
                area_vector,
                area: f.area,
                pressure_pa,
                force_pressure,
                force_viscous,
            });
        }
    }
    Ok(SurfaceLoads {
        faces,
        viscous_included: inputs.wall_shear_stress.is_some(),
    })
}

impl SurfaceLoads {
    /// Σ face pressure forces, N.
    pub fn pressure_force(&self) -> [f64; 3] {
        self.faces
            .iter()
            .fold([0.0; 3], |s, f| add(s, f.force_pressure))
    }
    /// Σ face viscous forces, N.
    pub fn viscous_force(&self) -> [f64; 3] {
        self.faces
            .iter()
            .fold([0.0; 3], |s, f| add(s, f.force_viscous))
    }
    /// Σ face forces, N: the total the face export integrates to.
    pub fn total_force(&self) -> [f64; 3] {
        self.faces.iter().fold([0.0; 3], |s, f| add(s, f.force()))
    }
    /// Σ r × F about `point`, N·m.
    pub fn total_moment(&self, point: [f64; 3]) -> [f64; 3] {
        self.faces.iter().fold([0.0; 3], |s, f| {
            add(s, cross(sub(f.centre, point), f.force()))
        })
    }

    /// The structural-tool CSV: `comments` (each becomes a `# ` line), the header
    /// `face,patch,x,y,z,ax,ay,az,p,fx,fy,fz` and one row per face (`face` counts from 0).
    pub fn to_csv(&self, comments: &[String]) -> String {
        let mut out = String::new();
        for c in comments {
            out.push_str("# ");
            out.push_str(c);
            out.push('\n');
        }
        // not-ui-text: CSV header
        out.push_str("face,patch,x,y,z,ax,ay,az,p,fx,fy,fz\n");
        for (i, f) in self.faces.iter().enumerate() {
            let force = f.force();
            out.push_str(&format!(
                "{i},{},{:e},{:e},{:e},{:e},{:e},{:e},{:e},{:e},{:e},{:e}\n",
                f.patch,
                f.centre[0],
                f.centre[1],
                f.centre[2],
                f.area_vector[0],
                f.area_vector[1],
                f.area_vector[2],
                f.pressure_pa,
                force[0],
                force[1],
                force[2],
            ));
        }
        out
    }
}

/// How `sectional_loads` cuts the surface.
#[derive(Clone, Copy, Debug)]
pub struct SectionParams {
    /// 0 = x, 1 = y, 2 = z of the case frame.
    pub axis: usize,
    pub sections: usize,
    /// The moments are taken about this point, m.
    pub reference_point: [f64; 3],
    /// `n'` is the force component along this direction (need not be unit length).
    pub lift_dir: [f64; 3],
    /// The streamwise direction, used to estimate each strip's chord (extent of its face
    /// centres along it) for the quarter-chord moment.
    pub chord_dir: [f64; 3],
}

/// One strip.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub index: usize,
    pub axis_min: f64,
    pub axis_max: f64,
    /// Strip centre along the axis, m.
    pub station: f64,
    pub width: f64,
    pub faces: usize,
    pub force: [f64; 3],
    /// About `SectionParams::reference_point`.
    pub moment: [f64; 3],
    /// Force along the lift direction per metre of width, N/m.
    pub normal_force_per_metre: f64,
    /// Extent of the strip's face centres along the chord direction, m (0 for an empty strip).
    pub chord: f64,
    /// About the strip's quarter-chord point: the point at `station` along the axis, and at
    /// 25 % of `chord` behind the most forward face centre along `chord_dir`; other coordinates
    /// as the reference point's.
    pub moment_quarter_chord: [f64; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct SectionalLoads {
    pub params_axis: usize,
    pub sections: Vec<Section>,
    pub axis_min: f64,
    pub axis_max: f64,
    pub total_force: [f64; 3],
    pub total_moment: [f64; 3],
    /// Σ strip force minus the total, per component, N (rounding error only).
    pub sum_force_error: [f64; 3],
}

/// Σ of the strips' forces and moments equals the surface total to this relative amount (the
/// check `sectional_loads` makes).
pub const SUM_TOLERANCE: f64 = 1e-9;

/// Bins the faces by their centre's coordinate along the axis into `sections` equal strips
/// between the smallest and largest face-centre coordinate. Strip width is the nominal
/// `(max - min) / sections`, so a strip's `n'` is slightly biased at the two ends (the face
/// centres stop half a face short of the true edge).
pub fn sectional_loads(
    loads: &SurfaceLoads,
    params: &SectionParams,
) -> Result<SectionalLoads, String> {
    if params.axis > 2 || params.sections == 0 {
        return Err(
            ui_text::tr!("post_processing.surface_loads.sections_must_be_at_least_1").into(),
        );
    }
    if loads.faces.is_empty() {
        return Err(
            ui_text::tr!("post_processing.surface_loads.there_are_no_wall_faces_to").into(),
        );
    }
    let ax = params.axis;
    let (lo, hi) = loads
        .faces
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), f| {
            (lo.min(f.centre[ax]), hi.max(f.centre[ax]))
        });
    if !lo.is_finite() || !hi.is_finite() || hi <= lo {
        return Err(ui_text::tr!(
            "post_processing.surface_loads.the_chosen_patches_have_no_extent"
        )
        .into());
    }
    let n = params.sections;
    let width = (hi - lo) / n as f64;
    let mut sections: Vec<Section> = (0..n)
        .map(|i| Section {
            index: i,
            axis_min: lo + width * i as f64,
            axis_max: lo + width * (i + 1) as f64,
            station: lo + width * (i as f64 + 0.5),
            width,
            faces: 0,
            force: [0.0; 3],
            moment: [0.0; 3],
            normal_force_per_metre: 0.0,
            chord: 0.0,
            moment_quarter_chord: [0.0; 3],
        })
        .collect();
    let chord_unit = {
        let m = dot(params.chord_dir, params.chord_dir).sqrt();
        if m > 0.0 {
            params.chord_dir.map(|c| c / m)
        } else {
            return Err(
                ui_text::tr!("post_processing.surface_loads.the_chord_direction_is_zero").into(),
            );
        }
    };
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (k, f) in loads.faces.iter().enumerate() {
        let i = (((f.centre[ax] - lo) / width) as usize).min(n - 1);
        let force = f.force();
        let s = &mut sections[i];
        s.faces += 1;
        s.force = add(s.force, force);
        s.moment = add(
            s.moment,
            cross(sub(f.centre, params.reference_point), force),
        );
        members[i].push(k);
    }
    for (s, m) in sections.iter_mut().zip(&members) {
        s.normal_force_per_metre = dot(s.force, params.lift_dir) / width;
        if m.is_empty() {
            continue;
        }
        let (c_min, c_max) = m
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), k| {
                let c = dot(loads.faces[*k].centre, chord_unit);
                (a.min(c), b.max(c))
            });
        s.chord = c_max - c_min;
        // The quarter-chord point: the reference point moved to the station and to 25 % chord
        // along the chord direction.
        let mut qc = params.reference_point;
        qc[ax] = s.station;
        let target = c_min + 0.25 * s.chord;
        let shift = target - dot(qc, chord_unit);
        qc = add(qc, chord_unit.map(|c| c * shift));
        s.moment_quarter_chord = m.iter().fold([0.0; 3], |acc, k| {
            let f = &loads.faces[*k];
            add(acc, cross(sub(f.centre, qc), f.force()))
        });
    }
    let total_force = loads.total_force();
    let total_moment = loads.total_moment(params.reference_point);
    let sum_f = sections.iter().fold([0.0; 3], |a, s| add(a, s.force));
    let sum_m = sections.iter().fold([0.0; 3], |a, s| add(a, s.moment));
    let scale_f = dot(total_force, total_force)
        .sqrt()
        .max(
            loads
                .faces
                .iter()
                .map(|f| dot(f.force(), f.force()).sqrt())
                .sum::<f64>()
                * 1e-3,
        )
        .max(f64::MIN_POSITIVE);
    let scale_m = dot(total_moment, total_moment)
        .sqrt()
        .max(
            loads
                .faces
                .iter()
                .map(|f| {
                    dot(f.force(), f.force()).sqrt()
                        * dot(
                            sub(f.centre, params.reference_point),
                            sub(f.centre, params.reference_point),
                        )
                        .sqrt()
                })
                .sum::<f64>()
                * 1e-3,
        )
        .max(f64::MIN_POSITIVE);
    let err_f = sub(sum_f, total_force);
    let err_m = sub(sum_m, total_moment);
    if dot(err_f, err_f).sqrt() > SUM_TOLERANCE * scale_f
        || dot(err_m, err_m).sqrt() > SUM_TOLERANCE * scale_m
    {
        return Err(
            ui_text::tr!("post_processing.surface_loads.the_sectional_loads_do_not_add").into(),
        );
    }
    Ok(SectionalLoads {
        params_axis: ax,
        sections,
        axis_min: lo,
        axis_max: hi,
        total_force,
        total_moment,
        sum_force_error: err_f,
    })
}

impl SectionalLoads {
    /// The sectional CSV: `comments`, a header, one row per strip.
    pub fn to_csv(&self, comments: &[String]) -> String {
        let mut out = String::new();
        for c in comments {
            out.push_str("# ");
            out.push_str(c);
            out.push('\n');
        }
        out.push_str(
            // not-ui-text: CSV header
            "section,axis_min_m,axis_max_m,station_m,width_m,faces,fx,fy,fz,mx,my,mz,\
             normal_force_per_m,chord_m\n",
        );
        for s in &self.sections {
            out.push_str(&format!(
                "{},{:e},{:e},{:e},{:e},{},{:e},{:e},{:e},{:e},{:e},{:e},{:e},{:e}\n",
                s.index,
                s.axis_min,
                s.axis_max,
                s.station,
                s.width,
                s.faces,
                s.force[0],
                s.force[1],
                s.force[2],
                s.moment[0],
                s.moment[1],
                s.moment[2],
                s.normal_force_per_metre,
                s.chord,
            ));
        }
        out
    }
}

/// The `wallShearStress` field of `time_dir`, per patch, for `patches` (ASCII files only), or
/// `None` when the time directory has no such field. A file that exists but cannot be read is
/// an error naming the next action.
#[allow(clippy::type_complexity)]
pub fn read_wall_shear_stress(
    time_dir: &Path,
    patches: &[String],
) -> Result<Option<BTreeMap<String, Vec<[f64; 3]>>>, String> {
    let path = time_dir.join("wallShearStress");
    if !path.is_file() {
        return Ok(None);
    }
    let text = crate::foam_files::read_boundary_field_text(&path).map_err(|e| {
        ui_text::tr!(
            "post_processing.surface_loads.the_wallshearstress_field_could_not_be",
            problem = e.problem()
        )
    })?;
    let text = crate::poly_mesh::strip_comments(&text);
    let bf = text.find("boundaryField").ok_or(ui_text::tr!(
        "post_processing.surface_loads.the_wallshearstress_field_has_no"
    ))?;
    let mut out = BTreeMap::new();
    for name in patches {
        let values = patch_values(&text[bf..], name).ok_or_else(|| {
            ui_text::tr!(
                "post_processing.surface_loads.the_wallshearstress_field_has_no_readable",
                name = name
            )
        })?;
        out.insert(name.clone(), values);
    }
    Ok(Some(out))
}

/// `value nonuniform List<vector> N ( (x y z) ... )` of the patch's block.
fn patch_values(text: &str, patch: &str) -> Option<Vec<[f64; 3]>> {
    let mut from = 0;
    let block_start = loop {
        let i = from + text[from..].find(patch)?;
        let before_ok = text[..i].ends_with(char::is_whitespace);
        let rest = text[i + patch.len()..].trim_start();
        if before_ok && rest.starts_with('{') {
            break text.len() - rest.len() + 1;
        }
        from = i + patch.len();
    };
    let block = &text[block_start..];
    let block = &block[..block.find('}')?];
    let v = block.find("value")?;
    let rest = block[v + 5..].trim_start();
    let rest = rest.strip_prefix("nonuniform")?.trim_start();
    let rest = rest.strip_prefix("List<vector>")?.trim_start();
    let open = rest.find('(')?;
    let count: usize = rest[..open].trim().parse().ok()?;
    let body = &rest[open + 1..];
    let nums: Vec<f64> = body
        .replace(['(', ')'], " ")
        .split_whitespace()
        .take(count * 3)
        .map(|t| t.parse().ok())
        .collect::<Option<_>>()?;
    (nums.len() == count * 3).then(|| nums.chunks(3).map(|c| [c[0], c[1], c[2]]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::poly_mesh::WallFace;

    /// A mesh with one cell per face; `faces` are (patch, centre, normal, area).
    fn mesh(faces: &[(&str, [f64; 3], [f64; 3], f64)]) -> PolyMesh {
        let mut m = PolyMesh {
            cell_centers: vec![[0.0; 3]; faces.len()],
            ..Default::default()
        };
        for (i, (patch, centre, normal, area)) in faces.iter().enumerate() {
            m.wall_faces
                .entry(patch.to_string())
                .or_default()
                .push(WallFace {
                    owner_cell: i,
                    normal: *normal,
                    distance: 0.1,
                    centre: *centre,
                    area: *area,
                });
        }
        m
    }

    fn loads_of(m: &PolyMesh, p: &[f64], scale: f64) -> SurfaceLoads {
        surface_loads(
            m,
            &[],
            &LoadInputs {
                p,
                p_ref: 0.0,
                scale,
                wall_shear_stress: None,
            },
        )
        .unwrap()
    }

    fn params(axis: usize, sections: usize) -> SectionParams {
        SectionParams {
            axis,
            sections,
            reference_point: [0.0; 3],
            lift_dir: [0.0, 0.0, 1.0],
            chord_dir: [1.0, 0.0, 0.0],
        }
    }

    /// ADV-27: uniform pressure on a closed box has zero net force.
    #[test]
    fn closed_box_under_uniform_pressure_has_no_net_force() {
        let faces = [
            ("box", [1.0, 0.0, 0.0], [1.0, 0.0, 0.0], 4.0),
            ("box", [-1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], 4.0),
            ("box", [0.0, 1.0, 0.0], [0.0, 1.0, 0.0], 4.0),
            ("box", [0.0, -1.0, 0.0], [0.0, -1.0, 0.0], 4.0),
            ("box", [0.0, 0.0, 1.0], [0.0, 0.0, 1.0], 4.0),
            ("box", [0.0, 0.0, -1.0], [0.0, 0.0, -1.0], 4.0),
        ];
        let m = mesh(&faces);
        let loads = loads_of(&m, &[7.0; 6], 1.2);
        for c in loads.total_force() {
            assert!(c.abs() < 1e-12, "{c}");
        }
        for c in loads.total_moment([0.3, 0.2, 0.1]) {
            assert!(c.abs() < 1e-12, "{c}");
        }
    }

    /// ADV-27 / MIL-11: a flat plate (normal -z out of the fluid... the fluid is above, the
    /// body below, so the normal into the body is -z) with p linear in y has the analytic
    /// force, and the strips hold the analytic share each.
    #[test]
    fn flat_plate_with_linear_pressure_matches_the_analytic_force_and_strips() {
        // 20 strips of width 0.1 along y, 4 faces (chordwise) of 0.25 x 0.1 each.
        let (nspan, nchord) = (20usize, 4usize);
        let (dy, dx) = (0.1, 0.25);
        let mut faces = Vec::new();
        let mut p = Vec::new();
        for j in 0..nspan {
            for i in 0..nchord {
                let y = dy * (j as f64 + 0.5);
                faces.push((
                    "plate",
                    [dx * (i as f64 + 0.5), y, 0.0],
                    [0.0, 0.0, -1.0],
                    dx * dy,
                ));
                p.push(10.0 + 5.0 * y);
            }
        }
        let m = mesh(&faces);
        let rho = 1.2;
        let loads = loads_of(&m, &p, rho);
        // Analytic: Fz = -rho * chord * Integral (10 + 5 y) dy over 0..2 = -rho * (20 + 10).
        let total = loads.total_force();
        assert!((total[2] - (-rho * 30.0)).abs() < 1e-12, "{total:?}");
        assert!(total[0].abs() < 1e-12 && total[1].abs() < 1e-12);
        let sl = sectional_loads(&loads, &params(1, 20)).unwrap();
        assert_eq!(sl.sections.len(), 20);
        // Face centres run 0.05..1.95, so the strips are 0.095 wide: check the share instead.
        for s in &sl.sections {
            assert_eq!(s.faces, 4, "{s:?}");
        }
        let sum: f64 = sl.sections.iter().map(|s| s.force[2]).sum();
        assert!((sum - total[2]).abs() < 1e-12 * total[2].abs());
        // The strip force follows the linear pressure: equal steps between neighbours.
        let steps: Vec<f64> = sl
            .sections
            .windows(2)
            .map(|w| w[1].force[2] - w[0].force[2])
            .collect();
        for d in &steps {
            assert!((d - steps[0]).abs() < 1e-12, "{steps:?}");
        }
        assert!(sl.sections[19].force[2].abs() > sl.sections[0].force[2].abs());
        // n' = Fz / width (lift dir +z): negative here since the pressure pushes down.
        let s0 = &sl.sections[0];
        assert!((s0.normal_force_per_metre - s0.force[2] / s0.width).abs() < 1e-12);
        // Moment about the origin: sum equals the total.
        let sum_m: f64 = sl.sections.iter().map(|s| s.moment[1]).sum();
        assert!((sum_m - sl.total_moment[1]).abs() < 1e-9 * sl.total_moment[1].abs());
    }

    #[test]
    fn sections_sum_to_the_total_to_1e_12_for_scattered_faces() {
        let mut faces = Vec::new();
        let mut p = Vec::new();
        for k in 0..200 {
            let t = k as f64;
            faces.push((
                "w",
                [(t * 0.37).sin(), (t * 0.11).cos() * 2.0, (t * 0.7).sin()],
                [0.0, 0.0, 1.0],
                0.01 + (t * 0.3).sin().abs() * 0.01,
            ));
            p.push((t * 1.3).cos() * 50.0);
        }
        let m = mesh(&faces);
        let loads = loads_of(&m, &p, 1.0);
        let sl = sectional_loads(&loads, &params(1, 20)).unwrap();
        let scale = loads.faces.iter().map(|f| f.force()[2].abs()).sum::<f64>();
        let sum: f64 = sl.sections.iter().map(|s| s.force[2]).sum();
        assert!((sum - sl.total_force[2]).abs() < 1e-12 * scale);
        assert_eq!(sl.sections.iter().map(|s| s.faces).sum::<usize>(), 200);
    }

    #[test]
    fn viscous_traction_is_added_when_a_field_is_given() {
        let m = mesh(&[("w", [0.0; 3], [0.0, 0.0, -1.0], 2.0)]);
        let mut wss = BTreeMap::new();
        wss.insert("w".to_string(), vec![[0.5, 0.0, 0.0]]);
        let l = surface_loads(
            &m,
            &[],
            &LoadInputs {
                p: &[3.0],
                p_ref: 1.0,
                scale: 2.0,
                wall_shear_stress: Some(&wss),
            },
        )
        .unwrap();
        assert!(l.viscous_included);
        assert!((l.pressure_force()[2] - -8.0).abs() < 1e-12);
        assert!((l.viscous_force()[0] - VISCOUS_SIGN * 0.5 * 2.0 * 2.0).abs() < 1e-12);
    }

    #[test]
    fn errors_name_the_problem_and_the_next_action() {
        let m = mesh(&[("w", [0.0; 3], [0.0, 0.0, 1.0], 1.0)]);
        let e = surface_loads(
            &m,
            &["nope".into()],
            &LoadInputs {
                p: &[0.0],
                p_ref: 0.0,
                scale: 1.0,
                wall_shear_stress: None,
            },
        )
        .unwrap_err();
        assert!(e.contains("nope") && e.contains("--patches"), "{e}");
        let l = loads_of(&m, &[1.0], 1.0);
        let e = sectional_loads(&l, &params(1, 20)).unwrap_err();
        assert!(e.contains("--axis"), "{e}");
    }

    #[test]
    fn csv_has_the_header_and_one_row_per_face() {
        let m = mesh(&[("w", [1.0, 2.0, 3.0], [0.0, 0.0, 1.0], 2.0)]);
        let csv = loads_of(&m, &[4.0], 1.0).to_csv(&["units: SI".into()]);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "# units: SI");
        assert_eq!(lines[1], "face,patch,x,y,z,ax,ay,az,p,fx,fy,fz");
        assert!(lines[2].starts_with("0,w,1e0,2e0,3e0,0e0,0e0,2e0,4e0,0e0,0e0,8e0"));
    }

    #[test]
    fn parses_nonuniform_patch_shear_stress() {
        let text = "boundaryField\n{\n inlet\n {\n type calculated;\n value uniform (0 0 0);\n }\n \
                    wall\n {\n type calculated;\n value nonuniform List<vector> 2\n(\n(1 2 3)\n(4 5 6)\n)\n;\n }\n}\n";
        assert_eq!(
            patch_values(text, "wall").unwrap(),
            vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]
        );
        assert!(patch_values(text, "inlet").is_none());
    }
}
