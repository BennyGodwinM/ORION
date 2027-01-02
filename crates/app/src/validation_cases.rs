//! VER-03: the case files of the validation library and the quantity each one gives. Every case
//! is written for OpenFOAM v2406 and is solved by the same mesh and solve path as any other case
//! (`validation::run_case`). The published values live in `validation-library.toml`.

use std::path::Path;

use meshing::block_mesh::{o_grid_airfoil, o_grid_cylinder, AirfoilOGrid, OGrid};
use meshing::wedge_shock::{case_report, write_wedge, WedgeSpec};

/// Flat plate: freestream speed (m/s), kinematic viscosity (m2/s) and plate length (m).
const PLATE_U: f64 = 1.0;
const PLATE_NU: f64 = 1.0e-5;
const PLATE_L: f64 = 1.0;
/// The station where the skin friction is compared, m.
pub const PLATE_STATION_M: f64 = 0.5;

/// Cylinder: diameter 1 m, speed 1 m/s, so nu = 1 / Re.
const CYLINDER_NU: f64 = 0.01;
/// Shedding is measured after this time, s.
const CYLINDER_MEASURE_FROM_S: f64 = 100.0;

/// Airfoil angle of attack, degrees, and kinematic viscosity (chord 1 m, speed 1 m/s).
const AIRFOIL_ALPHA_DEG: f64 = 10.12;
const AIRFOIL_NU: f64 = 1.0 / 6.0e6;

/// Backward step: kinematic viscosity for Re = 800 (channel height 1 m, mean speed 1 m/s).
const STEP_NU: f64 = 1.0 / 800.0;
/// The step height, m.
const STEP_HEIGHT_M: f64 = 0.5;

fn write_file(case: &Path, name: &str, class: &str, body: &str) -> Result<(), String> {
    let path = case.join(name);
    let object = name.rsplit('/').next().unwrap_or(name);
    let header = format!(
        "FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class {class};\n    object {object};\n}}\n\n"
    );
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, header + body))
        .map_err(|e| {
            ui_text::tr!(
                "validation_cases.the_file_could_not_be_written",
                name = name,
                e = e
            )
        })
}

fn write_dict(case: &Path, name: &str, body: &str) -> Result<(), String> {
    write_file(case, name, "dictionary", body)
}

/// A field file: `patches` are `(name, entry)` pairs.
fn write_field(
    case: &Path,
    name: &str,
    dimensions: &str,
    internal: &str,
    patches: &[(&str, &str)],
) -> Result<(), String> {
    let vector = internal.starts_with('(');
    let class = if vector {
        "volVectorField"
    } else {
        "volScalarField"
    };
    let mut body =
        format!("dimensions {dimensions};\ninternalField uniform {internal};\nboundaryField\n{{\n");
    for (patch, entry) in patches {
        body.push_str(&format!("    {patch}\n    {{\n        {entry}\n    }}\n"));
    }
    body.push_str("}\n");
    write_file(case, &format!("0/{name}"), class, &body)
}

const VELOCITY: &str = "[0 1 -1 0 0 0 0]";
const PRESSURE: &str = "[0 2 -2 0 0 0 0]";

fn write_transport(case: &Path, nu: f64, simulation: &str) -> Result<(), String> {
    write_dict(
        case,
        "constant/transportProperties",
        &format!("transportModel Newtonian;\nnu {nu:e};\n"),
    )?;
    write_dict(case, "constant/turbulenceProperties", simulation)
}

fn steady_control(end: u32, functions: &str) -> String {
    format!(
        "application simpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\nendTime {end};\n\
         deltaT 1;\nwriteControl timeStep;\nwriteInterval {end};\npurgeWrite 1;\nwriteFormat ascii;\n\
         writePrecision 10;\ntimeFormat general;\ntimePrecision 8;\nrunTimeModifiable true;\n{functions}"
    )
}

const LAMINAR_SCHEMES: &str = "ddtSchemes { default steadyState; }\n\
gradSchemes { default Gauss linear; }\n\
divSchemes { default none; div(phi,U) bounded Gauss linearUpwind grad(U); div((nuEff*dev2(T(grad(U))))) Gauss linear; }\n\
laplacianSchemes { default Gauss linear corrected; }\n\
interpolationSchemes { default linear; }\n\
snGradSchemes { default corrected; }\n";

const LAMINAR_SOLUTION: &str = "solvers\n{\n\
    p { solver GAMG; smoother GaussSeidel; tolerance 1e-10; relTol 0.05; }\n\
    U { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-10; relTol 0.1; }\n}\n\
SIMPLE { nNonOrthogonalCorrectors 0; consistent yes; residualControl { p 1e-7; U 1e-8; } }\n\
relaxationFactors { equations { U 0.9; } }\n";

/// The wall shear stress of `patch`, written as points and values for `post_process`.
fn wall_shear_functions(patch: &str) -> String {
    format!(
        "functions\n{{\n    wallShear {{ type wallShearStress; libs (fieldFunctionObjects); patches ({patch}); writeControl writeTime; }}\n\
         wallSample {{ type surfaces; libs (sampling); writeControl writeTime; surfaceFormat raw; fields (wallShearStress); interpolationScheme cell; surfaces {{ {patch} {{ type patch; patches ({patch}); interpolate false; }} }} }}\n}}\n"
    )
}

/// The geometric `simpleGrading` ratio (last cell over first) that puts a first cell of `first`
/// into `cells` cells over `length`.
pub fn grading_for_first_cell(length: f64, cells: u32, first: f64) -> f64 {
    let n = f64::from(cells);
    if first * n >= length {
        return 1.0;
    }
    let total = |q: f64| first * (q.powf(n) - 1.0) / (q - 1.0);
    let (mut lo, mut hi) = (1.0 + 1e-9, 2.0);
    for _ in 0..200 {
        let q = 0.5 * (lo + hi);
        if total(q) > length {
            hi = q;
        } else {
            lo = q;
        }
    }
    lo.powf(n - 1.0)
}

/// Writes the case of `kind` into the empty folder `case`.
pub fn write_case(kind: &str, case: &Path) -> Result<(), String> {
    match kind {
        "flat-plate" => write_flat_plate(case),
        "cylinder" => write_cylinder(case),
        "airfoil" => write_airfoil(case),
        "backward-step" => write_backward_step(case),
        "wedge" => write_wedge(case, &wedge_spec()).map_err(|p| p.join("; ")),
        other => Err(unknown_kind(other)),
    }
}

fn unknown_kind(kind: &str) -> String {
    ui_text::tr!(
        "validation_cases.the_library_entry_has_the_unknown",
        kind = kind
    )
}

fn wedge_spec() -> WedgeSpec {
    WedgeSpec {
        cell_m: 1.0e-3,
        ..WedgeSpec::default()
    }
}

/// A symmetry strip upstream (x from -0.25 to 0), the plate from 0 to 1 m, and a top boundary
/// at fixed pressure so the growing boundary layer does not speed up the outer flow.
fn write_flat_plate(case: &Path) -> Result<(), String> {
    let (h, t) = (0.3, 0.1);
    let ny = 90;
    let gy = grading_for_first_cell(h, ny, 1.0e-4);
    let l = PLATE_L;
    write_dict(
        case,
        "system/blockMeshDict",
        &format!(
            "scale 1;\nvertices\n(\n(-0.25 0 0) (0 0 0) ({l} 0 0)\n(-0.25 {h} 0) (0 {h} 0) ({l} {h} 0)\n\
             (-0.25 0 {t}) (0 0 {t}) ({l} 0 {t})\n(-0.25 {h} {t}) (0 {h} {t}) ({l} {h} {t})\n);\n\
             blocks\n(\nhex (0 1 4 3 6 7 10 9) (50 {ny} 1) simpleGrading (0.05 {gy} 1)\n\
             hex (1 2 5 4 7 8 11 10) (200 {ny} 1) simpleGrading (20 {gy} 1)\n);\nedges ();\n\
             boundary\n(\n\
             inlet {{ type patch; faces ((0 6 9 3)); }}\n\
             outlet {{ type patch; faces ((2 5 11 8)); }}\n\
             top {{ type patch; faces ((3 9 10 4) (4 10 11 5)); }}\n\
             upstream {{ type symmetryPlane; faces ((0 1 7 6)); }}\n\
             plate {{ type wall; faces ((1 2 8 7)); }}\n\
             frontAndBack {{ type empty; faces ((0 3 4 1) (1 4 5 2) (6 7 10 9) (7 8 11 10)); }}\n\
             );\nmergePatchPairs ();\n"
        ),
    )?;
    write_transport(case, PLATE_NU, "simulationType laminar;\n")?;
    write_dict(
        case,
        "system/controlDict",
        &steady_control(5000, &wall_shear_functions("plate")),
    )?;
    write_dict(case, "system/fvSchemes", LAMINAR_SCHEMES)?;
    write_dict(case, "system/fvSolution", LAMINAR_SOLUTION)?;
    let u = format!("({PLATE_U} 0 0)");
    let inlet = format!("type fixedValue; value uniform {u};");
    write_field(
        case,
        "U",
        VELOCITY,
        &u,
        &[
            ("inlet", &inlet),
            ("outlet", "type zeroGradient;"),
            (
                "top",
                "type pressureInletOutletVelocity; value uniform (1 0 0);",
            ),
            ("upstream", "type symmetryPlane;"),
            ("plate", "type noSlip;"),
            ("frontAndBack", "type empty;"),
        ],
    )?;
    write_field(
        case,
        "p",
        PRESSURE,
        "0",
        &[
            ("inlet", "type zeroGradient;"),
            ("outlet", "type fixedValue; value uniform 0;"),
            ("top", "type fixedValue; value uniform 0;"),
            ("upstream", "type symmetryPlane;"),
            ("plate", "type zeroGradient;"),
            ("frontAndBack", "type empty;"),
        ],
    )
}

/// An O-grid to 30 diameters; laminar, transient, with a small cross flow at the start so that
/// the shedding begins early.
fn write_cylinder(case: &Path) -> Result<(), String> {
    let radial = 90;
    let grid = OGrid {
        radius: 0.5,
        outer_radius: 30.0,
        span: 1.0,
        sectors: 4,
        radial_cells: radial,
        cells_per_sector: 36,
        span_cells: 1,
        radial_grading: grading_for_first_cell(29.5, radial, 0.02),
    };
    write_dict_text(case, &o_grid_cylinder(&grid)?.dict_text())?;
    write_transport(case, CYLINDER_NU, "simulationType laminar;\n")?;
    write_dict(
        case,
        "system/controlDict",
        "application pimpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\nendTime 180;\n\
         deltaT 0.04;\nwriteControl runTime;\nwriteInterval 180;\npurgeWrite 1;\nwriteFormat ascii;\n\
         writePrecision 8;\ntimeFormat general;\ntimePrecision 8;\nrunTimeModifiable true;\n\
         functions\n{\n    forceCoeffs1 { type forceCoeffs; libs (forces); patches (cylinder); rho rhoInf; rhoInf 1; \
         liftDir (0 1 0); dragDir (1 0 0); CofR (0 0 0); pitchAxis (0 0 1); magUInf 1; lRef 1; Aref 1; \
         writeControl timeStep; writeInterval 1; }\n}\n",
    )?;
    write_dict(
        case,
        "system/fvSchemes",
        "ddtSchemes { default backward; }\ngradSchemes { default Gauss linear; }\n\
         divSchemes { default none; div(phi,U) Gauss linearUpwind grad(U); div((nuEff*dev2(T(grad(U))))) Gauss linear; }\n\
         laplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\n\
         snGradSchemes { default corrected; }\n",
    )?;
    write_dict(
        case,
        "system/fvSolution",
        "solvers\n{\n    p { solver GAMG; smoother GaussSeidel; tolerance 1e-7; relTol 0.01; }\n\
         pFinal { solver GAMG; smoother GaussSeidel; tolerance 1e-7; relTol 0; }\n\
         \"(U|UFinal)\" { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-8; relTol 0; }\n}\n\
         PIMPLE { nOuterCorrectors 2; nCorrectors 2; nNonOrthogonalCorrectors 0; }\n",
    )?;
    let free_u = "type freestreamVelocity; freestreamValue uniform (1 0 0); value uniform (1 0 0);";
    let free_p = "type freestreamPressure; freestreamValue uniform 0; value uniform 0;";
    write_field(
        case,
        "U",
        VELOCITY,
        "(1 0.05 0)",
        &[
            ("cylinder", "type noSlip;"),
            ("farfield", free_u),
            ("front", "type empty;"),
            ("back", "type empty;"),
        ],
    )?;
    write_field(
        case,
        "p",
        PRESSURE,
        "0",
        &[
            ("cylinder", "type zeroGradient;"),
            ("farfield", free_p),
            ("front", "type empty;"),
            ("back", "type empty;"),
        ],
    )
}

fn write_dict_text(case: &Path, text: &str) -> Result<(), String> {
    std::fs::create_dir_all(case.join("system"))
        .and_then(|()| std::fs::write(case.join("system/blockMeshDict"), text))
        .map_err(|e| {
            ui_text::tr!(
                "validation_cases.system_blockmeshdict_could_not_be_written",
                e = e
            )
        })
}

/// An O-grid to 100 chords, Spalart-Allmaras with a wall function valid at any y+. The inflow
/// and the lift and drag axes are turned by the angle of attack.
fn write_airfoil(case: &Path) -> Result<(), String> {
    let radial = 110;
    let grid = AirfoilOGrid {
        chord: 1.0,
        thickness: 0.12,
        outer_radius: 100.0,
        span: 1.0,
        radial_cells: radial,
        cells_per_sector: 100,
        radial_grading: grading_for_first_cell(100.0, radial, 2.0e-4),
        blunt_trailing_edge: false,
    };
    write_dict_text(case, &o_grid_airfoil(&grid)?.dict_text())?;
    write_transport(
        case,
        AIRFOIL_NU,
        "simulationType RAS;\nRAS { RASModel SpalartAllmaras; turbulence on; printCoeffs off; }\n",
    )?;
    let (s, c) = AIRFOIL_ALPHA_DEG.to_radians().sin_cos();
    write_dict(
        case,
        "system/controlDict",
        &steady_control(
            4000,
            &format!(
                "functions\n{{\n    forceCoeffs1 {{ type forceCoeffs; libs (forces); patches (airfoil); rho rhoInf; rhoInf 1; \
                 liftDir ({} {c} 0); dragDir ({c} {s} 0); CofR (0.25 0 0); pitchAxis (0 0 1); magUInf 1; lRef 1; Aref 1; \
                 writeControl timeStep; writeInterval 1; }}\n}}\n",
                -s
            ),
        ),
    )?;
    write_dict(
        case,
        "system/fvSchemes",
        "ddtSchemes { default steadyState; }\ngradSchemes { default cellLimited Gauss linear 1; grad(U) Gauss linear; }\n\
         divSchemes { default none; div(phi,U) bounded Gauss linearUpwind grad(U); div(phi,nuTilda) bounded Gauss linearUpwind grad(nuTilda); div((nuEff*dev2(T(grad(U))))) Gauss linear; }\n\
         laplacianSchemes { default Gauss linear limited corrected 0.5; }\ninterpolationSchemes { default linear; }\n\
         snGradSchemes { default limited corrected 0.5; }\nwallDist { method meshWave; }\n",
    )?;
    write_dict(
        case,
        "system/fvSolution",
        "solvers\n{\n    p { solver GAMG; smoother GaussSeidel; tolerance 1e-8; relTol 0.1; }\n\
         \"(U|nuTilda)\" { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-9; relTol 0.1; }\n}\n\
         SIMPLE { nNonOrthogonalCorrectors 1; consistent yes; residualControl { p 1e-6; U 1e-7; nuTilda 1e-7; } }\n\
         relaxationFactors { equations { U 0.9; nuTilda 0.8; } }\n",
    )?;
    let u = format!("({c} {s} 0)");
    let free_u =
        format!("type freestreamVelocity; freestreamValue uniform {u}; value uniform {u};");
    let free_p = "type freestreamPressure; freestreamValue uniform 0; value uniform 0;";
    let empty = "type empty;";
    write_field(
        case,
        "U",
        VELOCITY,
        &u,
        &[
            ("airfoil", "type noSlip;"),
            ("farfield", &free_u),
            ("front", empty),
            ("back", empty),
        ],
    )?;
    write_field(
        case,
        "p",
        PRESSURE,
        "0",
        &[
            ("airfoil", "type zeroGradient;"),
            ("farfield", free_p),
            ("front", empty),
            ("back", empty),
        ],
    )?;
    let tilde = 3.0 * AIRFOIL_NU;
    let free_tilde =
        format!("type freestream; freestreamValue uniform {tilde:e}; value uniform {tilde:e};");
    write_field(
        case,
        "nuTilda",
        "[0 2 -1 0 0 0 0]",
        &format!("{tilde:e}"),
        &[
            ("airfoil", "type fixedValue; value uniform 0;"),
            ("farfield", &free_tilde),
            ("front", empty),
            ("back", empty),
        ],
    )?;
    write_field(
        case,
        "nut",
        "[0 2 -1 0 0 0 0]",
        "0",
        &[
            ("airfoil", "type nutUSpaldingWallFunction; value uniform 0;"),
            ("farfield", "type calculated; value uniform 0;"),
            ("front", empty),
            ("back", empty),
        ],
    )
}

/// Gartling's channel: height 1 m, length 30 m, a parabolic inflow over the upper half of the
/// left side and a wall (the step) below it.
fn write_backward_step(case: &Path) -> Result<(), String> {
    let (l, s, ny, nx) = (30.0, STEP_HEIGHT_M, 40, 450);
    write_dict(
        case,
        "system/blockMeshDict",
        &format!(
            "scale 1;\nvertices\n(\n(0 -{s} 0) ({l} -{s} 0) ({l} 0 0) (0 0 0) ({l} {s} 0) (0 {s} 0)\n\
             (0 -{s} 1) ({l} -{s} 1) ({l} 0 1) (0 0 1) ({l} {s} 1) (0 {s} 1)\n);\n\
             blocks\n(\nhex (0 1 2 3 6 7 8 9) ({nx} {ny} 1) simpleGrading (4 1 1)\n\
             hex (3 2 4 5 9 8 10 11) ({nx} {ny} 1) simpleGrading (4 1 1)\n);\nedges ();\n\
             boundary\n(\n\
             inlet {{ type patch; faces ((3 9 11 5)); }}\n\
             step {{ type wall; faces ((0 6 9 3)); }}\n\
             lower {{ type wall; faces ((0 1 7 6)); }}\n\
             upper {{ type wall; faces ((5 11 10 4)); }}\n\
             outlet {{ type patch; faces ((1 2 8 7) (2 4 10 8)); }}\n\
             frontAndBack {{ type empty; faces ((0 3 2 1) (3 5 4 2) (6 7 8 9) (9 8 10 11)); }}\n\
             );\nmergePatchPairs ();\n"
        ),
    )?;
    write_transport(case, STEP_NU, "simulationType laminar;\n")?;
    write_dict(
        case,
        "system/controlDict",
        &steady_control(20000, &wall_shear_functions("lower")),
    )?;
    write_dict(case, "system/fvSchemes", LAMINAR_SCHEMES)?;
    write_dict(case, "system/fvSolution", LAMINAR_SOLUTION)?;
    // The parabola u = 24 y (0.5 - y), mean 1, set per inlet face from its centre height.
    let dy = s / f64::from(ny);
    let profile: String = (0..ny)
        .map(|j| {
            let y = (f64::from(j) + 0.5) * dy;
            format!("({:.10} 0 0)\n", 24.0 * y * (s - y))
        })
        .collect();
    let inlet = format!("type fixedValue; value nonuniform List<vector>\n{ny}\n(\n{profile});");
    write_field(
        case,
        "U",
        VELOCITY,
        "(0.5 0 0)",
        &[
            ("inlet", &inlet),
            ("step", "type noSlip;"),
            ("lower", "type noSlip;"),
            ("upper", "type noSlip;"),
            ("outlet", "type zeroGradient;"),
            ("frontAndBack", "type empty;"),
        ],
    )?;
    write_field(
        case,
        "p",
        PRESSURE,
        "0",
        &[
            ("inlet", "type zeroGradient;"),
            ("step", "type zeroGradient;"),
            ("lower", "type zeroGradient;"),
            ("upper", "type zeroGradient;"),
            ("outlet", "type fixedValue; value uniform 0;"),
            ("frontAndBack", "type empty;"),
        ],
    )
}

/// The OpenFOAM command (program and arguments before `-case`) that writes the values the
/// quantity is read from, after the solver has ended.
pub fn post_process(kind: &str) -> Option<(&'static str, &'static [&'static str])> {
    match kind {
        "flat-plate" | "backward-step" => Some(("simpleFoam", &["-postProcess", "-latestTime"])),
        "wedge" => Some(("postProcess", &["-func", "writeCellCentres", "-latestTime"])),
        _ => None,
    }
}

/// The measured quantity of the solved case.
pub fn measure(kind: &str, case: &Path) -> Result<f64, String> {
    match kind {
        "flat-plate" => {
            let points = wall_shear_x(case)?;
            let tau = interpolate(&points, PLATE_STATION_M)
                .ok_or(ui_text::tr!("validation_cases.the_plate_has_no_wall_value"))?;
            Ok(tau.abs() / (0.5 * PLATE_U * PLATE_U))
        }
        // not-ui-text: coefficient column name
        "cylinder" => strouhal(&coefficient(case, "Cl")?, CYLINDER_MEASURE_FROM_S),
        // not-ui-text: coefficient column name
        "airfoil" => settled_mean(&coefficient(case, "Cl")?),
        "backward-step" => reattachment(&wall_shear_x(case)?)
            .map(|x| x / STEP_HEIGHT_M)
            .ok_or_else(|| {
                ui_text::tr!("validation_cases.the_lower_wall_shows_no_reattachment").to_string()
            }),
        "wedge" => {
            let time = latest_time(case)?;
            case_report(case, &time, &wedge_spec()).map(|r| r.angle_deg)
        }
        other => Err(unknown_kind(other)),
    }
}

fn latest_time(case: &Path) -> Result<String, String> {
    post_processing::field_reader::find_latest_time_dir(case)
        .and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
        .filter(|n| n != "0")
        .ok_or_else(|| ui_text::tr!("validation_cases.the_case_has_no_solved_time").to_string())
}

/// The newest file called `name` under `case/postProcessing/<object>/<time>/`.
fn post_file(case: &Path, object: &str, wanted: impl Fn(&str) -> bool) -> Result<String, String> {
    let root = case.join("postProcessing").join(object);
    let missing = || {
        ui_text::tr!(
            "validation_cases.the_case_has_no_postprocessing_result",
            object = object
        )
    };
    let mut times: Vec<(f64, std::path::PathBuf)> = std::fs::read_dir(&root)
        .map_err(|_| missing())?
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_string_lossy()
                .parse::<f64>()
                .ok()
                .map(|t| (t, e.path()))
        })
        .collect();
    times.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, dir) in times {
        for entry in std::fs::read_dir(dir).map_err(|_| missing())?.flatten() {
            if wanted(&entry.file_name().to_string_lossy()) {
                return std::fs::read_to_string(entry.path()).map_err(|_| missing());
            }
        }
    }
    Err(missing())
}

/// `(x, tau_x)` of each wall face, sorted by x.
fn wall_shear_x(case: &Path) -> Result<Vec<(f64, f64)>, String> {
    let text = post_file(case, "wallSample", |n| {
        n.contains("wallShearStress") && n.ends_with(".raw")
    })?;
    Ok(parse_raw_vector_x(&text))
}

/// A `raw` surface file of a vector field (`x y z vx vy vz`): `(x, vx)` sorted by x.
pub fn parse_raw_vector_x(text: &str) -> Vec<(f64, f64)> {
    let mut points: Vec<(f64, f64)> = text
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| {
            let v: Vec<f64> = l
                .split_whitespace()
                .filter_map(|t| t.parse().ok())
                .collect();
            (v.len() >= 6).then(|| (v[0], v[3]))
        })
        .collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    points
}

/// Linear interpolation of sorted `(x, y)` points at `x`.
pub fn interpolate(points: &[(f64, f64)], x: f64) -> Option<f64> {
    points.windows(2).find_map(|w| {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        // `x1 > x0` rules out the zero division before the value is used.
        (x0 <= x && x <= x1 && x1 > x0).then_some(y0 + (y1 - y0) * (x - x0) / (x1 - x0))
    })
}

/// The reattachment point of a wall under a step: the first x beyond 1 m where the wall shear
/// (on the fluid, as v2406 writes it: positive in reversed flow) turns from reversed to forward.
pub fn reattachment(points: &[(f64, f64)]) -> Option<f64> {
    points.windows(2).find_map(|w| {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        (x0 > 1.0 && y0 > 0.0 && y1 <= 0.0).then_some(x0 + (x1 - x0) * y0 / (y0 - y1))
    })
}

/// `(time, value)` of a column of the `forceCoeffs` table.
fn coefficient(case: &Path, column: &str) -> Result<Vec<(f64, f64)>, String> {
    let text = post_file(case, "forceCoeffs1", |n| {
        n.starts_with("coefficient") && n.ends_with(".dat")
    })?;
    parse_coefficient(&text, column).ok_or_else(|| {
        ui_text::tr!(
            "validation_cases.the_force_coefficient_table_has_no",
            column = column
        )
    })
}

/// A `forceCoeffs` table: the last `#` line names the columns.
pub fn parse_coefficient(text: &str, column: &str) -> Option<Vec<(f64, f64)>> {
    let header = text.lines().rfind(|l| l.starts_with('#'))?;
    let index = header
        .trim_start_matches('#')
        .split_whitespace()
        .position(|n| n == column)?;
    Some(
        text.lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let v: Vec<f64> = l
                    .split_whitespace()
                    .filter_map(|t| t.parse().ok())
                    .collect();
                Some((*v.first()?, *v.get(index)?))
            })
            .collect(),
    )
}

/// The mean of the last 200 samples, only when they have stopped changing (within 0.5 percent).
pub fn settled_mean(history: &[(f64, f64)]) -> Result<f64, String> {
    let tail = &history[history.len().saturating_sub(200)..];
    if tail.len() < 2 {
        return Err(ui_text::tr!("validation_cases.the_force_history_is_empty_check").to_string());
    }
    let mean = tail.iter().map(|p| p.1).sum::<f64>() / tail.len() as f64;
    let (lo, hi) = tail.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
        (lo.min(p.1), hi.max(p.1))
    });
    if hi - lo > 0.005 * mean.abs() {
        return Err(ui_text::tr!(
            "validation_cases.the_force_has_not_settled_it",
            lo = format!("{:.4}", hi - lo),
            mean = format!("{:.4}", mean)
        ));
    }
    Ok(mean)
}

/// The Strouhal number (diameter and speed 1) from the upward zero crossings of the lift about
/// its mean after `from` seconds; needs at least 5 periods.
pub fn strouhal(history: &[(f64, f64)], from: f64) -> Result<f64, String> {
    let tail: Vec<(f64, f64)> = history.iter().copied().filter(|p| p.0 >= from).collect();
    let n = tail.len().max(1) as f64;
    let mean = tail.iter().map(|p| p.1).sum::<f64>() / n;
    let crossings: Vec<f64> = tail
        .windows(2)
        .filter(|w| w[0].1 < mean && w[1].1 >= mean)
        .map(|w| w[0].0 + (w[1].0 - w[0].0) * (mean - w[0].1) / (w[1].1 - w[0].1))
        .collect();
    let amplitude = tail.iter().map(|p| (p.1 - mean).abs()).fold(0.0, f64::max);
    if crossings.len() < 6 || amplitude < 0.05 {
        return Err(ui_text::tr!("validation_cases.the_lift_shows_no_steady_shedding").to_string());
    }
    let periods = (crossings.len() - 1) as f64;
    Ok(periods / (crossings[crossings.len() - 1] - crossings[0]))
}
