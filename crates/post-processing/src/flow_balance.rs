//! ADV-37: the mass flow balance across the inlets and outlets of a solved case, the pressure
//! drop between two patches and the loss coefficient.
//!
//! The volume flow of each patch is the sum of the face fluxes `phi` of the latest written time
//! (`phi` is kinematic for an incompressible solver, so it is in m3/s). The pressure of a patch is
//! the area average of `p` that the `surfaceAverage_<patch>` function object (MON-06) wrote; the
//! dynamic head is that of the bulk velocity `Q / A`. The loss coefficient is the drop in total
//! pressure over the dynamic head of the bulk velocity at the first patch:
//! `K = (P0_from - P0_to) / (rho V^2 / 2)`.

use crate::poly_mesh::{parse_boundary, strip_comments};
use crate::surface_values::{parse_surface_values, FILE_NAME};
use std::path::Path;

/// One open patch of the case.
#[derive(Clone, Debug, PartialEq)]
pub struct PatchFlow {
    pub name: String,
    /// The patch area, m2.
    pub area_m2: f64,
    /// The volume flow through it, m3/s, positive out of the domain.
    pub volume_flow: f64,
    /// The mass flow, kg/s, positive out of the domain.
    pub mass_flow: f64,
}

/// The flows of every inlet and outlet patch and how well they balance.
#[derive(Clone, Debug, PartialEq)]
pub struct FlowBalance {
    pub patches: Vec<PatchFlow>,
    /// The mass flow into the domain, kg/s.
    pub inflow: f64,
    /// The mass flow out of the domain, kg/s.
    pub outflow: f64,
    /// `|inflow - outflow| / max(inflow, outflow)`, percent.
    pub imbalance_percent: f64,
}

/// The pressure drop between two patches.
#[derive(Clone, Debug, PartialEq)]
pub struct PressureLoss {
    pub from: String,
    pub to: String,
    pub static_drop_pa: f64,
    pub total_drop_pa: f64,
    /// The bulk velocity at `from`, m/s.
    pub reference_velocity_m_s: f64,
    /// `total_drop / (rho V^2 / 2)`.
    pub loss_coefficient: f64,
}

/// The latest written time directory (a positive number) of the case.
fn latest_time(case_dir: &Path) -> Option<std::path::PathBuf> {
    crate::field_reader::find_latest_time_dir(case_dir)
}

/// The values of `value` in the `patch` block of the boundaryField of `text`: a list, or one
/// uniform value repeated `faces` times.
pub(crate) fn patch_scalars(text: &str, patch: &str, faces: usize) -> Option<Vec<f64>> {
    let bf = text.find("boundaryField")?;
    let text = &text[bf..];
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
    if let Some(rest) = rest.strip_prefix("uniform") {
        let end = rest.find(';')?;
        let value: f64 = rest[..end].trim().parse().ok()?;
        return Some(vec![value; faces]);
    }
    let rest = rest.strip_prefix("nonuniform")?.trim_start();
    let rest = rest.strip_prefix("List<scalar>")?.trim_start();
    let open = rest.find('(')?;
    let count: usize = rest[..open].trim().parse().ok()?;
    let values: Vec<f64> = rest[open + 1..]
        .split(|c: char| c == ')' || c.is_whitespace())
        .filter(|t| !t.is_empty())
        .take(count)
        .map(|t| t.parse().ok())
        .collect::<Option<_>>()?;
    (values.len() == count).then_some(values)
}

pub(crate) fn polygon_area(points: &[[f64; 3]], face: &[usize]) -> f64 {
    let mut sum = [0.0; 3];
    let a = points[face[0]];
    for w in face[1..].windows(2) {
        let (b, c) = (points[w[0]], points[w[1]]);
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        sum[0] += u[1] * v[2] - u[2] * v[1];
        sum[1] += u[2] * v[0] - u[0] * v[2];
        sum[2] += u[0] * v[1] - u[1] * v[0];
    }
    0.5 * (sum[0] * sum[0] + sum[1] * sum[1] + sum[2] * sum[2]).sqrt()
}

/// The flows of the open patches (type `patch`) of the case's latest written time, for a fluid of
/// `density` kg/m3 (use 1 for the kinematic flux of an incompressible solver's `phi` to give
/// m3/s; a compressible solver's `phi` is already kg/s and `density` is 1 too).
pub fn flow_balance(case_dir: &Path, density: f64) -> Result<FlowBalance, String> {
    let time = latest_time(case_dir).ok_or(ui_text::tr!(
        "post_processing.flow_balance.the_case_has_no_written_result"
    ))?;
    let boundary_text = std::fs::read_to_string(case_dir.join("constant/polyMesh/boundary"))
        .map_err(|e| {
            ui_text::tr!(
                "post_processing.flow_balance.the_case_has_no_readable_constant",
                kind = e.kind()
            )
        })?;
    let defs = parse_boundary(&strip_comments(&boundary_text)).map_err(|_| {
        ui_text::tr!("post_processing.flow_balance.the_mesh_boundary_file_could_not").to_string()
    })?;
    let phi_text = crate::foam_files::read_boundary_field_text(&time.join("phi")).map_err(|e| {
        ui_text::tr!(
            "post_processing.flow_balance.the_flux_field_phi_could_not",
            problem = e.problem()
        )
    })?;
    let phi_text = strip_comments(&phi_text);
    let points = crate::foam_files::read_points(&case_dir.join("constant/polyMesh/points"))
        .map_err(|e| {
            ui_text::tr!(
                "post_processing.flow_balance.the_mesh_points_could_not_be",
                problem = e.problem()
            )
        })?;
    let faces =
        crate::foam_files::read_faces(&case_dir.join("constant/polyMesh/faces")).map_err(|e| {
            ui_text::tr!(
                "post_processing.flow_balance.the_mesh_faces_could_not_be",
                problem = e.problem()
            )
        })?;
    let mut patches = Vec::new();
    for def in defs.iter().filter(|d| d.patch_type == "patch") {
        let phi = patch_scalars(&phi_text, &def.name, def.n_faces).ok_or_else(|| {
            ui_text::tr!(
                "post_processing.flow_balance.the_flux_of_patch_has_no",
                def = def.name
            )
        })?;
        let area: f64 = (def.start_face..def.start_face + def.n_faces)
            .filter_map(|i| faces.get(i))
            .map(|f| polygon_area(&points, f))
            .sum();
        let q: f64 = phi.iter().sum();
        patches.push(PatchFlow {
            name: def.name.clone(),
            area_m2: area,
            volume_flow: q,
            mass_flow: q * density,
        });
    }
    if patches.len() < 2 {
        return Err(ui_text::tr!("post_processing.flow_balance.the_case_has_fewer_than_2").into());
    }
    let inflow: f64 = -patches.iter().map(|p| p.mass_flow.min(0.0)).sum::<f64>();
    let outflow: f64 = patches.iter().map(|p| p.mass_flow.max(0.0)).sum();
    let largest = inflow.max(outflow);
    let imbalance = if largest > 0.0 {
        (inflow - outflow).abs() / largest * 100.0
    } else {
        0.0
    };
    Ok(FlowBalance {
        patches,
        inflow,
        outflow,
        imbalance_percent: imbalance,
    })
}

/// The last area-averaged `p` of a patch from its `surfaceAverage_<patch>` output.
pub fn patch_average_pressure(case_dir: &Path, patch: &str) -> Result<f64, String> {
    let dir = case_dir
        .join("postProcessing")
        .join(format!("surfaceAverage_{patch}"));
    let mut best: Option<(f64, std::path::PathBuf)> = None;
    for entry in std::fs::read_dir(&dir)
        .map_err(|_| {
            ui_text::tr!(
                "post_processing.flow_balance.there_is_no_surface_average_of",
                patch = patch
            )
        })?
        .flatten()
    {
        if let Ok(t) = entry.file_name().to_string_lossy().parse::<f64>() {
            if best.as_ref().is_none_or(|b| t > b.0) {
                best = Some((t, entry.path()));
            }
        }
    }
    let file = best.map(|b| b.1.join(FILE_NAME)).ok_or_else(|| {
        ui_text::tr!(
            "post_processing.flow_balance.the_surface_average_of_patch_has",
            patch = patch
        )
    })?;
    let text = std::fs::read_to_string(&file).map_err(|e| {
        ui_text::tr!(
            "post_processing.flow_balance.the_surface_average_of_patch_could",
            patch = patch,
            kind = e.kind()
        )
    })?;
    let history = parse_surface_values(patch, &text)?;
    let column = history
        .columns
        .iter()
        .find(|c| c.field == "p")
        .ok_or_else(|| {
            ui_text::tr!(
                "post_processing.flow_balance.the_surface_average_of_patch_has_2",
                patch = patch
            )
        })?;
    column
        .values
        .last()
        .and_then(|v| v.first().copied())
        .ok_or_else(|| {
            ui_text::tr!(
                "post_processing.flow_balance.the_surface_average_of_patch_has_3",
                patch = patch
            )
        })
}

/// The pressure drop and loss coefficient from patch `from` to patch `to`. `density` converts the
/// kinematic pressure of an incompressible solver to Pa (use 1 for a compressible solver's p).
pub fn pressure_loss(
    case_dir: &Path,
    balance: &FlowBalance,
    from: &str,
    to: &str,
    density: f64,
    kinematic_pressure: bool,
) -> Result<PressureLoss, String> {
    let find = |name: &str| {
        balance
            .patches
            .iter()
            .find(|p| p.name == name)
            .ok_or_else(|| {
                let names: Vec<&str> = balance.patches.iter().map(|p| p.name.as_str()).collect();
                ui_text::tr!(
                    "post_processing.flow_balance.the_case_has_no_open_patch",
                    name = name,
                    names = names.join(", ")
                )
            })
    };
    let (a, b) = (find(from)?, find(to)?);
    let scale = if kinematic_pressure { density } else { 1.0 };
    let (pa, pb) = (
        patch_average_pressure(case_dir, from)? * scale,
        patch_average_pressure(case_dir, to)? * scale,
    );
    let head = |p: &PatchFlow| {
        let v = p.volume_flow.abs() / p.area_m2;
        0.5 * density * v * v
    };
    let v_ref = a.volume_flow.abs() / a.area_m2;
    let static_drop = pa - pb;
    let total_drop = (pa + head(a)) - (pb + head(b));
    Ok(PressureLoss {
        from: from.into(),
        to: to.into(),
        static_drop_pa: static_drop,
        total_drop_pa: total_drop,
        reference_velocity_m_s: v_ref,
        loss_coefficient: total_drop / head(a),
    })
}

impl FlowBalance {
    /// A text report: the flow of each patch and the balance.
    pub fn report(&self) -> String {
        let mut out = String::from(ui_text::tr!(
            "post_processing.flow_balance.patch_area_m2_volume_flow_out"
        ));
        for p in &self.patches {
            out.push_str(&format!(
                "{}, {:.6e}, {:.6e}, {:.6e}\n",
                p.name, p.area_m2, p.volume_flow, p.mass_flow
            ));
        }
        out.push_str(&ui_text::tr!(
            "post_processing.flow_balance.inflow_kg_s_outflow_kg_s",
            inflow = format!("{:.6e}", self.inflow),
            outflow = format!("{:.6e}", self.outflow),
            imbalance_percent = format!("{:.4}", self.imbalance_percent)
        ));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ADV-37: a uniform and a listed patch value are both read, a missing one is not.
    #[test]
    fn test_adv_37_reads_uniform_and_listed_patch_fluxes() {
        let text = "boundaryField\n{\n    inlet\n    {\n        type calculated;\n        value nonuniform List<scalar> 3(-0.1 -0.2 -0.3);\n    }\n    outlet\n    {\n        type calculated;\n        value uniform 0.25;\n    }\n    wall { type calculated; }\n}\n";
        assert_eq!(
            patch_scalars(text, "inlet", 3),
            Some(vec![-0.1, -0.2, -0.3])
        );
        assert_eq!(patch_scalars(text, "outlet", 2), Some(vec![0.25, 0.25]));
        assert_eq!(patch_scalars(text, "wall", 2), None);
    }

    /// ADV-37: the area of a unit square split in a fan is 1.
    #[test]
    fn test_adv_37_polygon_area() {
        let pts = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ];
        assert!((polygon_area(&pts, &[0, 1, 2, 3]) - 1.0).abs() < 1e-12);
    }
}
