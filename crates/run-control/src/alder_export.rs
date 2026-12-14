//! ORN-C-008 / ORN-C-011: the aerodynamic exchange file ORION hands to ALDER (`orion-to-alder`
//! schema 0.1, `docs/contracts/alder-format.md`): forces per wall patch and for the whole model,
//! the force coefficients, the frame and references they were made with, who made them
//! (ORION version, OpenFOAM flavour and version), whether the run settled, and the SHA-256 of
//! every source file read, and the sectional loads along a span or body axis (ORN-C-009,
//! ADV-27, MIL-11).
//!
//! Every value is read from the case's own `system/controlDict` and `postProcessing/` output,
//! never assumed; a missing value is an `Err` that names it and the next action.

use std::path::Path;

use post_processing::forces_reader::{
    patch_forces_source_files, read_force_axes, read_force_breakdown, ForceBreakdownState,
    ForceUnits,
};
use toml::{Table, Value};

use crate::case_loads::{case_loads, CaseLoads, LoadOptions};
use crate::force_coeffs::{find_force_coeffs_file, read_force_coeffs_samples};
use crate::polar::{coefficients_settled, entry, read_references};

/// The exchange schema version this writer produces.
pub const SCHEMA_VERSION: &str = "0.1";

/// What the file says about its producer; the caller supplies the ORION version.
pub struct Producer<'a> {
    pub orion_version: &'a str,
}

fn num(v: f64) -> Value {
    Value::Float(v)
}

fn vec3(v: [f64; 3]) -> Value {
    Value::Array(v.iter().map(|x| num(*x)).collect())
}

fn unit(v: [f64; 3]) -> [f64; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / n, v[1] / n, v[2] / n]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn finite(v: &[f64]) -> bool {
    v.iter().all(|x| x.is_finite())
}

/// `rel` as `/`-separated text relative to the case folder.
fn rel_path(case_dir: &Path, path: &Path) -> String {
    path.strip_prefix(case_dir)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// The OpenFOAM version and flavour a solver log header names. ESI (OpenCFD) logs read
/// `Version: v2406` or, in their `Build` line, `... OPENFOAM=2406 ...`; Foundation logs read
/// `11` or `11-abc`.
fn version_and_flavour(raw: &str) -> (String, &'static str) {
    let raw = raw.trim();
    if let Some(rest) = raw.split("OPENFOAM=").nth(1) {
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            return (format!("v{digits}"), "esi");
        }
    }
    if raw.starts_with(['v', 'V']) {
        return (raw.to_string(), "esi");
    }
    (raw.to_string(), "openfoam_org")
}

fn controldict_entry(text: &str, key: &str) -> Option<String> {
    entry(text, key).map(str::to_string)
}

/// The cell count a mesh's `owner` header records (`note "nPoints:… nCells:N …"`).
fn cell_count(case_dir: &Path) -> Option<i64> {
    let text = std::fs::read_to_string(case_dir.join("constant/polyMesh/owner")).ok()?;
    let head: String = text.lines().take(30).collect::<Vec<_>>().join(" ");
    let rest = head.split("nCells:").nth(1)?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok().filter(|n| *n >= 1)
}

fn push_provenance(
    list: &mut Vec<Value>,
    covers: &str,
    case_dir: &Path,
    file: &Path,
) -> Result<(), String> {
    let hash = post_processing::provenance::file_sha256(file)?;
    let mut t = Table::new();
    t.insert("covers".into(), Value::String(covers.into()));
    t.insert("basis".into(), Value::String("computed".into()));
    t.insert(
        "source_file".into(),
        Value::String(rel_path(case_dir, file)),
    );
    t.insert("source_file_sha256".into(), Value::String(hash));
    list.push(Value::Table(t));
    Ok(())
}

/// One `[[sectional_loads]]` table: stations as a fraction of the span extent (0 at the lowest
/// face-centre coordinate), `n'` and the quarter-chord pitching moment per metre of span.
fn sectional_table(
    cl: &CaseLoads,
    surface: &str,
    pitch: [f64; 3],
    lift: [f64; 3],
    cfd_lift: Option<f64>,
) -> Table {
    let s = &cl.sections;
    let extent = s.axis_max - s.axis_min;
    let dot3 = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let eta: Vec<f64> = s
        .sections
        .iter()
        .map(|x| ((x.station - s.axis_min) / extent).clamp(0.0, 1.0))
        .collect();
    let n_prime: Vec<f64> = s
        .sections
        .iter()
        .map(|x| x.normal_force_per_metre)
        .collect();
    let m_prime: Vec<f64> = s
        .sections
        .iter()
        .map(|x| dot3(x.moment_quarter_chord, pitch) / x.width)
        .collect();
    let integrated: f64 = s.sections.iter().map(|x| dot3(x.force, lift)).sum();
    let tolerance = cfd_lift
        .map(|c| (integrated - c).abs() / c.abs().max(f64::MIN_POSITIVE))
        .unwrap_or(0.0)
        .min(1.0);
    let mut t = Table::new();
    t.insert("surface".into(), Value::String(surface.into()));
    t.insert(
        "eta".into(),
        Value::Array(eta.into_iter().map(num).collect()),
    );
    t.insert(
        "normal_force_per_span_n_m".into(),
        Value::Array(n_prime.into_iter().map(num).collect()),
    );
    t.insert(
        "moment_per_span_nm_m".into(),
        Value::Array(m_prime.into_iter().map(num).collect()),
    );
    t.insert("axis_frac_chord".into(), num(0.25));
    t.insert("integrated_normal_force_n".into(), num(integrated));
    t.insert("integration_tolerance".into(), num(tolerance));
    t
}

/// The exchange file's TOML text for the finished case in `case_dir`, from its latest results.
pub fn alder_exchange_toml(
    case_dir: &Path,
    producer: &Producer,
    loads: &LoadOptions,
) -> Result<String, String> {
    const FIX: &str = "Turn on force coefficients and force monitoring in Case Setup, write the \
                       case, and run it to completion";
    let dict = std::fs::read_to_string(case_dir.join("system").join("controlDict"))
        .map_err(|_| "system/controlDict could not be read; is this a case folder ORION set up?")?;
    // Reference values: the forceCoeffs object's own (never assumed).
    let refs = read_references(case_dir).map_err(|e| format!("{e}. {FIX}"))?;
    let coeffs_body = case_writer::functions_entry_names(&dict)
        .iter()
        .filter_map(|n| case_writer::functions_entry_body(&dict, n))
        .find(|b| entry(b, "type") == Some("forceCoeffs"))
        .unwrap_or_default();
    if entry(coeffs_body, "rhoInf").is_none() {
        return Err(
            "the forceCoeffs object in system/controlDict has no 'rhoInf' (freestream \
             density, kg/m3), so forces cannot be given in newtons. Enter the density in Case \
             Setup, write the case again and re-run it"
                .into(),
        );
    }
    let rho = refs.rho_inf;
    for (name, v) in [
        ("Aref", refs.a_ref_m2),
        ("lRef", refs.l_ref_m),
        ("magUInf", refs.mag_u_inf_mps),
        ("rhoInf", rho),
    ] {
        if !(v.is_finite() && v > 0.0) {
            return Err(format!(
                "the forceCoeffs object has {name} = {v}, which must be positive. Fix it in Case \
                 Setup and write the case again"
            ));
        }
    }
    for (name, d) in [("dragDir", refs.drag_dir), ("liftDir", refs.lift_dir)] {
        if !finite(&d) || d.iter().all(|c| *c == 0.0) {
            return Err(format!(
                "the forceCoeffs object has a zero {name}. Fix it in Case Setup and write the \
                 case again"
            ));
        }
    }
    let lift = unit(refs.lift_dir);
    let drag = unit(refs.drag_dir);
    let pitch = read_force_axes(case_dir)
        .map(|a| a.pitch)
        .unwrap_or_else(|| cross(lift, drag));
    let pitch = unit(pitch);
    if !finite(&pitch) {
        return Err(
            "the forceCoeffs object's pitchAxis is zero or lift and drag are parallel. \
                    Fix it in Case Setup and write the case again"
                .into(),
        );
    }

    // OpenFOAM identity.
    let of_version = post_processing::provenance::openfoam_version_from_logs(case_dir).ok_or(
        "no solver log (log.*) in the case names the OpenFOAM version. Run the case from \
                ORION so its solver log is kept, then export again",
    )?;

    // Coefficients.
    let coeffs_file = find_force_coeffs_file(case_dir)
        .ok_or_else(|| format!("no forceCoeffs output under postProcessing/. {FIX}"))?;
    let samples = read_force_coeffs_samples(&coeffs_file).unwrap_or_default();
    let last = samples
        .last()
        .ok_or("the forceCoeffs output has no data rows. Run the case first")?;
    if !finite(&[last.cl, last.cd, last.cm, last.time]) {
        return Err(
            "the last forceCoeffs row has a non-finite value; the run diverged. Fix the \
                    case and run it again"
                .into(),
        );
    }

    // Forces: every `<patch>_forces` object of type forces.
    let mut patches: Vec<String> = case_writer::functions_entry_names(&dict)
        .into_iter()
        .filter(|n| {
            n.ends_with("_forces")
                && case_writer::functions_entry_body(&dict, n)
                    .is_some_and(|b| entry(b, "type") == Some("forces"))
        })
        .map(|n| n.trim_end_matches("_forces").to_string())
        .collect();
    patches.sort();
    if patches.is_empty() {
        return Err(format!(
            "system/controlDict has no '<patch>_forces' force monitoring objects. {FIX}"
        ));
    }
    let p_unit = std::fs::read_to_string(case_dir.join("0").join("p"))
        .ok()
        .and_then(|t| post_processing::field_reader::parse_dimensions(&t))
        .map(post_processing::field_reader::unit_label)
        .ok_or(
            "0/p has no readable 'dimensions' entry, so the force units are unknown. Write \
                the case again from Case Setup",
        )?;
    let breakdown = match read_force_breakdown(case_dir, &patches, &p_unit) {
        ForceBreakdownState::Ready(b) => b,
        ForceBreakdownState::Unavailable(m) => return Err(m),
        ForceBreakdownState::NoWallPatches | ForceBreakdownState::MonitoringOff => {
            return Err(format!("the case has no force monitoring output. {FIX}"))
        }
    };
    if breakdown.units == ForceUnits::PerUnitDensity {
        return Err(
            "the forces are per unit density (rhoInf 1 from an older case), not newtons. \
                    Enter the freestream density in Case Setup, write the case again and re-run \
                    it"
            .into(),
        );
    }
    if breakdown
        .moment_centre
        .iter()
        .zip(refs.cof_r_m)
        .any(|(a, b)| (a - b).abs() > 1e-9)
    {
        return Err(
            "the forces objects and the forceCoeffs object use different CofR moment \
                    centres. Set one moment centre in Case Setup, write the case again and \
                    re-run it"
                .into(),
        );
    }

    // --- assemble ---
    let mut root = Table::new();
    root.insert(
        "schema_version".into(),
        Value::String(SCHEMA_VERSION.into()),
    );

    let mut prod = Table::new();
    prod.insert("tool".into(), Value::String("ORION".into()));
    prod.insert(
        "tool_version".into(),
        Value::String(producer.orion_version.into()),
    );
    let (of_version, flavour) = version_and_flavour(&of_version);
    prod.insert("openfoam_flavour".into(), Value::String(flavour.into()));
    prod.insert("openfoam_version".into(), Value::String(of_version));
    root.insert("producer".into(), Value::Table(prod));

    let mut case = Table::new();
    let name = case_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "case".into());
    case.insert("name".into(), Value::String(name));
    case.insert(
        "solver".into(),
        Value::String(controldict_entry(&dict, "application").ok_or(
            "system/controlDict has no 'application' (solver) entry. Write the case again \
                 from Case Setup",
        )?),
    );
    if let Some(n) = cell_count(case_dir) {
        case.insert("cell_count".into(), Value::Integer(n));
    }
    case.insert("result_time".into(), num(last.time));
    case.insert(
        "converged".into(),
        Value::Boolean(coefficients_settled(&samples)),
    );
    if let Ok(u) = crate::polar::read_freestream(case_dir) {
        case.insert("alpha_deg".into(), num(u[2].atan2(u[0]).to_degrees()));
    }
    root.insert("case".into(), Value::Table(case));

    let mut frame = Table::new();
    frame.insert("lift_dir".into(), vec3(lift));
    frame.insert("drag_dir".into(), vec3(drag));
    frame.insert("pitch_axis".into(), vec3(pitch));
    frame.insert("centre_of_rotation_m".into(), vec3(refs.cof_r_m));
    root.insert("frame".into(), Value::Table(frame));

    let mut reference = Table::new();
    reference.insert("area_m2".into(), num(refs.a_ref_m2));
    reference.insert("length_m".into(), num(refs.l_ref_m));
    reference.insert("speed_ms".into(), num(refs.mag_u_inf_mps));
    reference.insert("density_kgm3".into(), num(rho));
    root.insert("reference".into(), Value::Table(reference));

    let mut forces = Vec::new();
    for row in &breakdown.rows {
        let all = [
            row.force.pressure,
            row.force.viscous,
            row.moment.pressure,
            row.moment.viscous,
        ];
        if !all.iter().all(|v| finite(v)) {
            return Err(format!(
                "the forces of patch '{}' contain a non-finite value; the run diverged. Fix the \
                 case and run it again",
                row.patch
            ));
        }
        let mut t = Table::new();
        let patch = if row.patch == "Total" {
            "__total__"
        } else {
            row.patch.as_str()
        };
        t.insert("patch".into(), Value::String(patch.into()));
        t.insert("force_pressure_n".into(), vec3(row.force.pressure));
        t.insert("force_viscous_n".into(), vec3(row.force.viscous));
        t.insert("moment_pressure_nm".into(), vec3(row.moment.pressure));
        t.insert("moment_viscous_nm".into(), vec3(row.moment.viscous));
        forces.push(Value::Table(t));
    }
    root.insert("forces".into(), Value::Array(forces));

    let mut c = Table::new();
    c.insert("cl".into(), num(last.cl));
    c.insert("cd".into(), num(last.cd));
    c.insert("cm_pitch".into(), num(last.cm));
    root.insert("coefficients".into(), Value::Table(c));

    // Sectional loads (ORN-C-009) from the latest time's surface pressure.
    let cl = case_loads(case_dir, loads).map_err(|e| format!("sectional loads: {e}"))?;
    let surface = loads
        .surface
        .clone()
        .unwrap_or_else(|| cl.patches.join("+"));
    // The CFD force the strips must add up to: the forces objects' lift of the same patches
    // (pressure only when the face loads carry no viscous traction).
    let lift_unit = lift;
    let cfd_lift: Option<f64> = {
        let rows: Vec<_> = cl
            .patches
            .iter()
            .map(|p| breakdown.rows.iter().find(|r| &r.patch == p))
            .collect();
        rows.iter().all(Option::is_some).then(|| {
            rows.iter()
                .flatten()
                .map(|r| {
                    let f = if cl.loads.viscous_included {
                        r.force.total()
                    } else {
                        r.force.pressure
                    };
                    f[0] * lift_unit[0] + f[1] * lift_unit[1] + f[2] * lift_unit[2]
                })
                .sum()
        })
    };
    root.insert(
        "sectional_loads".into(),
        Value::Array(vec![Value::Table(sectional_table(
            &cl, &surface, pitch, lift_unit, cfd_lift,
        ))]),
    );

    // Provenance: SHA-256 of every source file read.
    let mut prov = Vec::new();
    let time_dir = case_dir.join(&cl.time);
    push_provenance(&mut prov, "sectional_loads", case_dir, &time_dir.join("p"))?;
    if cl.loads.viscous_included {
        push_provenance(
            &mut prov,
            "sectional_loads (viscous)",
            case_dir,
            &time_dir.join("wallShearStress"),
        )?;
    }
    for patch in &patches {
        for file in patch_forces_source_files(case_dir, patch) {
            push_provenance(&mut prov, &format!("forces ({patch})"), case_dir, &file)?;
        }
    }
    push_provenance(&mut prov, "coefficients", case_dir, &coeffs_file)?;
    push_provenance(
        &mut prov,
        "reference and frame",
        case_dir,
        &case_dir.join("system").join("controlDict"),
    )?;
    root.insert("provenance".into(), Value::Array(prov));

    let text = toml::to_string(&root).map_err(|e| format!("could not format the export ({e})"))?;
    Ok(format!(
        "# ORION v{} -> ALDER aero exchange (orion-to-alder schema {SCHEMA_VERSION})\n{text}",
        producer.orion_version
    ))
}
