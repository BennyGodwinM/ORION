//! ADV-40: cavitation in a venturi. `write_venturi_case` writes an axisymmetric (5 degree wedge,
//! like the pipe template) `interPhaseChangeFoam` case of a venturi tube along x: water at 20
//! degC and its vapour, the Schnerr-Sauer phase change model, laminar flow, a uniform inlet
//! velocity and a fixed outlet pressure. When the Bernoulli throat pressure is below the vapour
//! pressure the solver makes vapour in the throat.
//!
//! `cavitation_report` reads the latest written time of a solved case: the cells with vapour and
//! the cells whose pressure is below the vapour pressure but that carry no vapour (ADV-40.1).

use std::path::Path;

/// Vapour pressure of water at 20 degC, Pa.
pub const VAPOUR_PRESSURE_PA: f64 = 2339.0;
/// Water at 20 degC, kg/m3.
pub const WATER_DENSITY_KG_M3: f64 = 998.2;
/// Kinematic viscosity of water at 20 degC, m2/s.
pub const WATER_NU_M2_S: f64 = 1.004e-6;
/// Density of water vapour at 20 degC, kg/m3.
pub const VAPOUR_DENSITY_KG_M3: f64 = 0.01729;
/// Kinematic viscosity of water vapour at 20 degC (9.7e-6 Pa s), m2/s.
pub const VAPOUR_NU_M2_S: f64 = 5.61e-4;
/// A cell carries no vapour when its water fraction is above this (a vapour fraction below 0.1
/// percent).
pub const NO_VAPOUR_ALPHA: f64 = 0.999;
/// A cell is a vapour cell when its water fraction is below this (vapour above 1 percent).
pub const VAPOUR_CELL_ALPHA: f64 = 0.99;
/// The half angle of the wedge, degrees.
pub const WEDGE_HALF_ANGLE_DEG: f64 = 2.5;

/// The venturi tube and its flow.
#[derive(Clone, Debug, PartialEq)]
pub struct VenturiSpec {
    /// Diameter of the inlet and of the outlet pipe, m.
    pub inlet_diameter_m: f64,
    /// Diameter of the throat, m.
    pub throat_diameter_m: f64,
    /// Length of the converging section, m.
    pub converging_length_m: f64,
    /// Length of the diverging section, m.
    pub diverging_length_m: f64,
    /// Uniform inlet velocity, m/s.
    pub inlet_velocity_m_s: f64,
    /// Static pressure at the outlet, Pa (absolute: the vapour pressure is absolute).
    pub outlet_pressure_pa: f64,
}

impl Default for VenturiSpec {
    fn default() -> Self {
        Self {
            inlet_diameter_m: 0.05,
            throat_diameter_m: 0.025,
            converging_length_m: 0.1,
            diverging_length_m: 0.1,
            inlet_velocity_m_s: 4.5,
            outlet_pressure_pa: 100_000.0,
        }
    }
}

/// One block of the mesh: its axial extent and cell count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VenturiBlock {
    pub x_start_m: f64,
    pub x_end_m: f64,
    pub cells: usize,
}

impl VenturiSpec {
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let positive = |v: f64| v.is_finite() && v > 0.0;
        if !positive(self.inlet_diameter_m) {
            out.push(ui_text::tr!("case_writer.venturi.the_inlet_diameter_must_be_above").into());
        }
        if !positive(self.throat_diameter_m) {
            out.push(ui_text::tr!("case_writer.venturi.the_throat_diameter_must_be_above").into());
        }
        if positive(self.inlet_diameter_m)
            && positive(self.throat_diameter_m)
            && self.throat_diameter_m >= self.inlet_diameter_m
        {
            out.push(
                ui_text::tr!("case_writer.venturi.the_throat_diameter_must_be_smaller").into(),
            );
        }
        if !positive(self.converging_length_m) || !positive(self.diverging_length_m) {
            out.push(
                ui_text::tr!("case_writer.venturi.the_converging_and_diverging_lengths_must")
                    .into(),
            );
        }
        if !positive(self.inlet_velocity_m_s) {
            out.push(ui_text::tr!("case_writer.venturi.the_inlet_velocity_must_be_above").into());
        }
        if !self.outlet_pressure_pa.is_finite() || self.outlet_pressure_pa <= VAPOUR_PRESSURE_PA {
            out.push(ui_text::tr!(
                "case_writer.venturi.the_outlet_pressure_must_be_above",
                VAPOUR_PRESSURE_PA = VAPOUR_PRESSURE_PA
            ));
        }
        out
    }

    fn inlet_radius(&self) -> f64 {
        self.inlet_diameter_m / 2.0
    }

    fn throat_radius(&self) -> f64 {
        self.throat_diameter_m / 2.0
    }

    /// Length of the straight pipe after the diverging section, m (two inlet diameters).
    pub fn outlet_length_m(&self) -> f64 {
        2.0 * self.inlet_diameter_m
    }

    /// Total length, m.
    pub fn total_length_m(&self) -> f64 {
        self.converging_length_m + self.diverging_length_m + self.outlet_length_m()
    }

    /// Axial position of the throat, m.
    pub fn throat_x_m(&self) -> f64 {
        self.converging_length_m
    }

    /// The radial cell count and the three axial blocks (converging, diverging, outlet pipe).
    pub fn radial_cells(&self) -> usize {
        20
    }

    pub fn blocks(&self) -> [VenturiBlock; 3] {
        // Axial cells about a tenth of the inlet radius long.
        let dx = self.inlet_radius() / 10.0;
        let n = |l: f64| ((l / dx).ceil() as usize).max(4);
        let x1 = self.converging_length_m;
        let x2 = x1 + self.diverging_length_m;
        let x3 = self.total_length_m();
        [
            VenturiBlock {
                x_start_m: 0.0,
                x_end_m: x1,
                cells: n(x1),
            },
            VenturiBlock {
                x_start_m: x1,
                x_end_m: x2,
                cells: n(x2 - x1),
            },
            VenturiBlock {
                x_start_m: x2,
                x_end_m: x3,
                cells: n(x3 - x2),
            },
        ]
    }

    /// Velocity in the throat from continuity, m/s.
    pub fn throat_velocity_m_s(&self) -> f64 {
        self.inlet_velocity_m_s * (self.inlet_diameter_m / self.throat_diameter_m).powi(2)
    }

    /// The single-phase (Bernoulli, no loss) throat pressure for the outlet pressure, Pa. The
    /// outlet pipe has the inlet diameter, so its velocity is the inlet velocity.
    pub fn ideal_throat_pressure_pa(&self) -> f64 {
        let (u1, u2) = (self.inlet_velocity_m_s, self.throat_velocity_m_s());
        self.outlet_pressure_pa + 0.5 * WATER_DENSITY_KG_M3 * (u1 * u1 - u2 * u2)
    }

    /// The cavitation number `(p_out - p_sat) / (rho U_throat^2 / 2)`: vapour forms when it is
    /// below about the pressure recovery of the tube.
    pub fn cavitation_number(&self) -> f64 {
        let u2 = self.throat_velocity_m_s();
        (self.outlet_pressure_pa - VAPOUR_PRESSURE_PA) / (0.5 * WATER_DENSITY_KG_M3 * u2 * u2)
    }

    /// Whether the single-phase throat pressure is below the vapour pressure, so that vapour is
    /// expected.
    pub fn expects_vapour(&self) -> bool {
        self.ideal_throat_pressure_pa() < VAPOUR_PRESSURE_PA
    }

    /// Time to run, s: three passes of the inlet velocity through the tube.
    pub fn end_time_s(&self) -> f64 {
        3.0 * self.total_length_m() / self.inlet_velocity_m_s
    }

    /// The axial position of the centre of cell `index` (cells are numbered block by block, x
    /// fastest), m.
    pub fn cell_x_m(&self, index: usize) -> Option<f64> {
        let ny = self.radial_cells();
        let mut first = 0;
        for b in self.blocks() {
            let count = b.cells * ny;
            if index < first + count {
                let i = (index - first) % b.cells;
                return Some(
                    b.x_start_m + (b.x_end_m - b.x_start_m) * (i as f64 + 0.5) / b.cells as f64,
                );
            }
            first += count;
        }
        None
    }

    pub fn cell_count(&self) -> usize {
        self.blocks().iter().map(|b| b.cells).sum::<usize>() * self.radial_cells()
    }
}

fn header(class: &str, object: &str) -> String {
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    object      {object};\n}}\n\n"
    )
}

/// `system/blockMeshDict` of the venturi wedge: the axis along x.
pub fn block_mesh_dict(spec: &VenturiSpec) -> String {
    let a = WEDGE_HALF_ANGLE_DEG.to_radians();
    let stations = [
        (0.0, spec.inlet_radius()),
        (spec.converging_length_m, spec.throat_radius()),
        (
            spec.converging_length_m + spec.diverging_length_m,
            spec.inlet_radius(),
        ),
        (spec.total_length_m(), spec.inlet_radius()),
    ];
    let mut vertices = String::new();
    for (x, r) in stations {
        let (y, z) = (r * a.cos(), r * a.sin());
        // Per station: axis (negative side), rim (negative side), axis (positive side), rim.
        vertices.push_str(&format!(
            "    ({x:e} 0 0)\n    ({x:e} {y:e} {zn:e})\n    ({x:e} 0 0)\n    ({x:e} {y:e} {z:e})\n",
            zn = -z
        ));
    }
    let ny = spec.radial_cells();
    let mut blocks = String::new();
    let mut walls = String::new();
    let mut fronts = String::new();
    let mut backs = String::new();
    for (k, b) in spec.blocks().iter().enumerate() {
        let (s, e) = (4 * k, 4 * (k + 1));
        blocks.push_str(&format!(
            // not-ui-text: blockMeshDict text
            "    hex ({} {} {} {} {} {} {} {}) ({} {ny} 1) simpleGrading (1 1 1)\n",
            s,
            e,
            e + 1,
            s + 1,
            s,
            e,
            e + 3,
            s + 3,
            b.cells
        ));
        walls.push_str(&format!(
            "        ({} {} {} {})\n",
            s + 1,
            s + 3,
            e + 3,
            e + 1
        ));
        fronts.push_str(&format!("        ({} {} {} {})\n", s, s + 1, e + 1, e));
        backs.push_str(&format!("        ({} {} {} {})\n", s, e, e + 3, s + 3));
    }
    let last = 4 * 3;
    let mut axis = String::new();
    for k in 0..3 {
        axis.push_str(&format!(
            "        ({} {} {} {})\n",
            4 * k,
            4 * (k + 1),
            4 * (k + 1),
            4 * k
        ));
    }
    format!(
        "{}scale 1;\n\nvertices\n(\n{vertices});\n\nblocks\n(\n{blocks});\n\nedges ();\n\nboundary\n(\n    inlet\n    {{\n        type patch;\n        faces ((0 0 3 1));\n    }}\n    outlet\n    {{\n        type patch;\n        faces (({} {} {} {}));\n    }}\n    wall\n    {{\n        type wall;\n        faces\n        (\n{walls}        );\n    }}\n    front\n    {{\n        type wedge;\n        faces\n        (\n{fronts}        );\n    }}\n    back\n    {{\n        type wedge;\n        faces\n        (\n{backs}        );\n    }}\n    axis\n    {{\n        type empty;\n        faces\n        (\n{axis}        );\n    }}\n);\n",
        header("dictionary", "blockMeshDict"),
        last,
        last + 1,
        last + 3,
        last,
    )
}

fn foam_file(dir: &Path, rel: &str, class: &str, body: &str) -> Result<(), String> {
    let path = dir.join(rel);
    let object = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            ui_text::tr!(
                "case_writer.venturi.could_not_create_the_folder_for",
                rel = rel,
                kind = e.kind()
            )
        })?;
    }
    std::fs::write(&path, format!("{}{body}", header(class, &object))).map_err(|e| {
        ui_text::tr!(
            "case_writer.venturi.could_not_write_check_that_the",
            rel = rel,
            kind = e.kind()
        )
    })
}

/// What the written case predicts.
#[derive(Clone, Debug, PartialEq)]
pub struct VenturiSummary {
    pub throat_velocity_m_s: f64,
    pub ideal_throat_pressure_pa: f64,
    pub cavitation_number: f64,
    pub expects_vapour: bool,
    pub cells: usize,
    pub end_time_s: f64,
}

/// Writes the venturi case into `case_dir`. Run `blockMesh` and `interPhaseChangeFoam` in the
/// folder afterwards.
pub fn write_venturi_case(
    case_dir: &Path,
    spec: &VenturiSpec,
) -> Result<VenturiSummary, Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    write_files(case_dir, spec).map_err(|e| vec![e])?;
    Ok(VenturiSummary {
        throat_velocity_m_s: spec.throat_velocity_m_s(),
        ideal_throat_pressure_pa: spec.ideal_throat_pressure_pa(),
        cavitation_number: spec.cavitation_number(),
        expects_vapour: spec.expects_vapour(),
        cells: spec.cell_count(),
        end_time_s: spec.end_time_s(),
    })
}

fn write_files(dir: &Path, spec: &VenturiSpec) -> Result<(), String> {
    let text = block_mesh_dict(spec);
    foam_file(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &text[text.find("scale").unwrap_or(0)..],
    )?;
    let end = spec.end_time_s();
    // The cavity sheds: the instantaneous velocity swings between about 21 and 40 m/s from
    // one write to the next, so a single time is not a repeatable answer (it changed with the
    // core count). UMean, the velocity averaged from a quarter of the end time on, is: 20.50
    // m/s on one core and 20.48 on three (real v2406).
    foam_file(
        dir,
        "system/controlDict",
        "dictionary",
        &format!(
            "application     interPhaseChangeFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {end:e};\ndeltaT          1e-7;\nwriteControl    adjustableRunTime;\nwriteInterval   {half:e};\npurgeWrite      0;\nwriteFormat     ascii;\nwritePrecision  8;\nwriteCompression off;\ntimeFormat      general;\ntimePrecision   8;\nrunTimeModifiable yes;\nadjustTimeStep  yes;\nmaxCo           0.5;\nmaxAlphaCo      0.5;\nmaxDeltaT       1e-3;\n\n\
             functions\n{{\n    timeAverage\n    {{\n        type            fieldAverage;\n        \
             libs            (fieldFunctionObjects);\n        timeStart       {start:e};\n        \
             writeControl    writeTime;\n        fields\n        (\n            U {{ mean on; \
             prime2Mean off; base time; }}\n        );\n    }}\n}}\n",
            half = end / 2.0,
            start = end / 4.0
        ),
    )?;
    foam_file(
        dir,
        "system/fvSchemes",
        "dictionary",
        "ddtSchemes { default Euler; }\ngradSchemes { default Gauss linear; }\ndivSchemes\n{\n    default none;\n    div(rhoPhi,U) Gauss linearUpwind grad(U);\n    div(phi,alpha) Gauss vanLeer;\n    div(phirb,alpha) Gauss linear;\n    div(((rho*nuEff)*dev2(T(grad(U))))) Gauss linear;\n}\nlaplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\n",
    )?;
    foam_file(
        dir,
        "system/fvSolution",
        "dictionary",
        "solvers\n{\n    \"alpha.water.*\"\n    {\n        cAlpha          0;\n        nAlphaCorr      2;\n        nAlphaSubCycles 1;\n        MULESCorr       yes;\n        nLimiterIter    5;\n        solver          smoothSolver;\n        smoother        symGaussSeidel;\n        tolerance       1e-8;\n        relTol          0;\n        maxIter         10;\n    }\n    \"U.*\"\n    {\n        solver          smoothSolver;\n        smoother        symGaussSeidel;\n        tolerance       1e-6;\n        relTol          0;\n    }\n    p_rgh\n    {\n        solver          GAMG;\n        tolerance       1e-8;\n        relTol          0.1;\n        smoother        DICGaussSeidel;\n        maxIter         50;\n    }\n    p_rghFinal\n    {\n        solver          PCG;\n        preconditioner\n        {\n            preconditioner  GAMG;\n            tolerance       1e-6;\n            relTol          0;\n            nVcycles        2;\n            smoother        DICGaussSeidel;\n        }\n        tolerance       1e-8;\n        relTol          0;\n        maxIter         50;\n    }\n}\nPIMPLE\n{\n    momentumPredictor no;\n    nOuterCorrectors  1;\n    nCorrectors       3;\n    nNonOrthogonalCorrectors 0;\n}\nrelaxationFactors\n{\n    equations { \"U.*\" 1; }\n}\n",
    )?;
    foam_file(
        dir,
        "constant/g",
        "uniformDimensionedVectorField",
        "dimensions      [0 1 -2 0 0 0 0];\nvalue           (0 0 0);\n",
    )?;
    foam_file(
        dir,
        "constant/transportProperties",
        "dictionary",
        &format!(
            "phases          (water vapour);\nphaseChangeTwoPhaseMixture SchnerrSauer;\npSat            {VAPOUR_PRESSURE_PA};\nsigma           0.0728;\nwater\n{{\n    transportModel  Newtonian;\n    nu              {WATER_NU_M2_S:e};\n    rho             {WATER_DENSITY_KG_M3};\n}}\nvapour\n{{\n    transportModel  Newtonian;\n    nu              {VAPOUR_NU_M2_S:e};\n    rho             {VAPOUR_DENSITY_KG_M3};\n}}\nSchnerrSauerCoeffs\n{{\n    n               1.6e+13;\n    dNuc            2.0e-06;\n    Cc              1;\n    Cv              1;\n}}\n"
        ),
    )?;
    for name in ["momentumTransport", "turbulenceProperties"] {
        foam_file(
            dir,
            &format!("constant/{name}"),
            "dictionary",
            "simulationType laminar;\n",
        )?;
    }
    let u = spec.inlet_velocity_m_s;
    let p = spec.outlet_pressure_pa;
    let wedges_and_axis =
        "    front { type wedge; }\n    back { type wedge; }\n    axis { type empty; }\n";
    foam_file(
        dir,
        "0/U",
        "volVectorField",
        &format!(
            "dimensions      [0 1 -1 0 0 0 0];\ninternalField   uniform ({u:e} 0 0);\nboundaryField\n{{\n    inlet {{ type fixedValue; value uniform ({u:e} 0 0); }}\n    outlet {{ type pressureInletOutletVelocity; value uniform ({u:e} 0 0); }}\n    wall {{ type noSlip; }}\n{wedges_and_axis}}}\n"
        ),
    )?;
    foam_file(
        dir,
        "0/alpha.water",
        "volScalarField",
        &format!(
            "dimensions      [0 0 0 0 0 0 0];\ninternalField   uniform 1;\nboundaryField\n{{\n    inlet {{ type fixedValue; value uniform 1; }}\n    outlet {{ type inletOutlet; inletValue uniform 1; value uniform 1; }}\n    wall {{ type zeroGradient; }}\n{wedges_and_axis}}}\n"
        ),
    )?;
    foam_file(
        dir,
        "0/p_rgh",
        "volScalarField",
        &format!(
            "dimensions      [1 -1 -2 0 0 0 0];\ninternalField   uniform {p:e};\nboundaryField\n{{\n    inlet {{ type fixedFluxPressure; value uniform {p:e}; }}\n    outlet {{ type fixedValue; value uniform {p:e}; }}\n    wall {{ type fixedFluxPressure; value uniform {p:e}; }}\n{wedges_and_axis}}}\n"
        ),
    )?;
    Ok(())
}

/// What a solved venturi case shows (ADV-40, ADV-40.1).
#[derive(Clone, Debug, PartialEq)]
pub struct CavitationReport {
    pub time_s: f64,
    pub cells: usize,
    pub min_pressure_pa: f64,
    pub min_alpha_water: f64,
    /// Cells with a water fraction below `VAPOUR_CELL_ALPHA`.
    pub vapour_cells: usize,
    /// Axial position of the cell with the least water, m.
    pub min_alpha_x_m: f64,
    /// Axial extent of the vapour cells (first, last), m, when there are any.
    pub vapour_x_range_m: Option<(f64, f64)>,
    /// Cells whose pressure is below the vapour pressure.
    pub cells_below_psat: usize,
    /// Of those, the cells with a water fraction above `NO_VAPOUR_ALPHA`.
    pub below_psat_without_vapour: usize,
    /// Of those, the cells with a water fraction of exactly 1.
    pub below_psat_alpha_exactly_one: usize,
}

/// The number of an `internalField` of a written field: `uniform v` (returned as one value) or
/// `nonuniform List<scalar> N ( ... )`.
pub fn parse_internal_scalars(text: &str) -> Result<Vec<f64>, String> {
    let at = text.find("internalField").ok_or(ui_text::tr!(
        "case_writer.venturi.the_field_file_has_no_internalfield"
    ))?;
    let rest = &text[at + "internalField".len()..];
    let rest_trim = rest.trim_start();
    if let Some(r) = rest_trim.strip_prefix("uniform") {
        let end = r.find(';').unwrap_or(r.len());
        return r[..end]
            .trim()
            .parse::<f64>()
            .map(|v| vec![v])
            .map_err(|_| {
                ui_text::tr!("case_writer.venturi.the_field_file_has_a_uniform").to_string()
            });
    }
    let open = rest.find('(').ok_or(ui_text::tr!(
        "case_writer.venturi.the_field_s_internalfield_is_not"
    ))?;
    let close = rest[open..].find(')').ok_or(ui_text::tr!(
        "case_writer.venturi.the_field_s_internalfield_list_is"
    ))? + open;
    rest[open + 1..close]
        .split_whitespace()
        .map(|t| {
            t.parse::<f64>().map_err(|_| {
                ui_text::tr!("case_writer.venturi.the_field_file_has_a_value").to_string()
            })
        })
        .collect()
}

fn latest_time(case_dir: &Path) -> Result<(f64, std::path::PathBuf), String> {
    let entries = std::fs::read_dir(case_dir).map_err(|e| {
        ui_text::tr!(
            "case_writer.venturi.could_not_read_the_case_folder",
            kind = e.kind()
        )
    })?;
    let mut best: Option<(f64, std::path::PathBuf)> = None;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Ok(t) = name.parse::<f64>() {
            let path = entry.path();
            if t > 0.0
                && path.join("p").is_file()
                && path.join("alpha.water").is_file()
                && best.as_ref().is_none_or(|b| t > b.0)
            {
                best = Some((t, path));
            }
        }
    }
    best.ok_or_else(|| ui_text::tr!("case_writer.venturi.the_case_has_no_written_result").into())
}

/// Reads the latest written time of a solved venturi case.
pub fn cavitation_report(case_dir: &Path, spec: &VenturiSpec) -> Result<CavitationReport, String> {
    let (time_s, dir) = latest_time(case_dir)?;
    let read = |name: &str| -> Result<Vec<f64>, String> {
        let text = std::fs::read_to_string(dir.join(name))
            .map_err(|_| ui_text::tr!("case_writer.venturi.the_result_has_no_run", name = name))?;
        parse_internal_scalars(&text)
    };
    let (p, alpha) = (read("p")?, read("alpha.water")?);
    let n = p.len().max(alpha.len());
    if n != spec.cell_count() {
        return Err(ui_text::tr!(
            "case_writer.venturi.the_result_has_cells_but_the",
            n = n,
            cell_count = spec.cell_count()
        ));
    }
    let at = |v: &[f64], i: usize| if v.len() == 1 { v[0] } else { v[i] };
    let mut r = CavitationReport {
        time_s,
        cells: n,
        min_pressure_pa: f64::MAX,
        min_alpha_water: f64::MAX,
        vapour_cells: 0,
        min_alpha_x_m: 0.0,
        vapour_x_range_m: None,
        cells_below_psat: 0,
        below_psat_without_vapour: 0,
        below_psat_alpha_exactly_one: 0,
    };
    for i in 0..n {
        let (pi, ai) = (at(&p, i), at(&alpha, i));
        let x = spec.cell_x_m(i).unwrap_or(0.0);
        r.min_pressure_pa = r.min_pressure_pa.min(pi);
        if ai < r.min_alpha_water {
            r.min_alpha_water = ai;
            r.min_alpha_x_m = x;
        }
        if ai < VAPOUR_CELL_ALPHA {
            r.vapour_cells += 1;
            r.vapour_x_range_m = Some(match r.vapour_x_range_m {
                None => (x, x),
                Some((a, b)) => (a.min(x), b.max(x)),
            });
        }
        if pi < VAPOUR_PRESSURE_PA {
            r.cells_below_psat += 1;
            if ai > NO_VAPOUR_ALPHA {
                r.below_psat_without_vapour += 1;
            }
            if ai >= 1.0 {
                r.below_psat_alpha_exactly_one += 1;
            }
        }
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_adv_40_default_venturi_expects_vapour_and_a_slow_one_does_not() {
        let fast = VenturiSpec::default();
        // 4.5 m/s in, 18 m/s in the throat: 100000 + 0.5 * 998.2 * (20.25 - 324).
        assert!((fast.throat_velocity_m_s() - 18.0).abs() < 1e-9);
        assert!(
            (fast.ideal_throat_pressure_pa() - (100_000.0 - 0.5 * 998.2 * 303.75)).abs() < 1e-6
        );
        assert!(fast.expects_vapour());
        let slow = VenturiSpec {
            inlet_velocity_m_s: 1.0,
            ..fast
        };
        assert!(!slow.expects_vapour());
        assert!(slow.cavitation_number() > fast.cavitation_number());
    }

    #[test]
    fn test_adv_40_problems_name_the_field_and_the_fix() {
        let bad = VenturiSpec {
            throat_diameter_m: 0.06,
            outlet_pressure_pa: 1000.0,
            inlet_velocity_m_s: 0.0,
            ..VenturiSpec::default()
        };
        let p = bad.problems();
        assert_eq!(p.len(), 3, "{p:?}");
        assert!(p
            .iter()
            .any(|m| m.contains("throat") && m.contains("Enter")));
        assert!(p.iter().any(|m| m.contains("vapour pressure")));
        let dir = std::env::temp_dir().join(format!("orion-adv40-bad-{}", std::process::id()));
        assert!(write_venturi_case(&dir, &bad).is_err());
        assert!(!dir.exists());
    }

    #[test]
    fn test_adv_40_writes_the_interphasechangefoam_case() {
        let dir = std::env::temp_dir().join(format!("orion-adv40-write-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let s = write_venturi_case(&dir, &VenturiSpec::default()).expect("written");
        assert!(s.expects_vapour);
        for f in [
            "system/blockMeshDict",
            "system/controlDict",
            "system/fvSchemes",
            "system/fvSolution",
            "constant/g",
            "constant/transportProperties",
            "constant/momentumTransport",
            "0/U",
            "0/alpha.water",
            "0/p_rgh",
        ] {
            assert!(dir.join(f).is_file(), "missing {f}");
        }
        let tp = std::fs::read_to_string(dir.join("constant/transportProperties")).unwrap();
        assert!(tp.contains("SchnerrSauer") && tp.contains("pSat            2339"));
        let ctl = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(ctl.contains("interPhaseChangeFoam"));
        let mesh = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert_eq!(mesh.matches("hex (").count(), 3);
        assert!(mesh.contains("type wedge") && mesh.contains("type empty"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn test_adv_40_cell_positions_follow_the_blocks() {
        let spec = VenturiSpec::default();
        let b = spec.blocks();
        assert_eq!(
            spec.cell_count(),
            (b[0].cells + b[1].cells + b[2].cells) * 20
        );
        // The first cell of the first block, the first of the second block, the last cell.
        assert!(spec.cell_x_m(0).unwrap() < spec.throat_x_m() / b[0].cells as f64);
        assert!(spec.cell_x_m(b[0].cells * 20).unwrap() > spec.throat_x_m());
        assert!(spec.cell_x_m(spec.cell_count() - 1).unwrap() < spec.total_length_m());
        assert!(spec.cell_x_m(spec.cell_count()).is_none());
    }

    #[test]
    fn test_adv_40_parses_uniform_and_listed_fields() {
        assert_eq!(
            parse_internal_scalars("internalField   uniform 1;\nboundaryField {}").unwrap(),
            vec![1.0]
        );
        assert_eq!(
            parse_internal_scalars(
                "internalField   nonuniform List<scalar> \n3\n(\n1\n2.5e3\n-4\n)\n;"
            )
            .unwrap(),
            vec![1.0, 2500.0, -4.0]
        );
        assert!(parse_internal_scalars("nothing").is_err());
    }
}
