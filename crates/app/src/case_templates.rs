//! PRJ-02: ready-made case templates for the three common setups.
//!
//! * **External aerodynamics**: a NACA 0012 at 4 degrees of attack in a 50 m/s stream, an O-grid
//!   mesh, steady `simpleFoam` with `kOmegaSST`, and a `forceCoeffs` monitor on the airfoil.
//! * **Internal flow**: the straight water pipe of the pipe template (`case_writer::pipe`).
//! * **Icing preparation**: a 0.1 m cylinder in a 50 m/s stream at -10 C (a 2D O-grid, steady
//!   `simpleFoam` with `kOmegaSST`), plus `droplets.json`, the droplet case for it. Solve the
//!   flow, copy the case, run `orion droplet-case <copy> --conditions droplets.json` in the
//!   copy and then `uncoupledKinematicParcelFoam`.
//!
//! Each template writes the mesh dictionary, every field, `system` and `constant` into one
//! folder, so `blockMesh` and the solver run to the end with no edit. The defaults are chosen by
//! ORION (the template page says so), they are not a validated design point.

use case_writer::icing::{DropletCase, IcingCondition, IcingEnvelope, ReleaseWindow};
use case_writer::pipe::{Fluid, PipeDrive, PipeSpec};
use meshing::block_mesh::{o_grid_airfoil, o_grid_half_cylinder, AirfoilOGrid, OGrid};
use std::path::Path;

/// The file that marks a folder as a template case, so the same template may be written again.
pub const MARKER_FILE: &str = "orion-case-template.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseTemplate {
    ExternalAerodynamics,
    InternalFlow,
    IcingPreparation,
}

impl CaseTemplate {
    pub const ALL: [CaseTemplate; 3] = [
        CaseTemplate::ExternalAerodynamics,
        CaseTemplate::InternalFlow,
        CaseTemplate::IcingPreparation,
    ];

    /// The name used on the command line.
    pub fn slug(self) -> &'static str {
        match self {
            CaseTemplate::ExternalAerodynamics => "external-aero",
            CaseTemplate::InternalFlow => "internal-flow",
            CaseTemplate::IcingPreparation => "icing-prep",
        }
    }

    pub fn from_slug(slug: &str) -> Option<CaseTemplate> {
        CaseTemplate::ALL.into_iter().find(|t| t.slug() == slug)
    }

    pub fn label(self) -> &'static str {
        match self {
            CaseTemplate::ExternalAerodynamics => {
                ui_text::tr!("case_templates.external_aerodynamics_airfoil")
            }
            CaseTemplate::InternalFlow => ui_text::tr!("case_templates.internal_flow_pipe"),
            CaseTemplate::IcingPreparation => {
                ui_text::tr!("case_templates.external_flow_for_icing_preparation")
            }
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            CaseTemplate::ExternalAerodynamics => {
                ui_text::tr!("case_templates.a_naca_0012_1_m_chord")
            }
            CaseTemplate::InternalFlow => {
                ui_text::tr!("case_templates.a_straight_smooth_pipe_of_water")
            }
            CaseTemplate::IcingPreparation => {
                ui_text::tr!("case_templates.a_0_1_m_cylinder_in")
            }
        }
    }

    /// The commands that take the written folder to a result, in order.
    pub fn steps(self) -> Vec<&'static str> {
        match self {
            CaseTemplate::ExternalAerodynamics => vec!["blockMesh", "checkMesh", "simpleFoam"],
            // A wedge mesh has a collapsed axis face, which checkMesh always reports as a
            // zero-area face, so the pipe runs without that check.
            CaseTemplate::InternalFlow => vec!["blockMesh", "simpleFoam"],
            CaseTemplate::IcingPreparation => vec![
                "blockMesh",
                "checkMesh",
                "simpleFoam",
                // not-ui-text: command line to run
                "orion droplet-case <copy of the solved case> --conditions droplets.json",
                "uncoupledKinematicParcelFoam",
            ],
        }
    }
}

/// What a template wrote.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub template: CaseTemplate,
    pub cells: u64,
    pub steps: Vec<&'static str>,
    pub notes: Vec<String>,
}

fn foam_file(class: &str, object: &str, body: &str) -> String {
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    \
         object      {object};\n}}\n\n{body}"
    )
}

fn put(case: &Path, name: &str, class: &str, body: &str) -> Result<(), String> {
    let path = case.join(name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            ui_text::tr!(
                "case_templates.could_not_make_the_folder_for",
                name = name,
                kind = e.kind()
            )
        })?;
    }
    let object = Path::new(name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(name);
    std::fs::write(&path, foam_file(class, object, body)).map_err(|e| {
        ui_text::tr!(
            "case_templates.could_not_write_check_that_the",
            name = name,
            kind = e.kind()
        )
    })
}

/// A 2D external flow: the same dictionaries for the airfoil and the cylinder.
struct ExternalFlow<'a> {
    wall: &'a str,
    speed: f64,
    /// Unit flow direction in the x-y plane.
    direction: [f64; 2],
    nu: f64,
    /// Reference length and area of the force coefficients.
    l_ref: f64,
    a_ref: f64,
    cofr: [f64; 3],
    end_iterations: u32,
    /// The mesh has a `symmetry` patch (symmetryPlane) on y = 0.
    symmetry: bool,
}

fn write_external_flow(case: &Path, f: &ExternalFlow<'_>) -> Result<(), String> {
    let [dx, dy] = f.direction;
    let u = format!("({:.10} {:.10} 0)", f.speed * dx, f.speed * dy);
    // 0.1 percent turbulence intensity and a turbulent to laminar viscosity ratio of 10 in the
    // free stream (the usual external-aerodynamics values for kOmegaSST).
    let k = 1.5 * (0.001 * f.speed).powi(2);
    let omega = k / (10.0 * f.nu);
    let nut = k / omega;
    let wall = f.wall;

    put(
        case,
        "system/controlDict",
        "dictionary",
        &format!(
            "application     simpleFoam;\nstartFrom       startTime;\nstartTime       0;\n\
             stopAt          endTime;\nendTime         {end};\ndeltaT          1;\n\
             writeControl    timeStep;\nwriteInterval   {end};\npurgeWrite      0;\n\
             writeFormat     ascii;\nwritePrecision  8;\nwriteCompression off;\n\
             timeFormat      general;\ntimePrecision   6;\nrunTimeModifiable true;\n\n\
             functions\n{{\n    forceCoeffs1\n    {{\n        type            forceCoeffs;\n        \
             libs            (forces);\n        patches         ({wall});\n        rho             \
             rhoInf;\n        rhoInf          1;\n        liftDir         ({lx:.10} {ly:.10} 0);\n        \
             dragDir         ({dx:.10} {dy:.10} 0);\n        CofR            ({cx} {cy} {cz});\n        \
             pitchAxis       (0 0 1);\n        magUInf         {speed};\n        lRef            \
             {l_ref};\n        Aref            {a_ref};\n        writeControl    timeStep;\n        \
             writeInterval   1;\n    }}\n}}\n",
            end = f.end_iterations,
            lx = -dy,
            ly = dx,
            cx = f.cofr[0],
            cy = f.cofr[1],
            cz = f.cofr[2],
            speed = f.speed,
            l_ref = f.l_ref,
            a_ref = f.a_ref,
        ),
    )?;
    put(
        case,
        "system/fvSchemes",
        "dictionary",
        "ddtSchemes\n{\n    default         steadyState;\n}\n\ngradSchemes\n{\n    default         \
         Gauss linear;\n}\n\ndivSchemes\n{\n    default         none;\n    div(phi,U)      bounded \
         Gauss linearUpwind grad(U);\n    div(phi,k)      bounded Gauss upwind;\n    \
         div(phi,omega)  bounded Gauss upwind;\n    div((nuEff*dev2(T(grad(U))))) Gauss linear;\n}\n\n\
         laplacianSchemes\n{\n    default         Gauss linear corrected;\n}\n\n\
         interpolationSchemes\n{\n    default         linear;\n}\n\nsnGradSchemes\n{\n    \
         default         corrected;\n}\n\nwallDist\n{\n    method meshWave;\n}\n",
    )?;
    put(
        case,
        "system/fvSolution",
        "dictionary",
        "solvers\n{\n    p\n    {\n        solver          GAMG;\n        smoother        \
         GaussSeidel;\n        tolerance       1e-08;\n        relTol          0.1;\n    }\n    \
         \"(U|k|omega)\"\n    {\n        solver          smoothSolver;\n        smoother        \
         symGaussSeidel;\n        tolerance       1e-08;\n        relTol          0.1;\n    }\n}\n\n\
         SIMPLE\n{\n    nNonOrthogonalCorrectors 1;\n    consistent     yes;\n    \
         residualControl\n    {\n        p               1e-5;\n        U               1e-5;\n        \
         \"(k|omega)\"    1e-5;\n    }\n}\n\nrelaxationFactors\n{\n    equations\n    {\n        \
         U               0.9;\n        \".*\"           0.9;\n    }\n}\n",
    )?;
    put(
        case,
        "constant/transportProperties",
        "dictionary",
        &format!("transportModel  Newtonian;\nnu              {};\n", f.nu),
    )?;
    let ras = "simulationType RAS;\n\nRAS\n{\n    model           kOmegaSST;\n    turbulence      on;\n    printCoeffs     on;\n}\n";
    put(case, "constant/momentumTransport", "dictionary", ras)?;
    put(case, "constant/turbulenceProperties", "dictionary", ras)?;

    let symmetry = if f.symmetry {
        "    symmetry\n    {\n        type            symmetryPlane;\n    }\n"
    } else {
        ""
    };
    let fields = |far: &str, wall_cond: &str| {
        format!(
            "boundaryField\n{{\n    farfield\n    {{\n        {far}\n    }}\n    {wall}\n    {{\n        \
             {wall_cond}\n    }}\n    front\n    {{\n        type            empty;\n    }}\n    back\n    \
             {{\n        type            empty;\n    }}\n{symmetry}}}\n"
        )
    };
    put(
        case,
        "0/U",
        "volVectorField",
        &format!(
            "dimensions      [0 1 -1 0 0 0 0];\ninternalField   uniform {u};\n\n{}",
            fields(
                &format!(
                    "type            freestreamVelocity;\n        freestreamValue uniform {u};\n        \
                     value           uniform {u};"
                ),
                "type            noSlip;"
            )
        ),
    )?;
    put(
        case,
        "0/p",
        "volScalarField",
        &format!(
            "dimensions      [0 2 -2 0 0 0 0];\ninternalField   uniform 0;\n\n{}",
            fields(
                "type            freestreamPressure;\n        freestreamValue uniform 0;\n        \
                 value           uniform 0;",
                "type            zeroGradient;"
            )
        ),
    )?;
    let scalar = |name: &str, dims: &str, value: f64, wall_cond: &str| {
        put(
            case,
            name,
            "volScalarField",
            &format!(
                "dimensions      {dims};\ninternalField   uniform {value:e};\n\n{}",
                fields(
                    &format!(
                        "type            freestream;\n        freestreamValue uniform {value:e};"
                    ),
                    wall_cond
                )
            ),
        )
    };
    scalar(
        "0/k",
        "[0 2 -2 0 0 0 0]",
        k,
        &format!("type            kqRWallFunction;\n        value           uniform {k:e};"),
    )?;
    scalar(
        "0/omega",
        "[0 0 -1 0 0 0 0]",
        omega,
        &format!("type            omegaWallFunction;\n        value           uniform {omega:e};"),
    )?;
    scalar(
        "0/nut",
        "[0 2 -1 0 0 0 0]",
        nut,
        &format!(
            "type            nutUSpaldingWallFunction;\n        value           uniform {nut:e};"
        ),
    )?;
    Ok(())
}

fn external_aerodynamics(case: &Path) -> Result<Written, String> {
    let (chord, span, alpha_deg, speed) = (1.0_f64, 0.1_f64, 4.0_f64, 50.0_f64);
    let grid = AirfoilOGrid {
        chord,
        thickness: 0.12,
        outer_radius: 20.0,
        span,
        // The first cell centre is about 2 mm off the wall (y+ near 150 at 50 m/s), inside the
        // range the wall function needs; a finer first cell fails checkMesh's skewness limit on
        // this O-grid.
        radial_cells: 60,
        cells_per_sector: 40,
        radial_grading: 500.0,
        blunt_trailing_edge: true,
    };
    let mesh = o_grid_airfoil(&grid)?;
    let a = alpha_deg.to_radians();
    write_external_flow(
        case,
        &ExternalFlow {
            wall: meshing::block_mesh::AIRFOIL_PATCH,
            speed,
            direction: [a.cos(), a.sin()],
            nu: 1.5e-5,
            l_ref: chord,
            a_ref: chord * span,
            cofr: [0.25 * chord, 0.0, 0.0],
            end_iterations: 3000,
            symmetry: false,
        },
    )?;
    std::fs::write(case.join("system/blockMeshDict"), mesh.dict_text()).map_err(|e| {
        ui_text::tr!(
            "case_templates.could_not_write_blockmeshdict",
            kind = e.kind()
        )
    })?;
    Ok(Written {
        template: CaseTemplate::ExternalAerodynamics,
        cells: 4 * u64::from(grid.cells_per_sector) * u64::from(grid.radial_cells),
        steps: CaseTemplate::ExternalAerodynamics.steps(),
        notes: vec![
            ui_text::tr!("case_templates.flow_4_degrees_from_the_chord").to_string(),
            ui_text::tr!("case_templates.written_for_openfoam_v2406_simplefoam_the").to_string(),
        ],
    })
}

fn icing_preparation(case: &Path) -> Result<Written, String> {
    let (radius, span, speed) = (0.05_f64, 0.1_f64, 50.0_f64);
    let grid = OGrid {
        radius,
        outer_radius: 20.0 * radius,
        span,
        // The upper half with a symmetry plane: the full circle sheds vortices at this Reynolds
        // number (about 420,000) and has no steady answer; the plane holds the wake symmetric.
        // Two 90 degree blocks of 30 cells keep the full grid's cell size.
        sectors: 2,
        radial_cells: 60,
        cells_per_sector: 30,
        span_cells: 1,
        radial_grading: 100.0,
    };
    let mesh = o_grid_half_cylinder(&grid)?;
    write_external_flow(
        case,
        &ExternalFlow {
            wall: meshing::block_mesh::CYLINDER_PATCH,
            speed,
            direction: [1.0, 0.0],
            nu: 1.2e-5,
            l_ref: 2.0 * radius,
            // The half cylinder's frontal area, so the drag coefficient is the full cylinder's.
            a_ref: radius * span,
            cofr: [0.0, 0.0, 0.0],
            end_iterations: 3000,
            symmetry: true,
        },
    )?;
    std::fs::write(case.join("system/blockMeshDict"), mesh.dict_text()).map_err(|e| {
        ui_text::tr!(
            "case_templates.could_not_write_blockmeshdict",
            kind = e.kind()
        )
    })?;
    let droplets = DropletCase {
        condition: IcingCondition {
            envelope: IcingEnvelope::AppendixCContinuousMaximum,
            liquid_water_content_g_m3: 0.5,
            median_volume_diameter_um: 20.0,
            temperature_c: -10.0,
            exposure_s: 60.0,
        },
        speed_m_s: speed,
        flow_direction: [1.0, 0.0, 0.0],
        pressure_pa: 101_325.0,
        droplet_density_kg_m3: 1000.0,
        air_viscosity_pa_s: None,
        window: ReleaseWindow {
            // The half of the stream that reaches the upper half of the cylinder.
            origin: [-0.4, 0.0, 0.0],
            u_extent: [0.0, radius, 0.0],
            u_count: 50,
            v_extent: [0.0, 0.0, 0.0],
            v_count: 1,
            depth_m: span,
        },
        release_velocity_m_s: None,
        gravity_m_s2: [0.0, 0.0, 0.0],
        delta_t_s: 5.0e-5,
        end_time_s: 0.05,
        ice_patches: vec![meshing::block_mesh::CYLINDER_PATCH.to_string()],
    };
    // The droplet solver reads the air temperature; simpleFoam ignores it.
    put(
        case,
        "0/T",
        "volScalarField",
        "dimensions      [0 0 0 1 0 0 0];\ninternalField   uniform 263.15;\n\nboundaryField\n{\n    \
         farfield\n    {\n        type            zeroGradient;\n    }\n    cylinder\n    {\n        \
         type            zeroGradient;\n    }\n    front\n    {\n        type            empty;\n    \
         }\n    back\n    {\n        type            empty;\n    }\n    symmetry\n    {\n        type            symmetryPlane;\n    }\n}\n",
    )?;
    let json = serde_json::to_string_pretty(&droplets)
        .map_err(|e| ui_text::tr!("case_templates.could_not_write_droplets_json", e = e))?;
    std::fs::write(case.join("droplets.json"), json + "\n").map_err(|e| {
        ui_text::tr!(
            "case_templates.could_not_write_droplets_json_2",
            kind = e.kind()
        )
    })?;
    Ok(Written {
        template: CaseTemplate::IcingPreparation,
        cells: 2 * u64::from(grid.cells_per_sector) * u64::from(grid.radial_cells),
        steps: CaseTemplate::IcingPreparation.steps(),
        notes: vec![
            ui_text::tr!("case_templates.droplets_json_holds_a_20_micrometre").to_string(),
            ui_text::tr!("case_templates.run_the_droplet_steps_in_a").to_string(),
        ],
    })
}

/// The pipe of the internal flow template: water at 1 m/s in a smooth 0.05 m by 5 m pipe (long
/// enough for a developed length after the entrance).
pub fn internal_flow_spec() -> PipeSpec {
    PipeSpec {
        diameter_m: 0.05,
        length_m: 5.0,
        roughness_m: 0.0,
        fluid: Fluid::water_20c(),
        drive: PipeDrive::FlowRate(std::f64::consts::PI * 0.025 * 0.025 * 1.0),
        developed_inlet: false,
    }
}

fn internal_flow(case: &Path) -> Result<Written, String> {
    let spec = internal_flow_spec();
    let summary = case_writer::pipe::write_pipe_case(case, &spec).map_err(|p| p.join(" "))?;
    let mut notes = vec![ui_text::tr!(
        "case_templates.mean_velocity_1_m_s_reynolds",
        reynolds = format!("{:.0}", summary.reynolds),
        pressure_drop_pa = format!("{:.1}", summary.pressure_drop_pa)
    )];
    notes.extend(summary.warnings.iter().cloned());
    Ok(Written {
        template: CaseTemplate::InternalFlow,
        cells: 0,
        steps: CaseTemplate::InternalFlow.steps(),
        notes,
    })
}

/// Why `case` cannot take a template, or None when it can: the folder must be new, empty, or
/// hold this same template (so nothing of the user's is overwritten).
pub fn target_problem(case: &Path, template: CaseTemplate) -> Option<String> {
    if case.join("system/controlDict").exists() {
        let marker = std::fs::read_to_string(case.join(MARKER_FILE)).unwrap_or_default();
        if marker.lines().next().map(str::trim) != Some(template.slug()) {
            return Some(
                ui_text::tr!("case_templates.that_folder_already_holds_a_case").to_string(),
            );
        }
    }
    None
}

/// Writes `template` into `case` (made if missing). Errors are sentences that name the fix.
pub fn write_template(case: &Path, template: CaseTemplate) -> Result<Written, Vec<String>> {
    if let Some(problem) = target_problem(case, template) {
        return Err(vec![problem]);
    }
    std::fs::create_dir_all(case).map_err(|e| {
        vec![ui_text::tr!(
            "case_templates.could_not_make_the_case_folder",
            kind = e.kind()
        )]
    })?;
    let written = match template {
        CaseTemplate::ExternalAerodynamics => external_aerodynamics(case),
        CaseTemplate::InternalFlow => return write_internal(case),
        CaseTemplate::IcingPreparation => icing_preparation(case),
    }
    .map_err(|e| vec![e])?;
    mark(case, template).map_err(|e| vec![e])?;
    Ok(written)
}

fn write_internal(case: &Path) -> Result<Written, Vec<String>> {
    let written = internal_flow(case).map_err(|e| vec![e])?;
    mark(case, CaseTemplate::InternalFlow).map_err(|e| vec![e])?;
    Ok(written)
}

fn mark(case: &Path, template: CaseTemplate) -> Result<(), String> {
    std::fs::write(
        case.join(MARKER_FILE),
        format!("{}\n{}\n", template.slug(), template.label()),
    )
    .map_err(|e| {
        ui_text::tr!(
            "case_templates.could_not_write",
            MARKER_FILE = MARKER_FILE,
            kind = e.kind()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-tpl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn test_prj_02_every_template_writes_a_complete_case() {
        for t in CaseTemplate::ALL {
            let dir = tmp(t.slug());
            let w = write_template(&dir, t).unwrap_or_else(|p| panic!("{t:?}: {p:?}"));
            for f in [
                "system/controlDict",
                "system/fvSchemes",
                "system/fvSolution",
                "system/blockMeshDict",
                "constant/transportProperties",
                MARKER_FILE,
            ] {
                assert!(dir.join(f).exists(), "{t:?} has no {f}");
            }
            assert!(w.steps.contains(&"blockMesh") && w.steps.contains(&"simpleFoam"));
            assert!(!t.description().is_empty());
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn test_prj_02_the_icing_template_writes_a_droplet_case_the_command_accepts() {
        let dir = tmp("icing-json");
        write_template(&dir, CaseTemplate::IcingPreparation).unwrap();
        let text = std::fs::read_to_string(dir.join("droplets.json")).unwrap();
        let d: DropletCase = serde_json::from_str(&text).unwrap();
        assert!(
            d.condition.problems().is_empty(),
            "{:?}",
            d.condition.problems()
        );
        assert_eq!(d.ice_patches, vec!["cylinder".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_prj_02_another_case_is_never_overwritten_and_the_same_template_may_be_rewritten() {
        let dir = tmp("overwrite");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "mine").unwrap();
        let err = write_template(&dir, CaseTemplate::ExternalAerodynamics).unwrap_err();
        assert!(err[0].contains("not this template"), "{err:?}");
        assert_eq!(
            std::fs::read_to_string(dir.join("system/controlDict")).unwrap(),
            "mine"
        );
        let _ = std::fs::remove_dir_all(&dir);

        let dir = tmp("rewrite");
        write_template(&dir, CaseTemplate::InternalFlow).unwrap();
        write_template(&dir, CaseTemplate::InternalFlow).unwrap();
        assert!(write_template(&dir, CaseTemplate::IcingPreparation).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_prj_02_slugs_round_trip() {
        for t in CaseTemplate::ALL {
            assert_eq!(CaseTemplate::from_slug(t.slug()), Some(t));
        }
        assert_eq!(CaseTemplate::from_slug("nope"), None);
    }
}
