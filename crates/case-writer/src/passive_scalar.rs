//! ADV-35: a passive scalar released into a solved-flow pipe case. `add_tracer` adds one scalar
//! to a pipe case written by `pipe::write_pipe_case`: the field `0/<name>` (the scalar is 1 on
//! the inner `core_fraction` of the inlet radius and 0 outside it, 0 at the start), the
//! `div(phi,<name>)` scheme, its linear solver and an OpenFOAM `scalarTransport` function object
//! that solves it with the flow of `simpleFoam` every iteration. The walls and the wedge faces
//! let no scalar through, the outlet lets it leave.
//!
//! `tracer_balance` is the check: the scalar flow `sum(phi * s)` through the inlet and the outlet
//! faces of the solved case, and the difference between them as a percentage of the inflow.

use crate::pipe::PipeSpec;
use std::path::Path;

/// The scalar of a pipe case.
#[derive(Clone, Debug, PartialEq)]
pub struct Tracer {
    /// The field name (a letter, then letters and digits).
    pub name: String,
    /// The molecular diffusivity of the scalar, m2/s.
    pub diffusivity_m2_s: f64,
    /// The fraction of the inlet radius, from the axis, that carries the scalar (0 to 1).
    pub core_fraction: f64,
}

impl Default for Tracer {
    fn default() -> Self {
        Self {
            name: "tracer".into(),
            diffusivity_m2_s: 1e-9,
            core_fraction: 0.5,
        }
    }
}

impl Tracer {
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut chars = self.name.chars();
        if !chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            || !chars.all(|c| c.is_ascii_alphanumeric())
        {
            out.push(ui_text::tr!(
                "case_writer.passive_scalar.the_scalar_name_is_not_valid",
                value = self.name
            ));
        }
        if !self.diffusivity_m2_s.is_finite() || self.diffusivity_m2_s <= 0.0 {
            out.push(
                ui_text::tr!("case_writer.passive_scalar.the_scalar_diffusivity_must_be_above")
                    .into(),
            );
        }
        if !(self.core_fraction > 0.0 && self.core_fraction <= 1.0) {
            out.push(
                ui_text::tr!("case_writer.passive_scalar.the_fraction_of_the_inlet_that").into(),
            );
        }
        out
    }
}

/// The scalar flow through the inlet and the outlet of a solved case.
#[derive(Clone, Debug, PartialEq)]
pub struct TracerBalance {
    /// The scalar flow into the domain, (field unit) m3/s.
    pub inflow: f64,
    /// The scalar flow out of the domain.
    pub outflow: f64,
    /// `|inflow - outflow| / inflow`, percent.
    pub error_percent: f64,
}

fn write_err(rel: &str, e: std::io::Error) -> Vec<String> {
    vec![ui_text::tr!(
        "case_writer.passive_scalar.could_not_write_check_that_the",
        rel = rel,
        kind = e.kind()
    )]
}

fn read(dir: &Path, rel: &str) -> Result<String, Vec<String>> {
    std::fs::read_to_string(dir.join(rel)).map_err(|_| {
        vec![ui_text::tr!(
            "case_writer.passive_scalar.the_case_has_no_write_the",
            rel = rel
        )]
    })
}

/// Adds the scalar to the pipe case in `case_dir`.
pub fn add_tracer(case_dir: &Path, spec: &PipeSpec, tracer: &Tracer) -> Result<(), Vec<String>> {
    let mut problems = tracer.problems();
    problems.extend(spec.problems());
    if !problems.is_empty() {
        return Err(problems);
    }
    let name = &tracer.name;
    let mesh = spec.mesh();
    let centres = mesh.radial_centres(spec.diameter_m / 2.0);
    let radius = spec.diameter_m / 2.0;
    let values: String = centres
        .iter()
        .map(|r| {
            if *r < tracer.core_fraction * radius {
                "1\n"
            } else {
                "0\n"
            }
        })
        .collect();
    let header = |class: &str, object: &str| {
        format!(
            "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    object      {object};\n}}\n\n"
        )
    };

    let schemes = read(case_dir, "system/fvSchemes")?;
    let schemes = schemes.replacen(
        "divSchemes\n{\n",
        &format!("divSchemes\n{{\n    div(phi,{name}) bounded Gauss upwind;\n"),
        1,
    );
    std::fs::write(case_dir.join("system/fvSchemes"), schemes)
        .map_err(|e| write_err("system/fvSchemes", e))?;

    let solution = read(case_dir, "system/fvSolution")?;
    let solution = solution.replacen(
        "solvers\n{\n",
        &format!("solvers\n{{\n    {name} {{ solver smoothSolver; smoother symGaussSeidel; tolerance 1e-12; relTol 0; }}\n"),
        1,
    );
    std::fs::write(case_dir.join("system/fvSolution"), solution)
        .map_err(|e| write_err("system/fvSolution", e))?;

    let control = read(case_dir, "system/controlDict")?;
    let entry = format!(
        "    {name}Transport\n    {{\n        // ORION: passive scalar\n        type            scalarTransport;\n        libs            (solverFunctionObjects);\n        field           {name};\n        D               {:e};\n        resetOnStartUp  no;\n        executeControl  timeStep;\n        writeControl    writeTime;\n    }}\n",
        tracer.diffusivity_m2_s
    );
    let control = crate::functions_block::insert_or_append_functions_entry(control, &entry);
    std::fs::write(case_dir.join("system/controlDict"), control)
        .map_err(|e| write_err("system/controlDict", e))?;

    let field = format!(
        "{}dimensions      [0 0 0 0 0 0 0];\ninternalField   uniform 0;\nboundaryField\n{{\n    inlet {{ type fixedValue; value nonuniform List<scalar> {}\n(\n{values}); }}\n    outlet {{ type inletOutlet; inletValue uniform 0; value uniform 0; }}\n    wall {{ type zeroGradient; }}\n    front {{ type wedge; }}\n    back {{ type wedge; }}\n    axis {{ type empty; }}\n}}\n",
        header("volScalarField", name),
        centres.len()
    );
    std::fs::create_dir_all(case_dir.join("0")).map_err(|e| write_err("0", e))?;
    std::fs::write(case_dir.join("0").join(name), field)
        .map_err(|e| write_err(&format!("0/{name}"), e))?;
    Ok(())
}

/// The boundary values of `patch` in a field file: `value nonuniform List<scalar> N (...)` or a
/// `uniform` value repeated `faces` times.
fn patch_values(text: &str, patch: &str, faces: usize) -> Option<Vec<f64>> {
    let bf = text.find("boundaryField")?;
    let at = bf + text[bf..].find(&format!("\n    {patch}\n"))?;
    let block_end = at + text[at..].find("\n    }")?;
    let block = &text[at..block_end];
    let v = block.find("value")?;
    let rest = &block[v..];
    if let Some(u) = rest.strip_prefix("value") {
        let u = u.trim_start();
        if let Some(x) = u.strip_prefix("uniform") {
            let n: f64 = x.split(';').next()?.trim().parse().ok()?;
            return Some(vec![n; faces]);
        }
    }
    let open = rest.find('(')?;
    let close = rest.find(')')?;
    rest[open + 1..close]
        .split_whitespace()
        .map(|t| t.parse::<f64>().ok())
        .collect()
}

/// The scalar flow balance of the latest written time of the solved case (a pipe case with the
/// scalar `name`, solved by `simpleFoam`).
pub fn tracer_balance(case_dir: &Path, name: &str) -> Result<TracerBalance, String> {
    let mut best: Option<(f64, std::path::PathBuf)> = None;
    for e in std::fs::read_dir(case_dir)
        .map_err(|e| {
            ui_text::tr!(
                "case_writer.passive_scalar.could_not_read_the_case_folder",
                kind = e.kind()
            )
        })?
        .flatten()
    {
        if let Ok(t) = e.file_name().to_string_lossy().parse::<f64>() {
            if t > 0.0 && e.path().join(name).is_file() && best.as_ref().is_none_or(|b| t > b.0) {
                best = Some((t, e.path()));
            }
        }
    }
    let (_, dir) = best.ok_or_else(|| {
        ui_text::tr!(
            "case_writer.passive_scalar.the_case_has_no_written_result",
            name = name
        )
    })?;
    let field = std::fs::read_to_string(dir.join(name)).map_err(|_| {
        ui_text::tr!(
            "case_writer.passive_scalar.could_not_read_run_simplefoam_again",
            name = name
        )
    })?;
    let phi = std::fs::read_to_string(dir.join("phi")).map_err(|_| {
        ui_text::tr!("case_writer.passive_scalar.the_latest_time_has_no_phi").to_string()
    })?;
    // The face count of the inlet: the length of the scalar's own value list there.
    let ny = patch_values(&field, "inlet", 0)
        .map(|v| v.len())
        .filter(|n| *n > 0)
        .ok_or_else(|| {
            ui_text::tr!(
                "case_writer.passive_scalar.the_scalar_has_no_values_on",
                name = name
            )
        })?;
    let flow = |patch: &str| -> Result<f64, String> {
        let s = patch_values(&field, patch, ny).ok_or_else(|| {
            ui_text::tr!(
                "case_writer.passive_scalar.the_scalar_has_no_values_on_2",
                name = name,
                patch = patch
            )
        })?;
        let f = patch_values(&phi, patch, ny).ok_or_else(|| {
            ui_text::tr!(
                "case_writer.passive_scalar.phi_has_no_values_on_the",
                patch = patch
            )
        })?;
        if s.len() != ny || f.len() != ny {
            return Err(ui_text::tr!(
                "case_writer.passive_scalar.the_has_scalar_values_and_fluxes",
                patch = patch,
                s = s.len(),
                f = f.len(),
                ny = ny
            ));
        }
        Ok(s.iter().zip(&f).map(|(s, f)| s * f).sum())
    };
    // phi is positive out of the domain: the inlet flow is negative.
    let inflow = -flow("inlet")?;
    let outflow = flow("outlet")?;
    if inflow <= 0.0 {
        return Err(
            ui_text::tr!("case_writer.passive_scalar.no_scalar_enters_the_domain_check").into(),
        );
    }
    Ok(TracerBalance {
        inflow,
        outflow,
        error_percent: (inflow - outflow).abs() / inflow * 100.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_adv_35_patch_values_read_listed_and_uniform_values() {
        let text = "boundaryField\n{\n    inlet\n    {\n        type fixedValue;\n        value nonuniform List<scalar> 3(-1 -2 -3);\n    }\n    outlet\n    {\n        type calculated;\n        value uniform 0.5;\n    }\n}\n";
        assert_eq!(patch_values(text, "inlet", 3), Some(vec![-1.0, -2.0, -3.0]));
        assert_eq!(patch_values(text, "outlet", 2), Some(vec![0.5, 0.5]));
        assert_eq!(patch_values(text, "wall", 2), None);
    }

    #[test]
    fn test_adv_35_tracer_problems_name_the_fix() {
        let bad = Tracer {
            name: "1x".into(),
            diffusivity_m2_s: 0.0,
            core_fraction: 1.5,
        };
        let p = bad.problems();
        assert_eq!(p.len(), 3, "{p:?}");
        assert!(Tracer::default().problems().is_empty());
    }
}
