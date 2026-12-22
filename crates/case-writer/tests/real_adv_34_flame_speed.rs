//! ADV-34.1 on the real solver: a premixed methane/air laminar flame in a 1D tube, written by
//! ORION's reacting family with an IMPORTED one-step mechanism (the tutorial chemistry with its
//! pre-exponential factor set from `ORION_ADV34_A`), ignited at the closed end by a slab of hot
//! burnt gas. The flame front (the T = 1200 K crossing) moves at `V` in the tube; the unburnt
//! gas ahead of it is pushed by the burnt gas' expansion at `u`, so the laminar flame speed
//! (the speed of the front relative to the unburnt gas) is `S = V - u`. It is compared with the
//! published value.
//!
//! Opt-in: `ORION_ADV34_OUT` = an empty folder, `ORION_OPENFOAM_BASHRC` = the installation's
//! `etc/bashrc`; optional `ORION_ADV34_A` (rate constant), `ORION_ADV34_CELLS` (default 1600),
//! `ORION_ADV34_END` (end time, s), then
//! `cargo test -p case-writer --release --test real_adv_34_flame_speed -- --ignored --nocapture`.

use case_writer::chemistry_import::import_chemistry;
use case_writer::dict_writer::write_case;
use case_writer::preflight::mesh_patches;
use case_writer::reacting_chemistry::{REACTIONS_BODY, THERMO_BODY};
use case_writer::units::LengthUnit;
use case_writer::wizard_state::{MeshPatch, PatchRole, SolverFamily, WizardState};
use std::path::Path;

/// Tube length, m.
const LENGTH: f64 = 0.04;
/// Fuel mass fraction of the stoichiometric methane/air mixture.
const FUEL: f64 = 0.055;

fn env_f64(name: &str, default: f64) -> f64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn sh(bashrc: &str, case: &Path, command: &str, log: &str) -> bool {
    std::process::Command::new("bash")
        .arg("-c")
        .arg("source \"$0\" >/dev/null 2>&1; cd \"$1\" && eval \"$2\" > \"$3\" 2>&1")
        .arg(bashrc)
        .arg(case)
        .arg(command)
        .arg(log)
        .status()
        .unwrap()
        .success()
}

/// The 1D tube: `cells` hex cells along x, empty in y and z; the ignition end is a wall.
fn block_mesh_dict(cells: usize) -> String {
    let h = LENGTH / cells as f64;
    format!(
        "FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    object blockMeshDict;\n}}\n\
         convertToMeters 1;\n\
         vertices ((0 0 0) ({LENGTH} 0 0) ({LENGTH} {h} 0) (0 {h} 0) (0 0 {h}) ({LENGTH} 0 {h}) ({LENGTH} {h} {h}) (0 {h} {h}));\n\
         blocks (hex (0 1 2 3 4 5 6 7) ({cells} 1 1) simpleGrading (1 1 1));\n\
         edges ();\n\
         boundary\n(\n    ignitionEnd {{ type wall; faces ((0 4 7 3)); }}\n    \
         outlet {{ type patch; faces ((1 2 6 5)); }}\n    \
         sides {{ type empty; faces ((0 1 5 4) (3 7 6 2) (0 3 2 1) (4 5 6 7)); }}\n);\n"
    )
}

/// The cell values of a scalar (`vector_index` None) or one component of a vector field.
fn cell_values(path: &Path, vector_index: Option<usize>, cells: usize) -> Option<Vec<f64>> {
    let text = std::fs::read_to_string(path).ok()?;
    let body = text.split("internalField").nth(1)?;
    let body = body.trim_start();
    if let Some(rest) = body.strip_prefix("uniform") {
        let value = rest.split(';').next()?.trim();
        let v = match vector_index {
            None => value.parse().ok()?,
            Some(i) => value
                .trim_matches(['(', ')'])
                .split_whitespace()
                .nth(i)?
                .parse()
                .ok()?,
        };
        return Some(vec![v; cells]);
    }
    let list = body.split_once("\n(\n")?.1.split_once("\n)\n")?.0;
    Some(
        list.lines()
            .filter_map(|l| match vector_index {
                None => l.trim().parse().ok(),
                Some(i) => l
                    .trim()
                    .trim_matches(['(', ')'])
                    .split_whitespace()
                    .nth(i)?
                    .parse()
                    .ok(),
            })
            .collect(),
    )
}

/// The flame front of a temperature profile: the rightmost crossing of `level`, m, and the
/// cell index just behind it.
fn front(t: &[f64], dx: f64, level: f64) -> Option<(f64, usize)> {
    let i = (0..t.len() - 1)
        .rev()
        .find(|&i| t[i] > level && t[i + 1] <= level)?;
    let f = (t[i] - level) / (t[i] - t[i + 1]);
    Some(((i as f64 + 0.5 + f) * dx, i))
}

/// One step of the flame series: time, front position, unburnt gas speed ahead of it.
type Series = Vec<(f64, f64, f64)>;

/// What `run_flame` starts from and with.
struct Flame<'a> {
    name: &'a str,
    cells: usize,
    end: f64,
    chemistry: case_writer::chemistry_import::ImportedChemistry,
    /// Mass fraction of the fuel in the unburnt mixture.
    fuel_fraction: f64,
    /// The slab at the closed end (first 2 mm): its temperature, K, and, when it is burnt gas,
    /// its mass fractions `(specie, value)`; `None` keeps the unburnt mixture there (it then
    /// ignites by the heat).
    slab_t: f64,
    slab_composition: Option<Vec<(String, f64)>>,
}

/// Writes the 1D tube with ORION, starts it from the unburnt mixture at 300 K with the slab at
/// the closed end, runs reactingFoam and returns the flame front over time.
fn run_flame(out: &Path, bashrc: &str, f: Flame) -> Series {
    let cells = f.cells;
    let dx = LENGTH / cells as f64;
    let case = out.join(f.name);
    let _ = std::fs::remove_dir_all(&case);
    std::fs::create_dir_all(case.join("system")).unwrap();
    std::fs::write(case.join("system/blockMeshDict"), block_mesh_dict(cells)).unwrap();
    std::fs::write(
        case.join("system/controlDict"),
        "FoamFile\n{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    object controlDict;\n}\n\
         application blockMesh;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\nendTime 1;\ndeltaT 1;\nwriteControl timeStep;\nwriteInterval 1;\n",
    )
    .unwrap();
    assert!(sh(bashrc, &case, "blockMesh", "log.blockMesh"));
    std::fs::write(
        case.join("system/controlDict"),
        "FoamFile\n{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    object controlDict;\n}\n\
         startFrom       latestTime;\nstopAt          endTime;\nendTime         1000;\n",
    )
    .unwrap();

    let species = f.chemistry.species.clone();
    let fuel = f.chemistry.fuel.clone();
    let boundary = std::fs::read_to_string(case.join("constant/polyMesh/boundary")).unwrap();
    let patches: Vec<MeshPatch> = mesh_patches(&boundary)
        .iter()
        .map(|p| MeshPatch {
            name: p.name.clone(),
            patch_type: Some(p.patch_type.clone()),
        })
        .collect();
    let mut state = WizardState {
        solver_family: Some(SolverFamily::TransientReactingLaminar),
        inlet_velocity_text: "0.1".into(),
        reference_lengths_in_project_unit: true,
        imported_chemistry: Some(f.chemistry),
        ..WizardState::default()
    };
    state.seed_patch_roles(&patches);
    for a in state.patch_roles.iter_mut() {
        a.role = match a.patch_name.as_str() {
            "ignitionEnd" => Some(PatchRole::Wall),
            "outlet" => Some(PatchRole::Outlet),
            _ => None,
        };
    }
    state.prefill_declared_defaults(None);
    state.fuel_mass_fraction_text = f.fuel_fraction.to_string();
    state.controls.iterations_text = "400".into();
    state.controls.end_time_text = f.end.to_string();
    state.controls.time_step_text = "1e-8".into();
    state.controls.max_courant_text = "0.5".into();
    state.controls.write_interval_text = "0.0002".into();
    let errors = state.all_errors(Some(LengthUnit::Metre));
    assert!(errors.is_empty(), "{errors:?}");
    write_case(&case, &state, Some(LengthUnit::Metre)).unwrap_or_else(|e| panic!("{e:?}"));

    // Unburnt mixture at 300 K everywhere (fuel, oxygen and nitrogen of the air), then the slab.
    let o2 = case_writer::wizard_state::AIR_OXYGEN_MASS_FRACTION * (1.0 - f.fuel_fraction);
    let n2 = 1.0 - f.fuel_fraction - o2;
    let unburnt = |s: &str| match s {
        x if x == fuel => f.fuel_fraction,
        "O2" => o2,
        "N2" => n2,
        _ => 0.0,
    };
    let values = |t: f64, y: &dyn Fn(&str) -> f64| {
        let mut v = format!("volScalarFieldValue T {t}");
        for s in &species {
            v += &format!(" volScalarFieldValue {s} {}", y(s));
        }
        v
    };
    let slab_y = |s: &str| {
        f.slab_composition.as_ref().map_or_else(
            || unburnt(s),
            |c| c.iter().find(|(n, _)| n == s).map_or(0.0, |x| x.1),
        )
    };
    std::fs::write(
        case.join("system/setFieldsDict"),
        format!(
            "FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    object setFieldsDict;\n}}\n\
             defaultFieldValues ({});\n\
             regions (boxToCell {{ box (-1 -1 -1) (0.002 1 1); fieldValues ({}); }});\n",
            values(300.0, &unburnt),
            values(f.slab_t, &slab_y)
        ),
    )
    .unwrap();
    assert!(sh(bashrc, &case, "setFields", "log.setFields"));
    let solved = sh(bashrc, &case, "reactingFoam", "log.solver");
    let log = std::fs::read_to_string(case.join("log.solver")).unwrap_or_default();
    let tail = |l: &str| {
        let v: Vec<&str> = l.lines().collect();
        v[v.len().saturating_sub(25)..].join("\n")
    };
    assert!(solved && !log.contains("FOAM FATAL"), "{}", tail(&log));

    let mut series: Series = Vec::new();
    for entry in std::fs::read_dir(&case).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(time) = name.parse::<f64>() else {
            continue;
        };
        if time <= 0.0 {
            continue;
        }
        let dir = entry.path();
        let Some(t) = cell_values(&dir.join("T"), None, cells) else {
            continue;
        };
        let Some(u) = cell_values(&dir.join("U"), Some(0), cells) else {
            continue;
        };
        let Some((x, i)) = front(&t, dx, 1200.0) else {
            continue;
        };
        // The unburnt gas 3 mm ahead of the front (clear of the flame, short of the outlet).
        let ahead = (i + (0.003 / dx) as usize).min(cells - 1);
        series.push((time, x, u[ahead]));
    }
    series.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (t, x, u) in &series {
        println!(
            "  t = {t:.5} s  front x = {:.3} mm  unburnt u = {u:.3} m/s",
            x * 1000.0
        );
    }
    series
}

/// The flame speed `S = V - u` from the part of the series where the flame is developed (front
/// past 8 mm) and away from the outlet (before 32 mm): `(V, u, S)`.
fn flame_speed(series: &Series) -> (f64, f64, f64) {
    let part: Vec<&(f64, f64, f64)> = series
        .iter()
        .filter(|(_, x, _)| *x > 0.008 && *x < 0.032)
        .collect();
    assert!(
        part.len() >= 3,
        "the front never crossed 8 to 32 mm: {series:?}"
    );
    let n = part.len() as f64;
    let (st, sx, stt, stx) = part.iter().fold((0.0, 0.0, 0.0, 0.0), |a, (t, x, _)| {
        (a.0 + t, a.1 + x, a.2 + t * t, a.3 + t * x)
    });
    let v = (n * stx - st * sx) / (n * stt - st * st);
    let u = part.iter().map(|p| p.2).sum::<f64>() / n;
    (v, u, v - u)
}

fn bashrc() -> String {
    std::env::var("ORION_OPENFOAM_BASHRC").expect("ORION_OPENFOAM_BASHRC")
}

fn out_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("ORION_ADV34_OUT").expect("ORION_ADV34_OUT"))
}

/// ADV-34.1: the reference flame (imported chemistry with the tuned rate) burns at the
/// published speed, 0.36 m/s, within 10 percent.
#[test]
#[ignore = "needs ORION_ADV34_OUT and ORION_OPENFOAM_BASHRC"]
fn real_adv_34_methane_air_flame_speed() {
    let cells = env_f64("ORION_ADV34_CELLS", 1600.0) as usize;
    let published = env_f64("ORION_ADV34_PUBLISHED", 0.36);
    let rate = std::env::var("ORION_ADV34_A")
        .unwrap_or_else(|_| case_writer::chemistry_import::REFERENCE_FLAME_RATE.to_string());
    // The reference chemistry, or (for the tuning scan) the tutorial's with another rate.
    let reactions = REACTIONS_BODY.replace("A        5.2e16;", &format!("A        {rate};"));
    let chemistry = import_chemistry(&reactions, THERMO_BODY).expect("the mechanism imports");
    // Burnt gas of the stoichiometric mixture in the slab: CO2 and H2O, the remaining oxygen,
    // and the air's nitrogen.
    let o2 = case_writer::wizard_state::AIR_OXYGEN_MASS_FRACTION * (1.0 - FUEL);
    let burnt = vec![
        ("CO2".to_string(), FUEL * 44.0095 / 16.0428),
        ("H2O".to_string(), FUEL * 2.0 * 18.0153 / 16.0428),
        ("O2".to_string(), o2 - FUEL * 2.0 * 31.9988 / 16.0428),
        ("N2".to_string(), 1.0 - FUEL - o2),
    ];
    let series = run_flame(
        &out_dir(),
        &bashrc(),
        Flame {
            name: "flame",
            cells,
            end: env_f64("ORION_ADV34_END", 0.008),
            chemistry,
            fuel_fraction: FUEL,
            slab_t: 2200.0,
            slab_composition: Some(burnt),
        },
    );
    let (v, u, s) = flame_speed(&series);
    println!(
        "A = {rate}, {cells} cells: front speed {v:.4} m/s, unburnt gas speed {u:.4} m/s, \
         flame speed {s:.4} m/s, published {published} m/s, difference {:.1} %",
        (s / published - 1.0) * 100.0
    );
    assert!(
        (s / published - 1.0).abs() < 0.10,
        "flame speed {s} m/s is not within 10 % of {published} m/s"
    );
}

/// ADV-34: a CHEMKIN mechanism (OpenFOAM's own hydrogen tutorial) is converted by
/// `chemkinToFoam`, imported, written into a 1D tube by ORION and run: the hydrogen/air mixture
/// lit by a hot slab burns to a flame above 2000 K that moves along the tube.
/// Needs `ORION_ADV34_CHEMKIN` = the tutorial's `chemFoam/h2/chemkin` folder.
#[test]
#[ignore = "needs ORION_ADV34_OUT, ORION_OPENFOAM_BASHRC and ORION_ADV34_CHEMKIN"]
fn real_adv_34_chemkin_hydrogen_mechanism_burns() {
    let chemkin = std::path::PathBuf::from(
        std::env::var("ORION_ADV34_CHEMKIN").expect("ORION_ADV34_CHEMKIN"),
    );
    let work = out_dir().join("chemkin-convert");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    for (from, to) in [
        ("chem.inp", "chem.inp"),
        ("therm.dat", "therm.dat"),
        ("transportProperties", "transport"),
    ] {
        std::fs::copy(chemkin.join(from), work.join(to)).unwrap();
    }
    assert!(
        sh(
            &bashrc(),
            &work,
            "chemkinToFoam chem.inp therm.dat transport reactions thermo",
            "log.chemkinToFoam"
        ),
        "{}",
        std::fs::read_to_string(work.join("log.chemkinToFoam")).unwrap_or_default()
    );
    let chemistry = import_chemistry(
        &std::fs::read_to_string(work.join("reactions")).unwrap(),
        &std::fs::read_to_string(work.join("thermo")).unwrap(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(chemistry.fuel, "H2");
    assert_eq!(chemistry.species.len(), 10);
    assert!(
        chemistry.reaction_count >= 20,
        "{}",
        chemistry.reaction_count
    );
    // Stoichiometric hydrogen in air: 2 H2 + O2 -> 2 H2O, fuel mass fraction 0.0285.
    let series = run_flame(
        &out_dir(),
        &bashrc(),
        Flame {
            name: "hydrogen",
            cells: 400,
            end: env_f64("ORION_ADV34_END", 0.002),
            chemistry,
            fuel_fraction: 0.0285,
            slab_t: 1800.0,
            slab_composition: None,
        },
    );
    let case = out_dir().join("hydrogen");
    let latest = series.last().expect("the run wrote times");
    let t = cell_values(&case.join(fmt_time(latest.0)).join("T"), None, 400);
    let t_max = t
        .expect("T of the last time")
        .into_iter()
        .fold(0.0, f64::max);
    let h2o = cell_values(&case.join(fmt_time(latest.0)).join("H2O"), None, 400)
        .expect("H2O")
        .into_iter()
        .fold(0.0, f64::max);
    println!(
        "hydrogen: T max {t_max} K, H2O max {h2o}, front at {:.1} mm",
        latest.1 * 1000.0
    );
    assert!(t_max > 2000.0, "no flame: T max {t_max} K");
    assert!(h2o > 0.2, "no water made: {h2o}");
    assert!(
        latest.1 > series.first().unwrap().1,
        "the front did not move"
    );
}

/// A time directory's name as OpenFOAM wrote it.
fn fmt_time(t: f64) -> String {
    let s = format!("{t:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}
