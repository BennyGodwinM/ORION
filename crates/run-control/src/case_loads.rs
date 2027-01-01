//! ADV-27 / MIL-11: a finished case's surface loads and sectional loads, with the load-case
//! label and flight condition, ready for the structural-tool CSV files (`orion export-loads`)
//! and for ALDER's `sectional_loads` (`alder_export`).
//!
//! The maths is `post_processing::surface_loads`; this reads what it needs from the case: the
//! latest time's pressure (and `wallShearStress` when written), the density the forces objects
//! scale a kinematic pressure by, `pRef`, and the flight condition from the `forceCoeffs`
//! object. Loads are in the case frame (the mesh's own x, y, z axes) — body axes are the case
//! axes.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use post_processing::surface_loads::{
    read_wall_shear_stress, sectional_loads, surface_loads, LoadInputs, SectionParams,
    SectionalLoads, SurfaceLoads,
};

use crate::export_provenance::{OpenFoamIdentity, SourceFile, ORION_VERSION};
use crate::force_coeffs::{find_force_coeffs_file, read_force_coeffs_samples};
use crate::polar::{coefficients_settled, entry, read_freestream, read_references, CaseReferences};

/// What to export.
#[derive(Clone, Debug)]
pub struct LoadOptions {
    /// Wall patches; empty means every wall patch.
    pub patches: Vec<String>,
    /// 0 = x, 1 = y, 2 = z.
    pub axis: usize,
    pub sections: usize,
    /// The load-case label; the case folder's name when `None`.
    pub label: Option<String>,
    /// The ALDER surface name `export-alder` files the sections under (the importer matches it
    /// to a contract surface); the patch names joined with `+` when `None`.
    pub surface: Option<String>,
}

impl Default for LoadOptions {
    fn default() -> Self {
        Self {
            patches: Vec::new(),
            axis: 1,
            sections: 20,
            label: None,
            surface: None,
        }
    }
}

/// The axis letter (`x`, `y`, `z`) as an index.
pub fn axis_index(letter: &str) -> Option<usize> {
    match letter {
        "x" => Some(0),
        "y" => Some(1),
        "z" => Some(2),
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub struct CaseLoads {
    pub label: String,
    pub time: String,
    pub patches: Vec<String>,
    pub loads: SurfaceLoads,
    pub sections: SectionalLoads,
    pub references: CaseReferences,
    pub freestream: Option<[f64; 3]>,
    /// The reference point of the moments (`CofR`).
    pub reference_point: [f64; 3],
    /// ORN-C-011: the OpenFOAM that made the results (from the solver log), when named.
    pub openfoam: Option<OpenFoamIdentity>,
    /// ORN-C-011: whether the force coefficients settled (the polar's check), `None` when the
    /// case has no forceCoeffs output.
    pub converged: Option<bool>,
    /// ORN-C-011: SHA-256 of each file the loads were read from.
    pub source_files: Vec<SourceFile>,
}

const FIX: ui_text::Text = ui_text::text!("run_control.case_loads.fix");

/// Reads the case's latest results and cuts them into loads and sections.
pub fn case_loads(case_dir: &Path, options: &LoadOptions) -> Result<CaseLoads, String> {
    let loaded = post_processing::case_loader::load_case(case_dir, &AtomicBool::new(false))
        .map_err(|e| {
            ui_text::tr!(
                "run_control.case_loads.the_case_results_could_not_be",
                e = format!("{:?}", e)
            )
        })?;
    let refs = read_references(case_dir).map_err(|e| format!("{e}. {FIX}"))?;
    let n = loaded.poly_mesh.cell_centers.len();
    let p = loaded.fields.scalar_values("p", n).ok_or(ui_text::tr!(
        "run_control.case_loads.the_latest_time_has_no_pressure"
    ))?;
    let patches: Vec<String> = if options.patches.is_empty() {
        loaded.poly_mesh.wall_faces.keys().cloned().collect()
    } else {
        options.patches.clone()
    };
    // Density and pRef: the forces objects' own settings.
    let dict = std::fs::read_to_string(case_dir.join("system").join("controlDict"))
        .map_err(|_| ui_text::tr!("run_control.case_loads.system_controldict_could_not_be_read"))?;
    let p_unit = loaded.fields.unit("p").to_string();
    let kinematic = p_unit == post_processing::derived_fields::KINEMATIC_PRESSURE_UNIT;
    let scale = if kinematic {
        let rho = refs.rho_inf;
        if !(rho.is_finite() && rho > 0.0) {
            return Err(ui_text::tr!(
                "run_control.case_loads.the_forcecoeffs_object_has_no_positive"
            )
            .into());
        }
        rho
    } else if p_unit == "Pa" {
        1.0
    } else {
        return Err(ui_text::tr!(
            "run_control.case_loads.the_pressure_field_p_is_in",
            p_unit = p_unit
        ));
    };
    let p_ref = patches
        .iter()
        .find_map(|name| {
            let body = case_writer::functions_entry_body(&dict, &format!("{name}_forces"))?;
            entry(body, "pRef")?.parse::<f64>().ok()
        })
        .unwrap_or(0.0);
    let time_dir = case_dir.join(&loaded.time_name);
    let wss = read_wall_shear_stress(&time_dir, &patches)?;
    let loads = surface_loads(
        &loaded.poly_mesh,
        &patches,
        &LoadInputs {
            p: &p,
            p_ref,
            scale,
            wall_shear_stress: wss.as_ref(),
        },
    )?;
    let lift = refs.lift_dir;
    let drag = refs.drag_dir;
    let sections = sectional_loads(
        &loads,
        &SectionParams {
            axis: options.axis,
            sections: options.sections,
            reference_point: refs.cof_r_m,
            lift_dir: unit(lift),
            chord_dir: unit(drag),
        },
    )?;
    let label = options.label.clone().unwrap_or_else(|| {
        case_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "case".into())
    });
    let mut patch_names: Vec<String> = loads.faces.iter().map(|f| f.patch.clone()).collect();
    patch_names.dedup();
    let mut source_files = vec![SourceFile::read(case_dir, "pressure", &time_dir.join("p"))?];
    if loads.viscous_included {
        source_files.push(SourceFile::read(
            case_dir,
            // not-ui-text: provenance name written into exports
            "wall shear stress",
            &time_dir.join("wallShearStress"),
        )?);
    }
    let mesh_dir = case_dir.join("constant").join("polyMesh");
    for name in ["points", "faces", "owner", "neighbour", "boundary"] {
        let file = mesh_dir.join(name);
        if file.is_file() {
            source_files.push(SourceFile::read(case_dir, "mesh", &file)?);
        }
    }
    source_files.push(SourceFile::read(
        case_dir,
        "references",
        &case_dir.join("system").join("controlDict"),
    )?);
    let converged = find_force_coeffs_file(case_dir)
        .and_then(|f| read_force_coeffs_samples(&f))
        .filter(|s| !s.is_empty())
        .map(|s| coefficients_settled(&s));
    Ok(CaseLoads {
        label,
        time: loaded.time_name.clone(),
        patches: patch_names,
        loads,
        sections,
        freestream: read_freestream(case_dir).ok(),
        reference_point: refs.cof_r_m,
        references: refs,
        openfoam: OpenFoamIdentity::from_case(case_dir),
        converged,
        source_files,
    })
}

fn unit(v: [f64; 3]) -> [f64; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if n > 0.0 {
        v.map(|c| c / n)
    } else {
        v
    }
}

fn v3(v: [f64; 3]) -> String {
    format!("({:e} {:e} {:e})", v[0], v[1], v[2])
}

impl CaseLoads {
    /// The load-case label and flight condition lines shared by both CSV headers.
    // not-ui-text-block: CSV header comments of the exported loads
    fn common_comments(&self) -> Vec<String> {
        let r = &self.references;
        let mut c = vec![
            format!("ORION v{ORION_VERSION} surface loads; SI units"),
            OpenFoamIdentity::comment(self.openfoam.as_ref()),
            format!(
                "converged: {}",
                match self.converged {
                    Some(true) => "true (force coefficients settled)",
                    Some(false) => "false (force coefficients still moving)",
                    None => "unknown (no forceCoeffs output)",
                }
            ),
            format!("load case: {}", self.label),
            format!("result time: {}", self.time),
            format!("patches: {}", self.patches.join(" ")),
            format!(
                "flight condition: rho {:e} kg/m3, U {:e} m/s{}",
                r.rho_inf,
                r.mag_u_inf_mps,
                self.freestream
                    .map(|u| format!(", alpha {:.4} deg", u[2].atan2(u[0]).to_degrees()))
                    .unwrap_or_default()
            ),
            format!(
                "reference: Aref {:e} m2, lRef {:e} m, lift dir {}, drag dir {}",
                r.a_ref_m2,
                r.l_ref_m,
                v3(unit(r.lift_dir)),
                v3(unit(r.drag_dir))
            ),
            "axes: body axes are the case frame (the mesh's x, y, z); positions in metres"
                .to_string(),
        ];
        c.push(if self.loads.viscous_included {
            "forces: pressure plus viscous traction (wallShearStress of the result time)"
                .to_string()
        } else {
            "forces: PRESSURE ONLY (no wallShearStress field in the result time, so no viscous \
             traction is included)"
                .to_string()
        });
        c.extend(self.source_files.iter().map(SourceFile::comment));
        c
    }

    /// The face CSV (`face,patch,x,y,z,ax,ay,az,p,fx,fy,fz`).
    // not-ui-text-block: CSV header comments of the exported loads
    pub fn face_csv(&self) -> String {
        let mut c = self.common_comments();
        c.push(
            "columns: x y z face centre m; ax ay az area vector m2 (unit normal out of the \
             fluid, into the body, times area); p Pa (p - pRef, times rho when kinematic); \
             fx fy fz face force on the body, N"
                .into(),
        );
        c.push(format!("total force N: {}", v3(self.loads.total_force())));
        self.loads.to_csv(&c)
    }

    /// The sectional CSV; its comments carry the totals the strips add up to.
    // not-ui-text-block: CSV header comments of the exported loads
    pub fn section_csv(&self) -> String {
        let mut c = self.common_comments();
        let axis = ["x", "y", "z"][self.sections.params_axis];
        c.push(format!(
            "sections: {} equal strips along {axis} from {:e} to {:e} m (face centres)",
            self.sections.sections.len(),
            self.sections.axis_min,
            self.sections.axis_max
        ));
        c.push(format!(
            "moments m: about the reference point (CofR) {} N m; normal_force_per_m: force along \
             the lift direction per metre of strip width, N/m",
            v3(self.reference_point)
        ));
        c.push(format!(
            "total force N: {}; sum of sections: {}",
            v3(self.sections.total_force),
            v3(self.sections.sections.iter().fold([0.0; 3], |a, s| [
                a[0] + s.force[0],
                a[1] + s.force[1],
                a[2] + s.force[2]
            ]))
        ));
        c.push(format!(
            "total moment N m: {}",
            v3(self.sections.total_moment)
        ));
        self.sections.to_csv(&c)
    }

    /// Total force along the lift direction, N.
    pub fn total_lift(&self) -> f64 {
        let l = unit(self.references.lift_dir);
        let f = self.sections.total_force;
        f[0] * l[0] + f[1] * l[1] + f[2] * l[2]
    }
}
