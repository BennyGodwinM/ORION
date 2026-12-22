//! INT-11: run the same project in SU2. `orion su2-case` reads a meshed 2D OpenFOAM case (its
//! mesh, patch types, freestream fields and gas) and writes an SU2 mesh and configuration beside
//! it in `su2/`; `orion su2-run` runs `SU2_CFD` there; `orion su2-compare` puts the drag
//! coefficient of the two solvers side by side. The command always says which solver it used.
//!
//! Both solvers must solve the same physics for the numbers to be comparable, so the case is
//! read for a perfect gas with constant viscosity and Prandtl number (`transport const`), laminar
//! flow, and the patch types `wall` (isothermal when `T` is fixed there, adiabatic otherwise),
//! `symmetryPlane` and `patch` (a far-field). Anything else is refused with the way out.
//! `SU2_CFD` is run with an argument list, never through a shell.

use case_writer::gas_properties::RR;
use regex::Regex;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The folder of an SU2 run inside the case.
pub const SU2_DIR: &str = "su2";
/// The mesh and configuration written into it.
pub const MESH_FILE: &str = "mesh.su2";
pub const CONFIG_FILE: &str = "su2.cfg";
/// The solver log of an SU2 run, in the case folder like an OpenFOAM `log.<solver>`.
pub const LOG_FILE: &str = "log.SU2_CFD";
/// The wall patch the force coefficients are taken from.
pub const FORCE_PATCH: &str = "plate";

/// What SU2 needs, read from the OpenFOAM case.
#[derive(Clone, Debug, PartialEq)]
pub struct Su2Setup {
    pub mach: f64,
    pub speed_m_s: f64,
    pub temperature_k: f64,
    pub pressure_pa: f64,
    pub gamma: f64,
    pub gas_constant: f64,
    pub viscosity_pa_s: f64,
    pub prandtl: f64,
    pub far_field: Vec<String>,
    pub symmetry: Vec<String>,
    /// Wall name and its temperature: `Some(K)` isothermal, `None` adiabatic.
    pub walls: Vec<(String, Option<f64>)>,
    pub monitoring: Vec<String>,
    pub ref_length_m: f64,
    pub iterations: u32,
    /// First-order Roe (no reconstruction): the form that converges to residual 1e-11 here.
    pub first_order: bool,
}

fn read(case: &Path, rel: &str) -> Result<String, String> {
    std::fs::read_to_string(case.join(rel)).map_err(|_| {
        format!("{rel} is missing from the case. Write the case and run blockMesh first")
    })
}

fn numbers(text: &str) -> Vec<f64> {
    text.replace(['(', ')'], " ")
        .split_whitespace()
        .filter_map(|t| t.parse().ok())
        .collect()
}

fn uniform(text: &str, field: &str) -> Result<Vec<f64>, String> {
    let re = Regex::new(r"internalField\s+uniform\s+(\([^)]*\)|[^;\s]+)\s*;").unwrap();
    let v = re
        .captures(text)
        .map(|c| numbers(&c[1]))
        .filter(|v| !v.is_empty())
        .ok_or_else(|| {
            format!("{field} has no uniform internalField. SU2 starts from a uniform freestream; set one in 0/{field}")
        })?;
    Ok(v)
}

fn keyword(text: &str, name: &str) -> Option<f64> {
    Regex::new(&format!(r"\b{name}\s+([-+0-9.eE]+)\s*;"))
        .unwrap()
        .captures(text)
        .and_then(|c| c[1].parse().ok())
}

/// The `type` and the `value` of the named patch in a field file.
fn patch_condition(text: &str, patch: &str) -> Option<(String, Option<f64>)> {
    let block = Regex::new(&format!(r"(?s)\b{}\s*\{{([^}}]*)\}}", regex::escape(patch))).unwrap();
    let body = block.captures(text)?.get(1)?.as_str().to_string();
    let kind = Regex::new(r"type\s+(\w+)")
        .unwrap()
        .captures(&body)?
        .get(1)?
        .as_str()
        .to_string();
    let value = Regex::new(r"value\s+uniform\s+([-+0-9.eE]+)")
        .unwrap()
        .captures(&body)
        .and_then(|c| c[1].parse().ok());
    Some((kind, value))
}

/// Reads the setup from a meshed case.
pub fn read_setup(case: &Path) -> Result<Su2Setup, String> {
    let thermo = read(case, "constant/thermophysicalProperties")?;
    if !Regex::new(r"transport\s+const\s*;")
        .unwrap()
        .is_match(&thermo)
    {
        return Err(
            "The case's viscosity is not constant, so SU2 would solve different physics. Use \
             `transport const` in constant/thermophysicalProperties (for the plate: \
             `orion hypersonic-plate --constant-properties`)"
                .into(),
        );
    }
    let need = |name: &str| {
        keyword(&thermo, name).ok_or_else(|| {
            format!("constant/thermophysicalProperties has no {name}. Add it and try again")
        })
    };
    let (mol_weight, cp, mu, pr) = (need("molWeight")?, need("Cp")?, need("mu")?, need("Pr")?);
    let gas_constant = RR / mol_weight;
    let gamma = cp / (cp - gas_constant);
    let t_text = read(case, "0/T")?;
    let u = uniform(&read(case, "0/U")?, "U")?;
    let p = uniform(&read(case, "0/p")?, "p")?;
    let t = uniform(&t_text, "T")?;
    let speed = (u[0] * u[0] + u[1] * u[1]).sqrt();
    if speed <= 0.0 || u[1].abs() > 1e-9 * speed {
        return Err("The freestream must run along x. Set U to (speed 0 0) in 0/U".into());
    }
    let sound = (gamma * gas_constant * t[0]).sqrt();
    let mut setup = Su2Setup {
        mach: speed / sound,
        speed_m_s: speed,
        temperature_k: t[0],
        pressure_pa: p[0],
        gamma,
        gas_constant,
        viscosity_pa_s: mu,
        prandtl: pr,
        far_field: Vec::new(),
        symmetry: Vec::new(),
        walls: Vec::new(),
        monitoring: Vec::new(),
        ref_length_m: 1.0,
        iterations: 3000,
        first_order: false,
    };
    let boundary = read(case, "constant/polyMesh/boundary")?;
    let patches = meshing::patch_faces::parse_boundary(&boundary)?;
    for patch in patches.iter().filter(|p| p.patch_type != "empty") {
        match patch.patch_type.as_str() {
            "wall" => {
                let wall = match patch_condition(&t_text, &patch.name) {
                    Some((k, Some(v))) if k == "fixedValue" => Some(v),
                    Some((k, _)) if k == "zeroGradient" => None,
                    _ => {
                        return Err(format!(
                            "Wall {} has a temperature condition SU2 has no match for. Use \
                             fixedValue or zeroGradient for T there",
                            patch.name
                        ))
                    }
                };
                setup.walls.push((patch.name.clone(), wall));
                setup.monitoring.push(patch.name.clone());
            }
            "symmetryPlane" | "symmetry" => setup.symmetry.push(patch.name.clone()),
            "patch" => setup.far_field.push(patch.name.clone()),
            other => {
                return Err(format!(
                    "Patch {} has the type {other}, which SU2 has no marker for. Use wall, \
                     symmetryPlane or patch",
                    patch.name
                ))
            }
        }
    }
    if setup.walls.is_empty() {
        return Err("The case has no wall patch. SU2 needs a body to compute forces on".into());
    }
    if let Some(wall) = setup.monitoring.first() {
        let (length, _) = meshing::su2_mesh::patch_extent(case, wall)?;
        setup.ref_length_m = length;
    }
    Ok(setup)
}

/// The text of the SU2 configuration (compressible laminar Navier-Stokes, Roe with a limited
/// second-order reconstruction, implicit Euler with an adaptive CFL).
pub fn config_text(setup: &Su2Setup) -> String {
    let list = |names: &[String]| names.join(", ");
    let mut out = String::from(
        "% ORION: SU2 configuration written from the OpenFOAM case (orion su2-case).\n\
         SOLVER= NAVIER_STOKES\nKIND_TURB_MODEL= NONE\n",
    );
    out.push_str(&format!(
        "MACH_NUMBER= {}\nAOA= 0.0\nSIDESLIP_ANGLE= 0.0\n\
         INIT_OPTION= TD_CONDITIONS\nFREESTREAM_OPTION= TEMPERATURE_FS\n\
         FREESTREAM_PRESSURE= {}\nFREESTREAM_TEMPERATURE= {}\n\
         FLUID_MODEL= IDEAL_GAS\nGAMMA_VALUE= {}\nGAS_CONSTANT= {}\n\
         VISCOSITY_MODEL= CONSTANT_VISCOSITY\nMU_CONSTANT= {:e}\n\
         CONDUCTIVITY_MODEL= CONSTANT_PRANDTL\nPRANDTL_LAM= {}\n\
         REF_DIMENSIONALIZATION= DIMENSIONAL\nREF_ORIGIN_MOMENT_X= 0.0\n\
         REF_ORIGIN_MOMENT_Y= 0.0\nREF_ORIGIN_MOMENT_Z= 0.0\n\
         REF_LENGTH= {}\nREF_AREA= {}\n",
        setup.mach,
        setup.pressure_pa,
        setup.temperature_k,
        setup.gamma,
        setup.gas_constant,
        setup.viscosity_pa_s,
        setup.prandtl,
        setup.ref_length_m,
        setup.ref_length_m,
    ));
    let isothermal: Vec<String> = setup
        .walls
        .iter()
        .filter_map(|(n, t)| t.map(|t| format!("{n}, {t}")))
        .collect();
    let adiabatic: Vec<String> = setup
        .walls
        .iter()
        .filter(|(_, t)| t.is_none())
        .map(|(n, _)| format!("{n}, 0.0"))
        .collect();
    if !isothermal.is_empty() {
        out.push_str(&format!(
            "MARKER_ISOTHERMAL= ( {} )\n",
            isothermal.join(", ")
        ));
    }
    if !adiabatic.is_empty() {
        out.push_str(&format!("MARKER_HEATFLUX= ( {} )\n", adiabatic.join(", ")));
    }
    if !setup.symmetry.is_empty() {
        out.push_str(&format!("MARKER_SYM= ( {} )\n", list(&setup.symmetry)));
    }
    if !setup.far_field.is_empty() {
        out.push_str(&format!("MARKER_FAR= ( {} )\n", list(&setup.far_field)));
    }
    out.push_str(&format!(
        "MARKER_MONITORING= ( {} )\nMARKER_PLOTTING= ( {} )\n\
         NUM_METHOD_GRAD= WEIGHTED_LEAST_SQUARES\nCFL_NUMBER= 5.0\nCFL_ADAPT= YES\n\
         CFL_ADAPT_PARAM= ( 0.5, 1.2, 1.0, 100.0 )\n\
         CONV_NUM_METHOD_FLOW= ROE\nMUSCL_FLOW= {}\nSLOPE_LIMITER_FLOW= VAN_ALBADA_EDGE\n\
         TIME_DISCRE_FLOW= EULER_IMPLICIT\n\
         LINEAR_SOLVER= FGMRES\nLINEAR_SOLVER_PREC= ILU\nLINEAR_SOLVER_ERROR= 1e-6\n\
         LINEAR_SOLVER_ITER= 10\nITER= {}\nCONV_FIELD= RMS_DENSITY\nCONV_RESIDUAL_MINVAL= -11\n\
         CONV_STARTITER= 10\nCONV_CAUCHY_ELEMS= 100\nCONV_CAUCHY_EPS= 1e-9\n\
         MESH_FILENAME= {MESH_FILE}\nMESH_FORMAT= SU2\nTABULAR_FORMAT= CSV\n\
         CONV_FILENAME= history\nOUTPUT_FILES= ( RESTART_ASCII, PARAVIEW )\n\
         SCREEN_OUTPUT= ( INNER_ITER, RMS_DENSITY, LIFT, DRAG )\n\
         HISTORY_OUTPUT= ( ITER, RMS_RES, AERO_COEFF )\n",
        list(&setup.monitoring),
        list(&setup.monitoring),
        if setup.first_order { "NO" } else { "YES" },
        setup.iterations
    ));
    out
}

/// Writes `<case>/su2/mesh.su2` and `<case>/su2/su2.cfg` from the meshed case, and returns the
/// setup. The mesh summary line says how many cells and markers went in.
pub fn write_case(
    case: &Path,
    first_order: bool,
) -> Result<(Su2Setup, meshing::su2_mesh::Su2Summary), String> {
    let mut setup = read_setup(case)?;
    setup.first_order = first_order;
    if first_order {
        setup.iterations = 20000;
    }
    let (mesh, summary) = meshing::su2_mesh::su2_text(case)?;
    let dir = case.join(SU2_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| {
        format!(
            "Could not create the su2 folder in the case ({}). Choose a folder you can write to",
            e.kind()
        )
    })?;
    std::fs::write(dir.join(MESH_FILE), mesh)
        .and_then(|()| std::fs::write(dir.join(CONFIG_FILE), config_text(&setup)))
        .map_err(|e| {
            format!(
                "Could not write the SU2 files ({}). Choose a folder you can write to",
                e.kind()
            )
        })?;
    Ok((setup, summary))
}

/// The SU2 solver program: `ORION_SU2` when set, else `SU2_CFD` on the PATH.
pub fn solver_program() -> PathBuf {
    std::env::var_os("ORION_SU2")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("SU2_CFD"))
}

/// The columns of the last row of an SU2 `history.csv`, by column name.
pub fn read_history(text: &str) -> Result<std::collections::BTreeMap<String, f64>, String> {
    let clean = |s: &str| s.trim().trim_matches('"').trim().to_string();
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let header: Vec<String> = lines
        .next()
        .ok_or("the SU2 history is empty. Run su2-run again")?
        .split(',')
        .map(clean)
        .collect();
    let last = lines
        .next_back()
        .ok_or("the SU2 history has no iterations. Run su2-run again")?;
    let row: Vec<f64> = last
        .split(',')
        .map(|v| clean(v).parse().unwrap_or(f64::NAN))
        .collect();
    Ok(header.into_iter().zip(row).collect())
}

/// The result of an SU2 run.
#[derive(Clone, Debug, PartialEq)]
pub struct Su2Result {
    pub version: String,
    pub iterations: u32,
    pub cd: f64,
    pub cl: f64,
    pub rms_density: f64,
}

/// Reads `<case>/su2/history.csv`.
pub fn read_result(case: &Path) -> Result<Su2Result, String> {
    let text = std::fs::read_to_string(case.join(SU2_DIR).join("history.csv"))
        .map_err(|_| "No SU2 history yet. Run 'orion su2-run <case>' first".to_string())?;
    let h = read_history(&text)?;
    let get = |k: &str| {
        h.get(k)
            .copied()
            .ok_or_else(|| format!("the SU2 history has no {k} column. Run su2-run again"))
    };
    let log = std::fs::read_to_string(case.join(LOG_FILE)).unwrap_or_default();
    let version = Regex::new(r"Release\s+([0-9][0-9.]*)")
        .unwrap()
        .captures(&log)
        .map_or_else(|| "SU2".to_string(), |c| format!("SU2 v{}", &c[1]));
    Ok(Su2Result {
        version,
        iterations: get("Inner_Iter")? as u32 + 1,
        cd: get("CD")?,
        cl: get("CL")?,
        rms_density: get("rms[Rho]")?,
    })
}

/// Runs the solver in `<case>/su2` with its output going to `<case>/log.SU2_CFD`.
pub fn run(case: &Path, program: &Path) -> Result<Su2Result, String> {
    let dir = case.join(SU2_DIR);
    if !dir.join(CONFIG_FILE).is_file() {
        return Err("The case has no su2 folder. Run 'orion su2-case <case>' first".into());
    }
    let log = std::fs::File::create(case.join(LOG_FILE)).map_err(|e| {
        format!(
            "Could not write the SU2 log ({}). Choose a folder you can write to",
            e.kind()
        )
    })?;
    let err = log
        .try_clone()
        .map_err(|e| format!("Could not write the SU2 log ({})", e.kind()))?;
    let status = Command::new(program)
        .arg(CONFIG_FILE)
        .current_dir(&dir)
        .stdout(log)
        .stderr(err)
        .status()
        .map_err(|e| {
            format!(
                "SU2_CFD could not start ({e}). Install SU2 and put SU2_CFD on the PATH, or set \
                 ORION_SU2 to its full path"
            )
        })?;
    if !status.success() {
        return Err(format!(
            "SU2_CFD stopped with an error ({status}). See {LOG_FILE} in the case folder"
        ));
    }
    read_result(case)
}

/// The OpenFOAM drag coefficient of the force patch: its x force over the dynamic pressure, the
/// patch length and the thickness of the mesh.
pub fn openfoam_cd(case: &Path, setup: &Su2Setup) -> Result<f64, String> {
    let forces =
        post_processing::forces_reader::read_patch_forces(case, FORCE_PATCH).map_err(|_| {
            format!(
                "The case has no forces for {FORCE_PATCH} yet. Run the OpenFOAM solver in the \
                 case first"
            )
        })?;
    let (length, span) = meshing::su2_mesh::patch_extent(case, FORCE_PATCH)?;
    let rho = setup.pressure_pa / (setup.gas_constant * setup.temperature_k);
    let q = 0.5 * rho * setup.speed_m_s * setup.speed_m_s;
    Ok(forces.force.total()[0] / (q * length * span))
}

/// The two drag coefficients and how far apart they are, as a percentage of the OpenFOAM value.
#[derive(Clone, Debug, PartialEq)]
pub struct Comparison {
    pub openfoam_cd: f64,
    pub su2_cd: f64,
    pub difference_percent: f64,
}

pub fn compare(case: &Path) -> Result<Comparison, String> {
    let setup = read_setup(case)?;
    let of = openfoam_cd(case, &setup)?;
    let su2 = read_result(case)?;
    Ok(Comparison {
        openfoam_cd: of,
        su2_cd: su2.cd,
        difference_percent: 100.0 * (su2.cd - of).abs() / of.abs(),
    })
}

fn fail(message: &str) -> i32 {
    eprintln!("Error: {message}");
    crate::cli::EXIT_OPERATIONAL_FAILURE
}

/// `orion su2-case`: see `Command::Su2Case`.
pub fn cli_case(case: &Path, first_order: bool) -> i32 {
    match write_case(case, first_order) {
        Ok((setup, summary)) => {
            println!(
                "su2-case: solver SU2, {} cells, markers {}, Mach {:.3}, Re/m {:.3e}; written to {}/{}",
                summary.cells,
                summary
                    .markers
                    .iter()
                    .map(|(n, c)| format!("{n} ({c})"))
                    .collect::<Vec<_>>()
                    .join(", "),
                setup.mach,
                setup.pressure_pa / (setup.gas_constant * setup.temperature_k)
                    * setup.speed_m_s
                    / setup.viscosity_pa_s,
                SU2_DIR,
                CONFIG_FILE
            );
            crate::cli::EXIT_SUCCESS
        }
        Err(e) => fail(&e),
    }
}

/// `orion su2-run`: see `Command::Su2Run`.
pub fn cli_run(case: &Path) -> i32 {
    match run(case, &solver_program()) {
        Ok(r) => {
            println!(
                "su2-run: solver {}, {} iterations, residual rms[Rho] {:.2}, CD {:.6e}, CL {:.6e}",
                r.version, r.iterations, r.rms_density, r.cd, r.cl
            );
            crate::cli::EXIT_SUCCESS
        }
        Err(e) => fail(&e),
    }
}

/// `orion su2-compare`: see `Command::Su2Compare`.
pub fn cli_compare(case: &Path, limit: f64) -> i32 {
    match compare(case) {
        Ok(c) => {
            println!(
                "su2-compare: drag coefficient OpenFOAM {:.6e}, SU2 {:.6e}, difference {:.2} percent (limit {limit} percent)",
                c.openfoam_cd, c.su2_cd, c.difference_percent
            );
            if c.difference_percent <= limit {
                crate::cli::EXIT_SUCCESS
            } else {
                eprintln!(
                    "Error: the solvers differ by more than {limit} percent. Check that both \
                     runs converged and use the same mesh"
                );
                crate::cli::EXIT_OPERATIONAL_FAILURE
            }
        }
        Err(e) => fail(&e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// INT-11: the solver version is taken from the banner SU2 prints.
    #[test]
    fn test_int_11_version_comes_from_the_su2_banner() {
        let dir = std::env::temp_dir().join(format!("orion-su2-version-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(SU2_DIR)).unwrap();
        std::fs::write(
            dir.join(SU2_DIR).join("history.csv"),
            "\"Inner_Iter\",\"rms[Rho]\",\"CD\",\"CL\"\n 0, -5.0, 0.002, 0.0\n",
        )
        .unwrap();
        std::fs::write(
            dir.join(LOG_FILE),
            "|   / __| | | |_  )   Release 8.1.0 \"Harrier\"   |\n",
        )
        .unwrap();
        let r = read_result(&dir).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(r.version, "SU2 v8.1.0");
    }

    /// INT-11: SU2's history is read by column name from the last row, with quotes around the
    /// names.
    #[test]
    fn test_int_11_history_reads_the_last_row_by_name() {
        let text =
            "\"Inner_Iter\",\"rms[Rho]\",\"CL\",\"CD\"\n0, -3.0, 0.1, 0.5\n1, -4.5, 0.2, 0.25\n";
        let h = read_history(text).unwrap();
        assert_eq!(h["Inner_Iter"], 1.0);
        assert_eq!(h["CD"], 0.25);
        assert_eq!(h["rms[Rho]"], -4.5);
        assert!(read_history("").is_err());
        assert!(read_history("\"CD\"\n").is_err());
    }

    fn setup() -> Su2Setup {
        Su2Setup {
            mach: 2.0,
            speed_m_s: 590.0,
            temperature_k: 216.65,
            pressure_pa: 5529.0,
            gamma: 1.4,
            gas_constant: 287.1,
            viscosity_pa_s: 1.8e-5,
            prandtl: 0.71,
            far_field: vec!["inlet".into(), "top".into(), "outlet".into()],
            symmetry: vec!["slip".into()],
            walls: vec![("plate".into(), Some(300.0))],
            monitoring: vec!["plate".into()],
            ref_length_m: 0.1,
            iterations: 100,
            first_order: false,
        }
    }

    /// INT-11: `--first-order` turns the reconstruction off.
    #[test]
    fn test_int_11_first_order_switches_the_reconstruction_off() {
        let mut s = setup();
        assert!(config_text(&s).contains("MUSCL_FLOW= YES"));
        s.first_order = true;
        let text = config_text(&s);
        assert!(text.contains("MUSCL_FLOW= NO"));
        assert!(text.contains("CONV_NUM_METHOD_FLOW= ROE"));
    }

    /// INT-11: the configuration names the freestream, the constant-viscosity gas and one marker
    /// line per boundary kind.
    #[test]
    fn test_int_11_config_has_the_gas_and_the_markers() {
        let text = config_text(&setup());
        for want in [
            "SOLVER= NAVIER_STOKES",
            "MACH_NUMBER= 2",
            "VISCOSITY_MODEL= CONSTANT_VISCOSITY",
            "MU_CONSTANT= 1.8e-5",
            "MARKER_ISOTHERMAL= ( plate, 300 )",
            "MARKER_SYM= ( slip )",
            "MARKER_FAR= ( inlet, top, outlet )",
            "MARKER_MONITORING= ( plate )",
            "REF_AREA= 0.1",
        ] {
            assert!(text.contains(want), "{want} missing from\n{text}");
        }
        let mut adiabatic = setup();
        adiabatic.walls = vec![("plate".into(), None)];
        assert!(config_text(&adiabatic).contains("MARKER_HEATFLUX= ( plate, 0.0 )"));
    }

    /// INT-11: a case with Sutherland viscosity is refused with the way out, because SU2 would
    /// solve different physics.
    #[test]
    fn test_int_11_sutherland_case_is_refused() {
        let dir = std::env::temp_dir().join(format!("orion-su2-case-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("constant")).unwrap();
        std::fs::write(
            dir.join("constant/thermophysicalProperties"),
            "transport sutherland;\n",
        )
        .unwrap();
        let err = read_setup(&dir).unwrap_err();
        assert!(err.contains("transport const"), "{err}");
    }
}
