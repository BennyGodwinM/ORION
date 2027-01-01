//! FAA-11: the analytical ice shape grown from the droplet hits of a solved droplet case.
//!
//! The droplet case (`icing`) records every droplet parcel that sticks on the chosen wall patches
//! (OpenFOAM's `particlePostProcessing` cloud function, `icing::HIT_FUNCTION_NAME`): the face it
//! hit, its droplet size and the number of droplets it stands for. The water of a parcel is
//! `nParticle * rho * pi/6 * d^3`; added up per wall face it is the water that reached that face
//! during the exposure time of the condition.
//!
//! The ice model is the plainest one: RIME ice. Every droplet that reaches the wall freezes where
//! it hits (no runback, no splash or bounce, no heat balance), so the ice on a face has the
//! thickness `water mass / (ice density * face area)`, measured along the face's normal. The
//! ice surface is the wall surface with each vertex moved along its (area-weighted) normal by the
//! (area-weighted) mean thickness of the faces around it.
//!
//! This is an analytical ice shape, not a validated one. It is marked as one in every file it
//! writes (`ANALYTICAL_ICE_MARK`, FAA-11), next to the 5 fields of the icing condition.

use crate::icing::{ANALYTICAL_ICE_MARK, HIT_FUNCTION_NAME};
use post_processing::poly_mesh::{load_poly_mesh, parse_boundary};
use std::path::Path;

/// The density of rime ice used when the user gives none, kg/m3 (the rime densities of aircraft
/// icing handbooks are 600 to 900).
pub const RIME_DENSITY_KG_M3: f64 = 880.0;

/// The ice on one wall face.
#[derive(Clone, Debug, PartialEq)]
pub struct IceFace {
    /// The face's centre, m.
    pub centre: [f64; 3],
    /// The unit normal pointing out of the wall into the fluid (the way the ice grows).
    pub normal: [f64; 3],
    pub area_m2: f64,
    /// The droplet parcels that hit the face.
    pub hits: usize,
    /// The water that reached the face during the exposure, kg.
    pub water_mass_kg: f64,
    /// The rime thickness, m.
    pub thickness_m: f64,
}

/// The ice shape of one wall patch.
#[derive(Clone, Debug, PartialEq)]
pub struct IceShape {
    /// The 5 FAA-11 condition lines, from the case's `icing-condition.json`.
    pub record: Vec<String>,
    pub patch: String,
    pub ice_density_kg_m3: f64,
    pub faces: Vec<IceFace>,
    /// The iced surface: moved vertices and the triangles between them.
    pub vertices: Vec<[f64; 3]>,
    pub triangles: Vec<[usize; 3]>,
}

impl IceShape {
    /// The parcels that hit the patch.
    pub fn hits(&self) -> usize {
        self.faces.iter().map(|f| f.hits).sum()
    }

    /// The water that reached the patch, kg.
    pub fn water_mass_kg(&self) -> f64 {
        self.faces.iter().map(|f| f.water_mass_kg).sum()
    }

    /// The largest rime thickness, m.
    pub fn max_thickness_m(&self) -> f64 {
        self.faces.iter().map(|f| f.thickness_m).fold(0.0, f64::max)
    }

    /// The ice volume, m3: thickness times area over the faces.
    pub fn volume_m3(&self) -> f64 {
        self.faces.iter().map(|f| f.thickness_m * f.area_m2).sum()
    }
}

/// One droplet parcel that stuck: the face it hit and the water it carried, kg.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub face: usize,
    pub water_mass_kg: f64,
}

/// The parcels of `patch` recorded by the cloud function, read from every time folder (the
/// function writes the hits since the previous write at each write time).
pub fn read_hits(case_dir: &Path, patch: &str) -> Result<Vec<Hit>, String> {
    let root = case_dir
        .join("postProcessing")
        .join("lagrangian")
        .join("kinematicCloud")
        .join(HIT_FUNCTION_NAME);
    let times = std::fs::read_dir(&root).map_err(|_| {
        ui_text::tr!(
            "case_writer.ice_shape.the_case_has_no_droplet_hits",
            // path-ok: relative to the case folder
            root = root.strip_prefix(case_dir).unwrap_or(&root).display()
        )
    })?;
    let mut hits = Vec::new();
    let mut found = false;
    for time in times.flatten() {
        let file = time.path().join(format!("{patch}.dat"));
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        found = true;
        hits.extend(parse_hits(&text)?);
    }
    if !found {
        return Err(ui_text::tr!(
            "case_writer.ice_shape.the_case_has_no_droplet_hits_2",
            patch = patch
        ));
    }
    Ok(hits)
}

/// The hits of one `<patch>.dat` file: a `#` header that names the columns, then one row each.
pub fn parse_hits(text: &str) -> Result<Vec<Hit>, String> {
    let header = text
        .lines()
        .find(|l| l.starts_with('#'))
        .ok_or(ui_text::tr!(
            "case_writer.ice_shape.the_droplet_hit_file_has_no"
        ))?;
    // Vectors and the like are written "(a0 a1 a2)": every component is one column.
    let names: Vec<&str> = header
        .trim_start_matches('#')
        .split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | '"'))
        .filter(|t| !t.is_empty())
        .collect();
    let column = |name: &str| {
        names.iter().position(|n| *n == name).ok_or_else(|| {
            ui_text::tr!(
                "case_writer.ice_shape.the_droplet_hit_file_has_no_2",
                name = name
            )
        })
    };
    let (face, n_particle, diameter, rho) = (
        column("facei")?,
        column("nParticle")?,
        column("d")?,
        column("rho")?,
    );
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let cols: Vec<&str> = line
            .split(|c: char| c.is_whitespace() || matches!(c, '(' | ')'))
            .filter(|t| !t.is_empty())
            .collect();
        if cols.is_empty() {
            continue;
        }
        let num = |i: usize| {
            cols.get(i)
                .and_then(|t| t.parse::<f64>().ok())
                .ok_or_else(|| {
                    ui_text::tr!(
                        "case_writer.ice_shape.a_droplet_hit_row_does_not",
                        line = line
                    )
                })
        };
        let d = num(diameter)?;
        out.push(Hit {
            face: num(face)? as usize,
            water_mass_kg: num(n_particle)? * num(rho)? * std::f64::consts::PI / 6.0 * d * d * d,
        });
    }
    Ok(out)
}

/// The 5 condition lines of `icing-condition.json`.
fn read_record(case_dir: &Path) -> Result<Vec<String>, String> {
    let path = case_dir.join("icing-condition.json");
    let text = std::fs::read_to_string(&path).map_err(|_| {
        ui_text::tr!("case_writer.ice_shape.the_case_has_no_icing_condition").to_string()
    })?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        ui_text::tr!("case_writer.ice_shape.icing_condition_json_is_damaged_write").to_string()
    })?;
    let number = |key: &str| {
        v[key].as_f64().ok_or_else(|| {
            ui_text::tr!(
                "case_writer.ice_shape.icing_condition_json_has_no_write",
                key = key
            )
        })
    };
    Ok(vec![
        ui_text::tr!(
            "case_writer.ice_shape.icing_envelope",
            tr = v["envelope"].as_str().ok_or(ui_text::tr!(
                "case_writer.ice_shape.icing_condition_json_has_no_envelope"
            ))?
        ),
        ui_text::tr!(
            "case_writer.ice_shape.liquid_water_content_g_m3",
            number = number("liquid_water_content_g_m3")?
        ),
        ui_text::tr!(
            "case_writer.ice_shape.median_volume_diameter_um",
            number = number("median_volume_diameter_um")?
        ),
        ui_text::tr!(
            "case_writer.ice_shape.temperature_degc",
            number = number("temperature_c")?
        ),
        ui_text::tr!(
            "case_writer.ice_shape.exposure_time_s",
            number = number("exposure_s")?
        ),
    ])
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(v: [f64; 3]) -> [f64; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if n > 0.0 {
        [v[0] / n, v[1] / n, v[2] / n]
    } else {
        [0.0; 3]
    }
}

/// Grows the rime ice shape on `patch` of the solved droplet case in `case_dir`.
pub fn accrete(case_dir: &Path, patch: &str, ice_density_kg_m3: f64) -> Result<IceShape, String> {
    if !ice_density_kg_m3.is_finite() || ice_density_kg_m3 <= 0.0 {
        return Err(ui_text::tr!("case_writer.ice_shape.the_ice_density_must_be_above").into());
    }
    let record = read_record(case_dir)?;
    let hits = read_hits(case_dir, patch)?;
    let boundary_text =
        std::fs::read_to_string(case_dir.join("constant").join("polyMesh").join("boundary"))
            .map_err(|_| {
                ui_text::tr!("case_writer.ice_shape.the_case_has_no_mesh_constant").to_string()
            })?;
    let def = parse_boundary(&boundary_text)
        .map_err(|_| {
            ui_text::tr!("case_writer.ice_shape.constant_polymesh_boundary_is_damaged").to_string()
        })?
        .into_iter()
        .find(|p| p.name == patch)
        .ok_or_else(|| {
            ui_text::tr!(
                "case_writer.ice_shape.the_mesh_has_no_patch_use",
                patch = patch
            )
        })?;
    let mesh = load_poly_mesh(case_dir).map_err(|e| {
        ui_text::tr!(
            "case_writer.ice_shape.could_not_read_the_mesh_of",
            e = format!("{:?}", e)
        )
    })?;
    let walls = mesh.wall_faces.get(patch).ok_or_else(|| {
        ui_text::tr!(
            "case_writer.ice_shape.the_patch_is_not_a_wall",
            patch = patch
        )
    })?;
    let first_boundary_face = mesh_internal_faces(case_dir)?;
    let mut mass = vec![0.0; def.n_faces];
    let mut count = vec![0usize; def.n_faces];
    for h in &hits {
        let Some(i) = h
            .face
            .checked_sub(def.start_face)
            .filter(|i| *i < def.n_faces)
        else {
            return Err(ui_text::tr!(
                "case_writer.ice_shape.a_droplet_hit_names_face_which",
                face = h.face,
                patch = patch
            ));
        };
        mass[i] += h.water_mass_kg;
        count[i] += 1;
    }
    let faces: Vec<IceFace> = (0..def.n_faces)
        .map(|i| {
            let w = &walls[i];
            IceFace {
                centre: w.centre,
                // The wall face normal points out of the fluid, the ice grows the other way.
                normal: [-w.normal[0], -w.normal[1], -w.normal[2]],
                area_m2: w.area,
                hits: count[i],
                water_mass_kg: mass[i],
                thickness_m: mass[i] / (ice_density_kg_m3 * w.area),
            }
        })
        .collect();

    // The iced surface: vertex by vertex, area-weighted mean normal and thickness.
    let mut slot = std::collections::BTreeMap::<usize, usize>::new();
    let mut vertices = Vec::new();
    let mut weight = Vec::<f64>::new();
    let mut normal_sum = Vec::<[f64; 3]>::new();
    let mut thick_sum = Vec::<f64>::new();
    let mut triangles = Vec::new();
    for (i, face) in faces.iter().enumerate() {
        let b = mesh
            .boundary_faces
            .get(def.start_face + i - first_boundary_face)
            .ok_or(ui_text::tr!(
                "case_writer.ice_shape.the_mesh_and_its_boundary_file"
            ))?;
        let ids: Vec<usize> = b
            .vertices
            .iter()
            .map(|v| {
                *slot.entry(*v).or_insert_with(|| {
                    vertices.push(mesh.points[*v]);
                    weight.push(0.0);
                    normal_sum.push([0.0; 3]);
                    thick_sum.push(0.0);
                    vertices.len() - 1
                })
            })
            .collect();
        for &id in &ids {
            weight[id] += face.area_m2;
            for (sum, n) in normal_sum[id].iter_mut().zip(face.normal) {
                *sum += n * face.area_m2;
            }
            thick_sum[id] += face.thickness_m * face.area_m2;
        }
        for k in 1..ids.len().saturating_sub(1) {
            triangles.push([ids[0], ids[k], ids[k + 1]]);
        }
    }
    for (id, v) in vertices.iter_mut().enumerate() {
        let n = unit(normal_sum[id]);
        let t = thick_sum[id] / weight[id];
        for (x, n) in v.iter_mut().zip(n) {
            *x += n * t;
        }
    }
    Ok(IceShape {
        record,
        patch: patch.to_string(),
        ice_density_kg_m3,
        faces,
        vertices,
        triangles,
    })
}

/// The number of internal faces: the boundary faces of the mesh come after them.
fn mesh_internal_faces(case_dir: &Path) -> Result<usize, String> {
    let text = std::fs::read_to_string(case_dir.join("constant").join("polyMesh").join("boundary"))
        .map_err(|_| ui_text::tr!("case_writer.ice_shape.the_case_has_no_mesh_use").to_string())?;
    parse_boundary(&text)
        .map_err(|_| {
            ui_text::tr!("case_writer.ice_shape.constant_polymesh_boundary_is_damaged").to_string()
        })?
        .iter()
        .map(|p| p.start_face)
        .min()
        .ok_or_else(|| {
            ui_text::tr!("case_writer.ice_shape.the_mesh_has_no_patches_mesh").to_string()
        })
}

impl IceShape {
    /// The per-face table as CSV; its first lines (`#`) carry the mark and the 5 condition fields.
    pub fn csv(&self) -> String {
        // not-ui-text-block: CSV comment and header rows
        let mut out = format!("# {ANALYTICAL_ICE_MARK}\n");
        for line in &self.record {
            out.push_str(&format!("# {line}\n"));
        }
        out.push_str(&format!(
            // not-ui-text: CSV comment, header and rows
            "# Ice model: rime (all water that reaches the wall freezes where it hits), ice density {} kg/m3, wall patch {}\n",
            self.ice_density_kg_m3, self.patch
        ));
        // not-ui-text: CSV comment, header and rows
        out.push_str("face,x_m,y_m,z_m,nx,ny,nz,area_m2,parcels,water_mass_kg,thickness_m\n");
        for (i, f) in self.faces.iter().enumerate() {
            out.push_str(&format!(
                // not-ui-text: CSV comment, header and rows
                "{i},{:.9e},{:.9e},{:.9e},{:.6},{:.6},{:.6},{:.9e},{},{:.9e},{:.9e}\n",
                f.centre[0],
                f.centre[1],
                f.centre[2],
                f.normal[0],
                f.normal[1],
                f.normal[2],
                f.area_m2,
                f.hits,
                f.water_mass_kg,
                f.thickness_m
            ));
        }
        out
    }

    /// The iced surface as an ASCII STL; the mark is the name of the solid.
    // not-ui-text-block: STL file
    // not-ui-text-block: STL file syntax.
    pub fn stl(&self) -> String {
        let mut out = format!("solid {ANALYTICAL_ICE_MARK}\n");
        for t in &self.triangles {
            let (a, b, c) = (
                self.vertices[t[0]],
                self.vertices[t[1]],
                self.vertices[t[2]],
            );
            let n = unit(cross(sub(b, a), sub(c, a)));
            out.push_str(&format!(
                "  facet normal {:e} {:e} {:e}\n    outer loop\n",
                n[0], n[1], n[2]
            ));
            for v in [a, b, c] {
                out.push_str(&format!(
                    "      vertex {:.9e} {:.9e} {:.9e}\n",
                    v[0], v[1], v[2]
                ));
            }
            out.push_str("    endloop\n  endfacet\n");
        }
        out.push_str(&format!("endsolid {ANALYTICAL_ICE_MARK}\n"));
        out
    }

    /// The summary record as JSON: the mark, the 5 condition fields, the model and the totals.
    pub fn json(&self) -> String {
        let value = serde_json::json!({
            "ice_shape_mark": ANALYTICAL_ICE_MARK,
            "condition": self.record,
            // not-ui-text: a value of the JSON record.
            "ice_model": "rime: all water that reaches the wall freezes where it hits; no runback, splash or heat balance",
            "ice_density_kg_m3": self.ice_density_kg_m3,
            "wall_patch": self.patch,
            "faces": self.faces.len(),
            "parcels_stuck": self.hits(),
            "water_mass_kg": self.water_mass_kg(),
            "ice_volume_m3": self.volume_m3(),
            "max_thickness_m": self.max_thickness_m(),
        });
        serde_json::to_string_pretty(&value).unwrap_or_default() + "\n"
    }

    /// Writes `ice-shape.csv`, `ice-shape.stl` and `ice-shape.json` into `out_dir` (made if it
    /// is missing). Each carries the analytical mark.
    pub fn write_files(&self, out_dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(out_dir).map_err(|e| {
            ui_text::tr!(
                "case_writer.ice_shape.could_not_create_the_ice_shape",
                kind = e.kind()
            )
        })?;
        for (name, text) in [
            ("ice-shape.csv", self.csv()),
            ("ice-shape.stl", self.stl()),
            ("ice-shape.json", self.json()),
        ] {
            std::fs::write(out_dir.join(name), text).map_err(|e| {
                ui_text::tr!(
                    "case_writer.ice_shape.could_not_write_check_that_the",
                    name = name,
                    kind = e.kind()
                )
            })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "# Time           currentProc \" (coordinates0 coordinates1 coordinates2 coordinates3) (position0 position1 position2) celli tetFacei tetPti facei stepFraction origProc origId active typeId nParticle d dTarget (U0 U1 U2) rho age tTurb (UTurb0 UTurb1 UTurb2) (UCorrect0 UCorrect1 UCorrect2)\"\n";

    /// FAA-11: a parcel's water is its droplets times the mass of one, and the columns are found
    /// by name, so a vector column does not shift them.
    #[test]
    fn test_faa_11_hit_rows_give_the_water_of_each_parcel() {
        let text = format!(
            "{HEADER}9.41\t0 (0 0.03 0.5 0.46) (-0.99 0.001 0) 13900 32139 2 32139 0.65 0 0 1 -1 42.441318 5e-05 0 (0.69 0.0005 0) 14400000 9.4 0 (0 0 0) (0 0 0)\n"
        );
        let hits = parse_hits(&text).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].face, 32139);
        let one = 14.4e6 * std::f64::consts::PI / 6.0 * (5e-5f64).powi(3);
        assert!((hits[0].water_mass_kg - 42.441318 * one).abs() < 1e-15);
        // A file with only the header (a write time with no hits) has none.
        assert!(parse_hits(HEADER).unwrap().is_empty());
        let broken = "# Time facei\n1 2\n";
        assert!(parse_hits(broken)
            .unwrap_err()
            .contains("'nParticle' column"));
    }

    fn shape() -> IceShape {
        IceShape {
            record: vec![
                "Icing envelope: Outside the Part 25 envelopes".into(),
                "Liquid water content: 1 g/m3".into(),
                "Median volume diameter: 20 um".into(),
                "Temperature: -10 degC".into(),
                "Exposure time: 60 s".into(),
            ],
            patch: "wing".into(),
            ice_density_kg_m3: 880.0,
            faces: vec![IceFace {
                centre: [0.0; 3],
                normal: [0.0, 1.0, 0.0],
                area_m2: 0.01,
                hits: 3,
                water_mass_kg: 8.8e-3,
                thickness_m: 1e-3,
            }],
            vertices: vec![[0.0, 0.001, 0.0], [0.1, 0.001, 0.0], [0.1, 0.001, 0.1]],
            triangles: vec![[0, 1, 2]],
        }
    }

    /// FAA-11: the CSV, the STL and the JSON each carry the analytical mark and the CSV and JSON
    /// the 5 condition fields.
    #[test]
    fn test_faa_11_every_exported_file_carries_the_mark_and_the_five_fields() {
        let s = shape();
        let dir = std::env::temp_dir().join(format!("orion-ice-{}", std::process::id()));
        s.write_files(&dir).unwrap();
        for name in ["ice-shape.csv", "ice-shape.stl", "ice-shape.json"] {
            let text = std::fs::read_to_string(dir.join(name)).unwrap();
            assert!(text.contains(ANALYTICAL_ICE_MARK), "{name}");
        }
        for name in ["ice-shape.csv", "ice-shape.json"] {
            let text = std::fs::read_to_string(dir.join(name)).unwrap();
            for line in &s.record {
                assert!(text.contains(line.as_str()), "{name}: {line}");
            }
        }
        let stl = std::fs::read_to_string(dir.join("ice-shape.stl")).unwrap();
        assert!(stl.starts_with("solid Analytical ice shape"));
        assert_eq!(stl.matches("facet normal").count(), 1);
        assert!((s.volume_m3() - 1e-5).abs() < 1e-18);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn test_faa_11_missing_hits_and_bad_density_name_the_next_step() {
        let dir = std::env::temp_dir().join(format!("orion-ice-none-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let e = read_hits(&dir, "wing").unwrap_err();
        assert!(e.contains("run uncoupledKinematicParcelFoam"), "{e}");
        assert!(accrete(&dir, "wing", 0.0)
            .unwrap_err()
            .contains("above 0 kg/m3"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
