//! ADV-32 and FAA-11: droplet tracking and ice accretion preparation.
//!
//! The user sets the icing condition: the droplet size (median volume diameter), the liquid water
//! content and the air temperature, plus the 14 CFR Part 25 envelope and the exposure time that
//! FAA-11 records. [`write_cloud_files`] turns the condition and the release window into the files
//! of OpenFOAM's `uncoupledKinematicParcelFoam`, which tracks the droplets through a flow field
//! that is already solved (`constant/kinematicCloudProperties`, the droplet start positions,
//! `thermophysicalProperties`). The droplets stick where they hit a wall, so the number of
//! stuck parcels over the number released, times the window, is the collection efficiency; the
//! stuck mass is the water that reaches the surface during the exposure.
//!
//! The droplets are monodisperse (one size, the MVD) and the carrier flow is frozen: this prepares
//! an ice accretion calculation, it does not grow ice. An ice shape made from the result is an
//! analytical ice shape and carries [`ANALYTICAL_ICE_MARK`] (FAA-11).
//!
//! Published reference: the collection efficiency of a circular cylinder in inviscid flow with
//! Stokes drag as a function of the Stokes number (Langmuir and Blodgett, 1946, expression of
//! Appendix A of arXiv:2301.01046), see [`langmuir_blodgett_efficiency`].

use crate::atmosphere::{sutherland_viscosity, R_AIR};

/// The mark every ice shape made from a droplet calculation carries (FAA-11).
// not-ui-text-block: written into the STL and JSON of an ice shape.
pub const ANALYTICAL_ICE_MARK: &str =
    "Analytical ice shape: needs validation before it is used for compliance.";

/// The icing envelope of 14 CFR Part 25 the condition is taken from (FAA-11).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum IcingEnvelope {
    /// Appendix C, continuous maximum (stratiform) icing.
    AppendixCContinuousMaximum,
    /// Appendix C, intermittent maximum (cumuliform) icing.
    AppendixCIntermittentMaximum,
    /// Appendix O, supercooled large drop icing.
    AppendixO,
    /// A condition that is in none of the envelopes (a wind-tunnel point, say).
    OutsideEnvelopes,
}

impl IcingEnvelope {
    // not-ui-text-block: envelope name, saved in icing-condition.json
    pub fn label(&self) -> &'static str {
        match self {
            IcingEnvelope::AppendixCContinuousMaximum => {
                "14 CFR Part 25 Appendix C, continuous maximum"
            }
            IcingEnvelope::AppendixCIntermittentMaximum => {
                "14 CFR Part 25 Appendix C, intermittent maximum"
            }
            IcingEnvelope::AppendixO => "14 CFR Part 25 Appendix O",
            IcingEnvelope::OutsideEnvelopes => "Outside the Part 25 envelopes",
        }
    }
}

/// The icing condition of a case: the 5 fields FAA-11 records.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct IcingCondition {
    pub envelope: IcingEnvelope,
    /// Liquid water content, g/m3.
    pub liquid_water_content_g_m3: f64,
    /// Median volume diameter, micrometres.
    pub median_volume_diameter_um: f64,
    /// Air temperature, degrees Celsius.
    pub temperature_c: f64,
    /// Exposure time, seconds.
    pub exposure_s: f64,
}

impl IcingCondition {
    /// The problems of the condition, each naming the field and the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut positive = |name: &str, v: f64, unit: &str| {
            if !v.is_finite() || v <= 0.0 {
                out.push(ui_text::tr!(
                    "case_writer.icing.must_be_a_number_above_0",
                    name = name,
                    unit = unit
                ));
            }
        };
        positive(
            ui_text::tr!("case_writer.icing.liquid_water_content"),
            self.liquid_water_content_g_m3,
            "g/m3",
        );
        positive(
            ui_text::tr!("case_writer.icing.median_volume_diameter"),
            self.median_volume_diameter_um,
            "um",
        );
        positive(
            ui_text::tr!("case_writer.icing.exposure_time"),
            self.exposure_s,
            "s",
        );
        if !self.temperature_c.is_finite()
            || self.temperature_c <= -100.0
            || self.temperature_c > 60.0
        {
            out.push(
                ui_text::tr!("case_writer.icing.temperature_must_be_between_100_and").to_string(),
            );
        }
        if self.median_volume_diameter_um > 5000.0 {
            out.push(
                ui_text::tr!("case_writer.icing.median_volume_diameter_above_5000_um").to_string(),
            );
        }
        out
    }

    /// The 5 fields as text lines for a record.
    pub fn record_lines(&self) -> [String; 5] {
        [
            ui_text::tr!(
                "case_writer.icing.icing_envelope",
                label = self.envelope.label()
            ),
            ui_text::tr!(
                "case_writer.icing.liquid_water_content_g_m3",
                liquid_water_content_g_m3 = self.liquid_water_content_g_m3
            ),
            ui_text::tr!(
                "case_writer.icing.median_volume_diameter_um",
                median_volume_diameter_um = self.median_volume_diameter_um
            ),
            ui_text::tr!(
                "case_writer.icing.temperature_degc",
                temperature_c = self.temperature_c
            ),
            ui_text::tr!(
                "case_writer.icing.exposure_time_s",
                exposure_s = self.exposure_s
            ),
        ]
    }
}

/// The air the droplets move in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirProperties {
    pub temperature_k: f64,
    pub pressure_pa: f64,
    pub viscosity_pa_s: f64,
}

impl AirProperties {
    /// Dry air at the given temperature and pressure, viscosity from Sutherland's law.
    pub fn at(temperature_k: f64, pressure_pa: f64) -> Self {
        AirProperties {
            temperature_k,
            pressure_pa,
            viscosity_pa_s: sutherland_viscosity(temperature_k),
        }
    }
    pub fn density(&self) -> f64 {
        self.pressure_pa / (R_AIR * self.temperature_k)
    }
}

/// The Stokes number of a droplet for a cylinder of diameter `cylinder_diameter_m`:
/// `rho_d d^2 U / (9 mu D)` (= `rho_d d^2 U / (18 mu R)`, the K of Langmuir and Blodgett).
pub fn stokes_number(
    droplet_density: f64,
    droplet_diameter_m: f64,
    speed_m_s: f64,
    viscosity_pa_s: f64,
    cylinder_diameter_m: f64,
) -> f64 {
    droplet_density * droplet_diameter_m.powi(2) * speed_m_s
        / (9.0 * viscosity_pa_s * cylinder_diameter_m)
}

/// The droplet Reynolds number `rho_a d U / mu` at the free-stream speed.
pub fn droplet_reynolds(air: &AirProperties, droplet_diameter_m: f64, speed_m_s: f64) -> f64 {
    air.density() * droplet_diameter_m * speed_m_s / air.viscosity_pa_s
}

/// The collection efficiency of a circular cylinder in inviscid, incompressible flow for droplets
/// with Stokes drag, from the Stokes number: Langmuir and Blodgett (1946), as quoted in
/// Appendix A of arXiv:2301.01046. Zero up to the critical Stokes number 1/8. It is only an
/// approximation near the critical value (the source says so); the numerical value at St = 0.7
/// in that paper is 0.2793, the expression gives 0.261.
pub fn langmuir_blodgett_efficiency(stokes: f64) -> f64 {
    if stokes <= 0.125 {
        0.0
    } else if stokes < 1.1 {
        0.466 * (8.0 * stokes).log10().powi(2)
    } else {
        stokes / (stokes + std::f64::consts::FRAC_PI_2)
    }
}

/// The window the droplets are released from: a plane upstream of the body, normal to the flow.
/// `u_extent` spans the window along one side (m); `v_extent` along the other (all zero for a 2D
/// case, which uses `depth_m` as the other side).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ReleaseWindow {
    pub origin: [f64; 3],
    pub u_extent: [f64; 3],
    pub u_count: usize,
    pub v_extent: [f64; 3],
    pub v_count: usize,
    pub depth_m: f64,
}

fn norm(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

impl ReleaseWindow {
    /// The window area, m2.
    pub fn area_m2(&self) -> f64 {
        if self.v_count <= 1 {
            norm(self.u_extent) * self.depth_m
        } else {
            let u = self.u_extent;
            let v = self.v_extent;
            norm([
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ])
        }
    }

    /// The start position of every parcel: the centre of each cell of the window.
    pub fn positions(&self) -> Vec<[f64; 3]> {
        let mut out = Vec::new();
        for j in 0..self.v_count.max(1) {
            for i in 0..self.u_count {
                let s = (i as f64 + 0.5) / self.u_count as f64;
                let t = if self.v_count <= 1 {
                    0.0
                } else {
                    (j as f64 + 0.5) / self.v_count as f64
                };
                out.push([
                    self.origin[0] + s * self.u_extent[0] + t * self.v_extent[0],
                    self.origin[1] + s * self.u_extent[1] + t * self.v_extent[1],
                    self.origin[2] + s * self.u_extent[2] + t * self.v_extent[2],
                ]);
            }
        }
        out
    }

    fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.u_count == 0 {
            out.push(
                ui_text::tr!("case_writer.icing.the_release_window_needs_at_least").to_string(),
            );
        }
        if norm(self.u_extent) <= 0.0 || !norm(self.u_extent).is_finite() {
            out.push(ui_text::tr!("case_writer.icing.the_first_side_of_the_release").to_string());
        }
        if self.v_count > 1 && self.area_m2() <= 0.0 {
            out.push(ui_text::tr!("case_writer.icing.the_two_sides_of_the_release").to_string());
        }
        if self.v_count <= 1 && (!self.depth_m.is_finite() || self.depth_m <= 0.0) {
            out.push(ui_text::tr!("case_writer.icing.a_2d_release_window_needs_the").to_string());
        }
        out
    }
}

/// Everything the droplet tracking needs.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DropletCase {
    pub condition: IcingCondition,
    /// Free-stream speed, m/s, and its direction (any length; it is normalised).
    pub speed_m_s: f64,
    pub flow_direction: [f64; 3],
    /// Static pressure, Pa.
    pub pressure_pa: f64,
    /// Droplet density, kg/m3 (water is 1000). Other values are for scaled validation cases.
    pub droplet_density_kg_m3: f64,
    /// Air viscosity in Pa s. `None` takes Sutherland's law at the condition's temperature.
    pub air_viscosity_pa_s: Option<f64>,
    pub window: ReleaseWindow,
    /// The velocity the parcels start with, m/s. `None` starts them at the free-stream velocity
    /// (droplets that have been carried upstream long enough); a particle that enters a flow at
    /// rest (ADV-33) sets it.
    #[serde(default)]
    pub release_velocity_m_s: Option<[f64; 3]>,
    /// Gravity, m/s2, in the case's axes (zero leaves the droplets unaffected by weight).
    pub gravity_m_s2: [f64; 3],
    /// Time step of the tracking, s, and the end time (the droplets must have left the domain).
    pub delta_t_s: f64,
    pub end_time_s: f64,
    /// The wall patches whose droplet hits are recorded for the ice shape (FAA-11,
    /// `ice_shape`): empty records nothing.
    #[serde(default)]
    pub ice_patches: Vec<String>,
}

/// The name of the cloud function that records the droplet hits; the ice shape reads
/// `postProcessing/lagrangian/kinematicCloud/<name>/<time>/<patch>.dat`.
pub const HIT_FUNCTION_NAME: &str = "iceHits";

impl DropletCase {
    pub fn air(&self) -> AirProperties {
        let t_k = self.condition.temperature_c + 273.15;
        let mut air = AirProperties::at(t_k, self.pressure_pa);
        if let Some(mu) = self.air_viscosity_pa_s {
            air.viscosity_pa_s = mu;
        }
        air
    }

    /// The problems of the case, each naming the field and the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = self.condition.problems();
        if !self.speed_m_s.is_finite() || self.speed_m_s <= 0.0 {
            out.push(ui_text::tr!("case_writer.icing.the_free_stream_speed_must_be").to_string());
        }
        if norm(self.flow_direction) <= 0.0 {
            out.push(
                ui_text::tr!("case_writer.icing.the_flow_direction_has_no_length").to_string(),
            );
        }
        if !self.pressure_pa.is_finite() || self.pressure_pa <= 0.0 {
            out.push(ui_text::tr!("case_writer.icing.the_pressure_must_be_above_0").to_string());
        }
        if !self.droplet_density_kg_m3.is_finite() || self.droplet_density_kg_m3 <= 0.0 {
            out.push(
                ui_text::tr!("case_writer.icing.the_droplet_density_must_be_above").to_string(),
            );
        }
        if self.delta_t_s <= 0.0 || self.end_time_s <= self.delta_t_s {
            out.push(ui_text::tr!("case_writer.icing.the_tracking_end_time_must_be").to_string());
        }
        out.extend(self.window.problems());
        for patch in &self.ice_patches {
            if patch.is_empty()
                || !patch
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                out.push(ui_text::tr!(
                    "case_writer.icing.the_ice_shape_patch_is_not",
                    patch = patch
                ));
            }
        }
        // OpenFOAM drops a parcel that holds less mass than one droplet, with no message.
        if out.is_empty() {
            let parcels = self.window.positions().len().max(1) as f64;
            let droplet_mass = self.droplet_density_kg_m3
                * std::f64::consts::PI
                * (self.condition.median_volume_diameter_um * 1e-6).powi(3)
                / 6.0;
            if self.released_mass_kg() / parcels < droplet_mass {
                out.push(ui_text::tr!(
                    "case_writer.icing.each_parcel_would_hold_less_water",
                    parcels = format!("{:.3e}", self.released_mass_kg() / parcels),
                    droplet_mass = format!("{:.3e}", droplet_mass)
                ));
            }
        }
        out
    }

    /// The droplet mass the window releases during the exposure, kg:
    /// `LWC * U * window area * exposure`.
    pub fn released_mass_kg(&self) -> f64 {
        self.condition.liquid_water_content_g_m3
            * 1e-3
            * self.speed_m_s
            * self.window.area_m2()
            * self.condition.exposure_s
    }
}

fn header(class: &str, object: &str) -> String {
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    object      {object};\n}}\n\n"
    )
}

/// `constant/kinematicCloudProperties` of the case.
pub fn kinematic_cloud_properties(case: &DropletCase) -> String {
    let d = norm_dir(case.flow_direction);
    let u = case.release_velocity_m_s.unwrap_or([
        d[0] * case.speed_m_s,
        d[1] * case.speed_m_s,
        d[2] * case.speed_m_s,
    ]);
    format!(
        "{}// ORION: droplet cloud for ice accretion preparation.\n\
         // {}\n// {}\n// {}\n// {}\n// {}\n\
         solution\n{{\n    active          true;\n    coupled         false;\n    transient       yes;\n    cellValueSourceCorrection off;\n    maxCo           0.3;\n\n    sourceTerms\n    {{\n        schemes\n        {{\n        }}\n    }}\n\n    interpolationSchemes\n    {{\n        rho             cell;\n        U               cellPoint;\n        thermo:mu       cell;\n    }}\n\n    integrationSchemes\n    {{\n        U               Euler;\n    }}\n}}\n\n\
         constantProperties\n{{\n    rho0            {};\n    constantVolume  true;\n}}\n\n\
         subModels\n{{\n    particleForces\n    {{\n        sphereDrag;\n    }}\n\n    injectionModels\n    {{\n        droplets\n        {{\n            type            manualInjection;\n            massTotal       {:.9e};\n            parcelBasisType mass;\n            SOI             0;\n            positionsFile   \"kinematicCloudPositions\";\n            U0              ({} {} {});\n            sizeDistribution\n            {{\n                type fixedValue;\n                fixedValueDistribution\n                {{\n                    value   {:.9e};\n                }}\n            }}\n        }}\n    }}\n\n    dispersionModel none;\n\n    patchInteractionModel standardWallInteraction;\n\n    standardWallInteractionCoeffs\n    {{\n        type        stick;\n    }}\n\n    surfaceFilmModel none;\n\n    collisionModel none;\n\n    stochasticCollisionModel none;\n}}\n\ncloudFunctions\n{{\n{}}}\n",
        header("dictionary", "kinematicCloudProperties"),
        case.condition.record_lines()[0],
        case.condition.record_lines()[1],
        case.condition.record_lines()[2],
        case.condition.record_lines()[3],
        case.condition.record_lines()[4],
        case.droplet_density_kg_m3,
        case.released_mass_kg(),
        u[0],
        u[1],
        u[2],
        case.condition.median_volume_diameter_um * 1e-6,
        hit_function(case),
    )
}

/// The cloud function that records every droplet that sticks on an ice-shape patch: its time,
/// face, droplet size, and the number of droplets the parcel stands for. Empty without patches.
fn hit_function(case: &DropletCase) -> String {
    if case.ice_patches.is_empty() {
        return String::new();
    }
    format!(
        "    {HIT_FUNCTION_NAME}\n    {{\n        type            particlePostProcessing;\n        maxStoredParcels {};\n        patches         ({});\n    }}\n",
        case.window.positions().len().max(1),
        case.ice_patches.join(" ")
    )
}

fn norm_dir(v: [f64; 3]) -> [f64; 3] {
    let n = norm(v);
    [v[0] / n, v[1] / n, v[2] / n]
}

/// `constant/kinematicCloudPositions`: one point per parcel.
pub fn kinematic_cloud_positions(case: &DropletCase) -> String {
    let mut s = header("vectorField", "kinematicCloudPositions");
    let pts = case.window.positions();
    s.push_str(&format!("{}\n(\n", pts.len()));
    for p in pts {
        s.push_str(&format!("({:.9} {:.9} {:.9})\n", p[0], p[1], p[2]));
    }
    s.push_str(")\n");
    s
}

/// `constant/thermophysicalProperties`: the air of the condition, for the carrier phase.
pub fn thermophysical_properties(case: &DropletCase) -> String {
    let air = case.air();
    format!(
        "{}thermoType\n{{\n    type            hePsiThermo;\n    mixture         pureMixture;\n    transport       const;\n    thermo          eConst;\n    equationOfState perfectGas;\n    specie          specie;\n    energy          sensibleInternalEnergy;\n}}\n\nmixture\n{{\n    specie\n    {{\n        molWeight   {};\n    }}\n    thermodynamics\n    {{\n        Cv          {};\n        Hf          0;\n    }}\n    transport\n    {{\n        mu          {:e};\n        Pr          0.7;\n    }}\n}}\n",
        header("dictionary", "thermophysicalProperties"),
        8314.462618 / R_AIR,
        R_AIR / 0.4,
        air.viscosity_pa_s,
    )
}

/// The icing condition record (FAA-11): the 5 condition fields and the ice-shape mark, as JSON.
pub fn condition_record_json(condition: &IcingCondition) -> String {
    format!(
        "{{\n  \"envelope\": \"{}\",\n  \"liquid_water_content_g_m3\": {},\n  \"median_volume_diameter_um\": {},\n  \"temperature_c\": {},\n  \"exposure_s\": {},\n  \"ice_shape_mark\": \"{}\"\n}}\n",
        condition.envelope.label(),
        condition.liquid_water_content_g_m3,
        condition.median_volume_diameter_um,
        condition.temperature_c,
        condition.exposure_s,
        ANALYTICAL_ICE_MARK
    )
}

/// Writes the droplet files into the `constant` folder of `case_dir` (a copy of the solved flow
/// case) and the condition record next to it. Returns the problems when the case is not valid,
/// writing nothing.
pub fn write_cloud_files(
    case_dir: &std::path::Path,
    case: &DropletCase,
) -> Result<(), Vec<String>> {
    let problems = case.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let constant = case_dir.join("constant");
    let write = |path: std::path::PathBuf, text: String| {
        std::fs::write(&path, text).map_err(|e| {
            vec![ui_text::tr!(
                "case_writer.icing.could_not_write_check_that_the",
                n = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                kind = e.kind()
            )]
        })
    };
    std::fs::create_dir_all(&constant).map_err(|e| {
        vec![ui_text::tr!(
            "case_writer.icing.could_not_create_the_constant_folder",
            kind = e.kind()
        )]
    })?;
    write(
        constant.join("kinematicCloudProperties"),
        kinematic_cloud_properties(case),
    )?;
    write(
        constant.join("kinematicCloudPositions"),
        kinematic_cloud_positions(case),
    )?;
    write(
        constant.join("thermophysicalProperties"),
        thermophysical_properties(case),
    )?;
    write(
        constant.join("turbulenceProperties"),
        format!(
            "{}simulationType laminar;\n",
            header("dictionary", "turbulenceProperties")
        ),
    )?;
    write(
        constant.join("momentumTransport"),
        format!(
            "{}simulationType laminar;\n",
            header("dictionary", "momentumTransport")
        ),
    )?;
    write(
        constant.join("g"),
        format!(
            "{}dimensions      [0 1 -2 0 0 0 0];\nvalue           ({} {} {});\n",
            header("uniformDimensionedVectorField", "g"),
            case.gravity_m_s2[0],
            case.gravity_m_s2[1],
            case.gravity_m_s2[2]
        ),
    )?;
    write(
        case_dir.join("icing-condition.json"),
        condition_record_json(&case.condition),
    )?;
    prepare_flow_copy(case_dir, case)
}

/// The time directory with the largest number in `case_dir`, as its name and value.
fn latest_time(case_dir: &std::path::Path) -> Option<(String, f64)> {
    std::fs::read_dir(case_dir)
        .ok()?
        .filter_map(|e| {
            let name = e.ok()?.file_name().to_str()?.to_string();
            let value = name.parse::<f64>().ok()?;
            Some((name, value))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// A droplet case made from a solved steady flow case (`simpleFoam`, the PRJ-02 icing template)
/// still carries that case's `controlDict` (a steady solver, thousands of 1 s steps) and steady
/// `ddtSchemes`, with which `uncoupledKinematicParcelFoam` would track steadily (and stop for a
/// missing `calcFrequency`) or for the wrong time. When the folder's `controlDict` names another
/// application, make it a transient tracking run from the flow's last time for `end_time_s` at
/// `delta_t_s`, use Euler time schemes, and give the last time the `T` field the solver reads
/// (copied from `0/T`). A folder without a `controlDict`, or one that already names the droplet
/// solver, is left alone.
fn prepare_flow_copy(case_dir: &std::path::Path, case: &DropletCase) -> Result<(), Vec<String>> {
    let control = case_dir.join("system/controlDict");
    let Ok(text) = std::fs::read_to_string(&control) else {
        return Ok(());
    };
    if text.contains("uncoupledKinematicParcelFoam") {
        return Ok(());
    }
    let fail = |what: &str, e: std::io::Error| {
        vec![ui_text::tr!(
            "case_writer.icing.could_not_update_check_that_the",
            what = what,
            kind = e.kind()
        )]
    };
    let (start_name, start) = latest_time(case_dir).unwrap_or(("0".to_string(), 0.0));
    let end = start + case.end_time_s;
    let body = format!(
        "application     uncoupledKinematicParcelFoam;\nstartFrom       startTime;\n\
         startTime       {start_name};\nstopAt          endTime;\nendTime         {end};\n\
         deltaT          {dt};\nwriteControl    runTime;\nwriteInterval   {interval};\n\
         purgeWrite      0;\nwriteFormat     ascii;\nwritePrecision  8;\n\
         timeFormat      general;\ntimePrecision   8;\nrunTimeModifiable true;\n",
        dt = case.delta_t_s,
        interval = case.end_time_s,
    );
    std::fs::write(
        &control,
        format!("{}{body}", header("dictionary", "controlDict")),
    )
    .map_err(|e| fail("system/controlDict", e))?;

    let schemes = case_dir.join("system/fvSchemes");
    if let Ok(text) = std::fs::read_to_string(&schemes) {
        if let Some(at) = text.find("ddtSchemes") {
            let (before, after) = text.split_at(at);
            // not-ui-text: OpenFOAM scheme name
            let edited = after.replacen("steadyState", "Euler", 1);
            std::fs::write(&schemes, format!("{before}{edited}"))
                .map_err(|e| fail("system/fvSchemes", e))?;
        }
    }

    let (latest, _) = latest_time(case_dir).unwrap_or(("0".to_string(), 0.0));
    let target = case_dir.join(&latest).join("T");
    let source = case_dir.join("0/T");
    if !target.exists() && source.exists() {
        std::fs::copy(&source, &target)
            .map_err(|e| fail(ui_text::tr!("case_writer.icing.the_t_field"), e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case() -> DropletCase {
        DropletCase {
            condition: IcingCondition {
                envelope: IcingEnvelope::AppendixCContinuousMaximum,
                liquid_water_content_g_m3: 0.5,
                median_volume_diameter_um: 20.0,
                temperature_c: -10.0,
                exposure_s: 60.0,
            },
            speed_m_s: 50.0,
            flow_direction: [1.0, 0.0, 0.0],
            pressure_pa: 101_325.0,
            droplet_density_kg_m3: 1000.0,
            air_viscosity_pa_s: None,
            window: ReleaseWindow {
                origin: [-1.0, 0.0, 0.0],
                u_extent: [0.0, 0.1, 0.0],
                u_count: 10,
                v_extent: [0.0; 3],
                v_count: 1,
                depth_m: 0.2,
            },
            release_velocity_m_s: None,
            gravity_m_s2: [0.0; 3],
            delta_t_s: 1e-4,
            end_time_s: 0.1,
            ice_patches: Vec::new(),
        }
    }

    #[test]
    fn test_adv_32_langmuir_blodgett_values_are_those_of_the_published_expression() {
        assert_eq!(langmuir_blodgett_efficiency(0.1), 0.0);
        assert!((langmuir_blodgett_efficiency(0.7) - 0.2609).abs() < 1e-3);
        assert!((langmuir_blodgett_efficiency(2.0) - 0.5601).abs() < 1e-3);
        assert!((langmuir_blodgett_efficiency(5.0) - 0.7609).abs() < 1e-3);
        // Continuous at St = 1.1 to within the source's own approximation (3 percent).
        let below = langmuir_blodgett_efficiency(1.0999);
        let above = langmuir_blodgett_efficiency(1.1001);
        assert!((below - above).abs() < 0.03);
    }

    #[test]
    fn test_adv_32_stokes_number_matches_a_hand_calculation() {
        // 20 um water droplets, 50 m/s, air at -10 C, 0.1 m cylinder:
        // 1000 * (20e-6)^2 * 50 / (9 * 1.67e-5 * 0.1) = 1.33.
        let air = AirProperties::at(263.15, 101_325.0);
        let st = stokes_number(1000.0, 20e-6, 50.0, air.viscosity_pa_s, 0.1);
        assert!((st - 1.33).abs() < 0.03, "{st}");
        let re = droplet_reynolds(&air, 20e-6, 50.0);
        assert!((re - 80.0).abs() < 4.0, "{re}");
    }

    #[test]
    fn test_adv_32_released_mass_is_lwc_times_speed_times_window_times_exposure() {
        // 0.5 g/m3 * 50 m/s * (0.1 m * 0.2 m) * 60 s = 0.03 kg.
        assert!((case().released_mass_kg() - 0.03).abs() < 1e-12);
    }

    #[test]
    fn test_adv_32_positions_are_cell_centres_of_the_window() {
        let p = case().window.positions();
        assert_eq!(p.len(), 10);
        assert!((p[0][1] - 0.005).abs() < 1e-12 && (p[9][1] - 0.095).abs() < 1e-12);
        assert!(p.iter().all(|q| q[0] == -1.0 && q[2] == 0.0));
    }

    #[test]
    fn test_adv_32_properties_dictionary_carries_size_mass_speed_and_stick() {
        let text = kinematic_cloud_properties(&case());
        assert!(text.contains("massTotal       3.000000000e-2;"), "{text}");
        assert!(text.contains("value   2.000000000e-5;"));
        assert!(text.contains("U0              (50 0 0);"));
        assert!(text.contains("type        stick;"));
        assert!(text.contains("Liquid water content: 0.5 g/m3"));
        assert!(
            crate::dict_syntax::check(&text).is_ok(),
            "{:?}",
            crate::dict_syntax::check(&text)
        );
    }

    #[test]
    fn test_adv_32_invalid_conditions_name_the_field_and_the_fix() {
        let mut c = case();
        c.condition.median_volume_diameter_um = 0.0;
        c.condition.liquid_water_content_g_m3 = f64::NAN;
        c.speed_m_s = -1.0;
        c.window.depth_m = 0.0;
        let found = c.problems().join("\n");
        assert!(
            found.contains("Median volume diameter must be a number above 0 um. Enter a value.")
        );
        assert!(found.contains("Liquid water content must be a number above 0 g/m3"));
        assert!(found.contains("free-stream speed must be above 0 m/s"));
        assert!(found.contains("case depth"));
        let dir = std::env::temp_dir().join(format!("orion-icing-bad-{}", std::process::id()));
        assert!(write_cloud_files(&dir, &c).is_err());
        assert!(!dir.exists(), "nothing is written for an invalid case");
    }

    #[test]
    fn test_faa_11_record_has_all_five_condition_fields_and_the_analytical_mark() {
        let lines = case().condition.record_lines();
        assert_eq!(lines.len(), 5);
        let json = condition_record_json(&case().condition);
        for key in [
            "\"envelope\"",
            "\"liquid_water_content_g_m3\": 0.5",
            "\"median_volume_diameter_um\": 20",
            "\"temperature_c\": -10",
            "\"exposure_s\": 60",
        ] {
            assert!(json.contains(key), "{key} in {json}");
        }
        assert!(json.contains(ANALYTICAL_ICE_MARK));
    }

    #[test]
    fn test_adv_32_parcels_lighter_than_one_droplet_are_refused() {
        let mut c = case();
        assert!(c.problems().is_empty(), "{:?}", c.problems());
        c.condition.exposure_s = 1e-9;
        let found = c.problems().join("\n");
        assert!(found.contains("less water"), "{found}");
        assert!(found.contains("Raise the exposure time"));
    }

    #[test]
    fn test_adv_33_a_release_velocity_replaces_the_free_stream_velocity() {
        let mut c = case();
        c.release_velocity_m_s = Some([0.0; 3]);
        assert!(kinematic_cloud_properties(&c).contains("U0              (0 0 0);"));
    }

    #[test]
    fn test_adv_32_files_are_written_into_the_case() {
        let dir = std::env::temp_dir().join(format!("orion-icing-ok-{}", std::process::id()));
        write_cloud_files(&dir, &case()).unwrap();
        for f in [
            "constant/kinematicCloudProperties",
            "constant/kinematicCloudPositions",
            "constant/thermophysicalProperties",
            "constant/turbulenceProperties",
            "icing-condition.json",
        ] {
            assert!(dir.join(f).is_file(), "{f}");
        }
        let positions =
            std::fs::read_to_string(dir.join("constant/kinematicCloudPositions")).unwrap();
        assert!(positions.contains("\n10\n("));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn test_prj_02_a_solved_steady_flow_copy_becomes_a_transient_tracking_case() {
        let dir = std::env::temp_dir().join(format!("orion-icing-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::create_dir_all(dir.join("0")).unwrap();
        std::fs::create_dir_all(dir.join("182")).unwrap();
        std::fs::write(dir.join("0/T"), "T field").unwrap();
        std::fs::write(
            dir.join("system/controlDict"),
            "application simpleFoam;\nendTime 3000;\ndeltaT 1;\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("system/fvSchemes"),
            "ddtSchemes\n{\n    default steadyState;\n}\ngradSchemes { default Gauss linear; }\n",
        )
        .unwrap();
        write_cloud_files(&dir, &case()).unwrap();
        let control = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(
            control.contains("uncoupledKinematicParcelFoam"),
            "{control}"
        );
        assert!(control.contains("startTime       182;"), "{control}");
        assert!(control.contains("endTime         182.1;"), "{control}");
        assert!(control.contains("deltaT          0.0001;"), "{control}");
        let schemes = std::fs::read_to_string(dir.join("system/fvSchemes")).unwrap();
        assert!(schemes.contains("default Euler;") && !schemes.contains("steadyState"));
        assert_eq!(
            std::fs::read_to_string(dir.join("182/T")).unwrap(),
            "T field"
        );
        // A second run leaves the (now droplet) controlDict alone.
        write_cloud_files(&dir, &case()).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("system/controlDict")).unwrap(),
            control
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
