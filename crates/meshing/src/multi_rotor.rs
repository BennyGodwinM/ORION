//! ADV-21: several rotors in one case, each with its own speed and direction.
//!
//! The case is a box of air with `n` rotors side by side, each a multiple reference frame (MRF)
//! zone (`rotor_zone::RotorZone`, one `MRFn` entry per rotor in `constant/MRFProperties`) holding
//! flat, pitched blades. The blades are closed thin plates written as one STL (one `solid` per
//! blade, named `rotor<name>_blade<k>`), meshed with `blockMesh` and `snappyHexMesh`; each blade
//! is its own wall patch, so a `forces` function object per rotor (over that rotor's blades only)
//! gives every rotor its own thrust and torque. `pimpleFoam` marches the case in time for a
//! number of revolutions of the slowest rotor (one by default), with the MRF zones turning each
//! rotor's cells at its own rate.
//!
//! Direction: the rotation rate is signed about the thrust axis. A rotor turning the other way
//! gets its blades pitched the other way (mirrored), so every rotor pushes the air the same way.
//! The thrust axis is the unit vector the blades are pushed along; the air is pushed along its
//! opposite, here +x (so the axis is -x).

use crate::rotor_zone::{write_zone_files, Rotation, RotorZone};
use crate::wedge_shock::write;
use post_processing::rotor_performance::{case_performance, RotorPerformance, RotorSetup};
use std::path::Path;

/// The thrust axis: the blades are pushed along -x, the air along +x.
pub const THRUST_AXIS: [f64; 3] = [-1.0, 0.0, 0.0];

/// One rotor.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RotorSpec {
    /// A letter or word: the patches are `rotor<name>_blade<k>` and the zone `rotor<name>`.
    pub name: String,
    /// The hub centre, m.
    pub centre_m: [f64; 3],
    /// The rotation rate, rpm, about the thrust axis; negative turns the other way.
    pub rpm: f64,
    /// The blade tip radius, m.
    pub radius_m: f64,
    pub blades: u32,
    /// The blade pitch (angle between the blade chord and the rotor plane) for a rotor turning
    /// the positive way; a rotor turning the other way gets the mirrored blade.
    pub pitch_deg: f64,
}

impl RotorSpec {
    pub fn zone_name(&self) -> String {
        format!("rotor{}", self.name)
    }

    pub fn blade_patches(&self) -> Vec<String> {
        (1..=self.blades)
            .map(|k| format!("rotor{}_blade{k}", self.name))
            .collect()
    }

    /// The MRF zone: a cylinder a little wider than the blades.
    pub fn zone(&self) -> RotorZone {
        RotorZone {
            name: self.zone_name(),
            origin: self.centre_m,
            axis: THRUST_AXIS,
            radius: self.radius_m * 1.15,
            extent: self.radius_m * 0.7,
            rotation: Rotation::Rpm(self.rpm),
            non_rotating_patches: Vec::new(),
        }
    }
}

/// The whole case.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MultiRotorSpec {
    pub rotors: Vec<RotorSpec>,
    /// The air speed at the inlet along +x, m/s (0 for static thrust).
    pub inflow_m_s: f64,
    /// How long to run, in revolutions of the slowest rotor.
    pub revolutions: f64,
    /// Blade surface refinement level over the base cell (cells of R/5).
    pub blade_level: u32,
    pub max_courant: f64,
    pub density_kg_m3: f64,
    /// ADV-24: `Some(n)` makes the box a duct (walls on the four sides, 1.25 radii of room round
    /// the rotors) and marches it steady with `simpleFoam` for `n` iterations, with the inlet and
    /// outlet pressure averages written, so the rotor's pressure rise against the flow rate
    /// (`inflow_m_s` times the duct's area) can be read. `None` is the open box of ADV-21.
    #[serde(default)]
    pub duct_iterations: Option<u32>,
}

impl Default for MultiRotorSpec {
    /// Two rotors of 0.2 m radius 0.6 m apart: A at 1200 rpm, B at 1800 rpm the other way round.
    fn default() -> Self {
        let rotor = |name: &str, y: f64, rpm: f64| RotorSpec {
            name: name.into(),
            centre_m: [0.0, y, 0.0],
            rpm,
            radius_m: 0.2,
            blades: 2,
            pitch_deg: 10.0,
        };
        MultiRotorSpec {
            rotors: vec![rotor("A", -0.3, 1200.0), rotor("B", 0.3, -1800.0)],
            inflow_m_s: 0.0,
            revolutions: 1.0,
            blade_level: 2,
            max_courant: 1.0,
            density_kg_m3: 1.2,
            duct_iterations: None,
        }
    }
}

fn is_word(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(|f| f.is_ascii_alphabetic()) && c.all(|x| x.is_ascii_alphanumeric())
}

impl MultiRotorSpec {
    /// The slowest rotor's rate, rpm (the run is timed by it).
    pub fn slowest_rpm(&self) -> f64 {
        self.rotors
            .iter()
            .map(|r| r.rpm.abs())
            .fold(f64::INFINITY, f64::min)
    }

    /// The run's length, s.
    pub fn end_time_s(&self) -> f64 {
        self.revolutions * 60.0 / self.slowest_rpm()
    }

    /// The base cell size, m: a fifth of the largest radius.
    pub fn base_cell_m(&self) -> f64 {
        self.rotors.iter().map(|r| r.radius_m).fold(0.0, f64::max) / 5.0
    }

    /// Everything wrong with the input, each with its fix; empty when the case can be written.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.rotors.is_empty() || self.rotors.len() > 8 {
            out.push(ui_text::tr!("meshing.multi_rotor.give_between_1_and_8_rotors").to_string());
            return out;
        }
        for r in &self.rotors {
            if !is_word(&r.name) || r.name.len() > 8 {
                out.push(ui_text::tr!(
                    "meshing.multi_rotor.the_rotor_name_must_be_1",
                    r = r.name
                ));
            }
            if !(r.rpm.is_finite() && r.rpm != 0.0) {
                out.push(ui_text::tr!(
                    "meshing.multi_rotor.rotor_has_no_rotation_rate_enter",
                    r = r.name
                ));
            }
            if !(r.radius_m.is_finite() && (0.01..=10.0).contains(&r.radius_m)) {
                out.push(ui_text::tr!(
                    "meshing.multi_rotor.rotor_has_a_radius_of_m",
                    r = r.name,
                    radius_m = r.radius_m
                ));
            }
            if !(1..=12).contains(&r.blades) {
                out.push(ui_text::tr!(
                    "meshing.multi_rotor.rotor_has_blades_enter_from_1",
                    r = r.name,
                    blades = r.blades
                ));
            }
            if !(r.pitch_deg.is_finite() && r.pitch_deg.abs() <= 45.0) {
                out.push(ui_text::tr!(
                    "meshing.multi_rotor.rotor_has_a_blade_pitch_of",
                    r = r.name,
                    pitch_deg = r.pitch_deg
                ));
            }
            if r.centre_m.iter().any(|c| !c.is_finite()) {
                out.push(ui_text::tr!(
                    "meshing.multi_rotor.rotor_has_a_centre_that_is",
                    r = r.name
                ));
            }
        }
        if !out.is_empty() {
            return out;
        }
        let names: Vec<&str> = self.rotors.iter().map(|r| r.name.as_str()).collect();
        for (i, n) in names.iter().enumerate() {
            if names[i + 1..].contains(n) {
                out.push(ui_text::tr!(
                    "meshing.multi_rotor.two_rotors_are_both_called_give",
                    n = n
                ));
            }
        }
        let zones: Vec<RotorZone> = self.rotors.iter().map(RotorSpec::zone).collect();
        if let Err(e) = crate::rotor_zone::validate_zones(&zones) {
            out.push(e);
        }
        if !(self.inflow_m_s.is_finite() && self.inflow_m_s.abs() <= 100.0) {
            out.push(ui_text::tr!("meshing.multi_rotor.the_inflow_speed_must_be_a").to_string());
        }
        if !(self.revolutions.is_finite() && (0.1..=100.0).contains(&self.revolutions)) {
            out.push(ui_text::tr!("meshing.multi_rotor.run_for_0_1_to_100").to_string());
        }
        if !(1..=4).contains(&self.blade_level) {
            out.push(
                ui_text::tr!("meshing.multi_rotor.the_blade_refinement_level_must_be").to_string(),
            );
        }
        if !(self.max_courant.is_finite() && self.max_courant > 0.0 && self.max_courant <= 5.0) {
            out.push(
                ui_text::tr!("meshing.multi_rotor.the_courant_number_must_be_greater").to_string(),
            );
        }
        if self
            .duct_iterations
            .is_some_and(|n| !(10..=100_000).contains(&n))
        {
            out.push(ui_text::tr!("meshing.multi_rotor.run_a_duct_for_10_to").to_string());
        }
        if !(self.density_kg_m3.is_finite() && self.density_kg_m3 > 0.0) {
            out.push(
                ui_text::tr!("meshing.multi_rotor.the_air_density_must_be_greater").to_string(),
            );
        }
        out
    }

    /// ADV-24: the duct's cross-section area, m2 (the volume flow is the inflow speed times it).
    pub fn duct_area_m2(&self) -> f64 {
        let (lo, hi) = self.box_m();
        (hi[1] - lo[1]) * (hi[2] - lo[2])
    }

    /// The box the air is in: from 3 radii upstream to 5 radii downstream of the rotors, and 2
    /// radii past the outermost rotors on every other side.
    pub fn box_m(&self) -> ([f64; 3], [f64; 3]) {
        let rmax = self.rotors.iter().map(|r| r.radius_m).fold(0.0, f64::max);
        let side = if self.duct_iterations.is_some() {
            1.25
        } else {
            2.0
        };
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for r in &self.rotors {
            for c in 0..3 {
                lo[c] = lo[c].min(r.centre_m[c]);
                hi[c] = hi[c].max(r.centre_m[c]);
            }
        }
        (
            [lo[0] - 3.0 * rmax, lo[1] - side * rmax, lo[2] - side * rmax],
            [hi[0] + 5.0 * rmax, hi[1] + side * rmax, hi[2] + side * rmax],
        )
    }
}

fn cross(u: [f64; 3], v: [f64; 3]) -> [f64; 3] {
    [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]
}

/// The STL of a rotor's blades: closed boxes (radial 0.15 R to 0.9 R, chord 0.3 R, thickness
/// 0.03 R), blade `k` turned 360 k / n degrees about the axis and pitched so that a rotor turning
/// the positive way (`t = axis x radial`) pushes its blades along +axis and the air along -axis.
pub fn blades_stl(rotor: &RotorSpec) -> String {
    let a = THRUST_AXIS;
    let r = rotor.radius_m;
    let (s0, s1, c0, c1, th) = (0.15 * r, 0.9 * r, -0.15 * r, 0.15 * r, 0.03 * r);
    let direction = rotor.rpm.signum();
    let phi = (rotor.pitch_deg * direction).to_radians();
    let mut out = String::new();
    for k in 0..rotor.blades {
        let angle = std::f64::consts::TAU * f64::from(k) / f64::from(rotor.blades);
        let radial = [0.0, angle.cos(), angle.sin()];
        let t = cross(a, radial);
        let chord = [0, 1, 2].map(|i| phi.cos() * t[i] + phi.sin() * a[i]);
        let normal = [0, 1, 2].map(|i| -phi.sin() * t[i] + phi.cos() * a[i]);
        let corner = |s: f64, c: f64, n: f64| -> [f64; 3] {
            [0, 1, 2].map(|i| rotor.centre_m[i] + s * radial[i] + c * chord[i] + n * normal[i])
        };
        let v = |s: usize, c: usize, n: usize| {
            corner(
                if s == 0 { s0 } else { s1 },
                if c == 0 { c0 } else { c1 },
                if n == 0 { -th / 2.0 } else { th / 2.0 },
            )
        };
        let quads: [[(usize, usize, usize); 4]; 6] = [
            [(0, 0, 0), (0, 1, 0), (0, 1, 1), (0, 0, 1)],
            [(1, 0, 0), (1, 0, 1), (1, 1, 1), (1, 1, 0)],
            [(0, 0, 0), (0, 0, 1), (1, 0, 1), (1, 0, 0)],
            [(0, 1, 0), (1, 1, 0), (1, 1, 1), (0, 1, 1)],
            [(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0)],
            [(0, 0, 1), (0, 1, 1), (1, 1, 1), (1, 0, 1)],
        ];
        let name = format!("rotor{}_blade{}", rotor.name, k + 1);
        // not-ui-text: STL file syntax
        out.push_str(&format!("solid {name}\n"));
        for q in quads {
            let p: Vec<[f64; 3]> = q.iter().map(|&(s, c, n)| v(s, c, n)).collect();
            for tri in [[p[0], p[1], p[2]], [p[0], p[2], p[3]]] {
                // not-ui-text: STL file syntax
                out.push_str("facet normal 0 0 0\n outer loop\n");
                for pt in tri {
                    out.push_str(&format!(
                        // not-ui-text: STL file syntax
                        "  vertex {:.8} {:.8} {:.8}\n",
                        pt[0], pt[1], pt[2]
                    ));
                }
                // not-ui-text: STL file syntax
                out.push_str(" endloop\nendfacet\n");
            }
        }
        // not-ui-text: STL file syntax
        out.push_str(&format!("endsolid {name}\n"));
    }
    out
}

fn vec3(p: [f64; 3]) -> String {
    format!("({} {} {})", p[0], p[1], p[2])
}

/// Writes the case into `dir`; nothing is written on invalid input. Run, in this order:
/// `blockMesh`, `snappyHexMesh -overwrite`, `topoSet`, `pimpleFoam`.
pub fn write_multi_rotor(dir: &Path, spec: &MultiRotorSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    let zones: Vec<RotorZone> = spec.rotors.iter().map(RotorSpec::zone).collect();
    one(write_zone_files(&zones, dir))?;

    let mut stl = String::new();
    for r in &spec.rotors {
        stl.push_str(&blades_stl(r));
    }
    let stl_path = dir.join("constant/triSurface/blades.stl");
    one(std::fs::create_dir_all(dir.join("constant/triSurface"))
        .and_then(|()| std::fs::write(&stl_path, stl))
        .map_err(|e| {
            ui_text::tr!(
                "meshing.multi_rotor.constant_trisurface_blades_stl_could_not",
                kind = e.kind()
            )
        }))?;

    let (lo, hi) = spec.box_m();
    let cs = spec.base_cell_m();
    let n = |c: usize| (((hi[c] - lo[c]) / cs).round() as u32).max(2);
    let (nx, ny, nz) = (n(0), n(1), n(2));
    one(write(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &format!(
            "scale 1;\nvertices\n(\n    ({x0} {y0} {z0})\n    ({x1} {y0} {z0})\n    ({x1} {y1} {z0})\n    ({x0} {y1} {z0})\n    ({x0} {y0} {z1})\n    ({x1} {y0} {z1})\n    ({x1} {y1} {z1})\n    ({x0} {y1} {z1})\n);\nblocks\n(\n    hex (0 1 2 3 4 5 6 7) ({nx} {ny} {nz}) simpleGrading (1 1 1)\n);\nedges\n(\n);\nboundary\n(\n    inlet {{ type patch; faces ((0 4 7 3)); }}\n    outlet {{ type patch; faces ((1 2 6 5)); }}\n    sides {{ type {side_type}; faces ((0 1 5 4) (3 7 6 2) (0 3 2 1) (4 5 6 7)); }}\n);\n",
            x0 = lo[0],
            y0 = lo[1],
            z0 = lo[2],
            x1 = hi[0],
            y1 = hi[1],
            z1 = hi[2],
            side_type = if spec.duct_iterations.is_some() { "wall" } else { "patch" },
        ),
    ))?;

    let patches: Vec<String> = spec
        .rotors
        .iter()
        .flat_map(RotorSpec::blade_patches)
        .collect();
    let level = spec.blade_level;
    let regions: String = patches
        .iter()
        .map(|p| format!("            {p} {{ name {p}; }}\n"))
        .collect();
    let surface_regions: String = patches
        .iter()
        .map(|p| {
            format!(
                "                {p} {{ level ({level} {level}); patchInfo {{ type wall; }} }}\n"
            )
        })
        .collect();
    let zone_geometry: String = zones
        .iter()
        .map(|z| {
            let (p1, p2) = z.end_points();
            format!(
                "    zone_{n} {{ type searchableCylinder; point1 {p1}; point2 {p2}; radius {r}; }}\n",
                n = z.name,
                p1 = vec3(p1),
                p2 = vec3(p2),
                r = z.radius
            )
        })
        .collect();
    let zone_refinement: String = zones
        .iter()
        .map(|z| {
            format!(
                "        zone_{} {{ mode inside; levels ((1e15 {level})); }}\n",
                z.name
            )
        })
        .collect();
    let inside = [
        lo[0] + 0.5 * cs * 5.0 * 0.5,
        lo[1] + 0.5 * cs * 5.0 * 0.5,
        lo[2] + 0.5 * cs * 5.0 * 0.5,
    ];
    one(write(
        dir,
        "system/snappyHexMeshDict",
        "dictionary",
        &format!(
            "castellatedMesh true;\nsnap true;\naddLayers false;\ngeometry\n{{\n    blades.stl\n    {{\n        type triSurfaceMesh;\n        name blades;\n        regions\n        {{\n{regions}        }}\n    }}\n{zone_geometry}}}\ncastellatedMeshControls\n{{\n    maxLocalCells 2000000;\n    maxGlobalCells 4000000;\n    minRefinementCells 0;\n    nCellsBetweenLevels 2;\n    maxLoadUnbalance 0.1;\n    allowFreeStandingZoneFaces true;\n    resolveFeatureAngle 30;\n    features ( );\n    refinementSurfaces\n    {{\n        blades\n        {{\n            level ({level} {level});\n            regions\n            {{\n{surface_regions}            }}\n        }}\n    }}\n    refinementRegions\n    {{\n{zone_refinement}    }}\n    locationInMesh {loc};\n}}\nsnapControls\n{{\n    nSmoothPatch 3;\n    tolerance 2.0;\n    nSolveIter 30;\n    nRelaxIter 5;\n    nFeatureSnapIter 10;\n    implicitFeatureSnap false;\n    explicitFeatureSnap false;\n    multiRegionFeatureSnap false;\n}}\naddLayersControls\n{{\n    relativeSizes true;\n    layers {{ }}\n    expansionRatio 1.0;\n    finalLayerThickness 0.3;\n    minThickness 0.1;\n}}\nmeshQualityControls\n{{\n    maxNonOrtho 65;\n    maxBoundarySkewness 20;\n    maxInternalSkewness 4;\n    maxConcave 80;\n    minVol 1e-13;\n    minTetQuality 1e-15;\n    minArea -1;\n    minTwist 0.02;\n    minDeterminant 0.001;\n    minFaceWeight 0.05;\n    minVolRatio 0.01;\n    minTriangleTwist -1;\n    nSmoothScale 4;\n    errorReduction 0.75;\n}}\nmergeTolerance 1e-6;\n",
            loc = vec3(inside),
        ),
    ))?;

    let end = spec.end_time_s();
    // One `<patch>_forces` function object per blade patch (as Case Setup writes), so each
    // rotor's thrust is the sum over its own blades only.
    let forces: String = spec
        .rotors
        .iter()
        .flat_map(|r| {
            r.blade_patches().into_iter().map(move |p| {
                format!(
                    "    {p}_forces\n    {{\n        type forces;\n        libs (\"libforces.so\");\n        patches ({p});\n        rho rhoInf;\n        rhoInf {rho};\n        CofR {c};\n        writeControl timeStep;\n        writeInterval 1;\n    }}\n",
                    rho = spec.density_kg_m3,
                    c = vec3(r.centre_m),
                )
            })
        })
        .collect();
    // ADV-24: a duct also writes the area-averaged p and U on the inlet and the outlet, the
    // `surfaceAverage_<patch>` outputs the pressure rise is read from.
    let averages: String = if spec.duct_iterations.is_some() {
        ["inlet", "outlet"]
            .iter()
            .map(|p| {
                format!(
                    "    surfaceAverage_{p}\n    {{\n        type surfaceFieldValue;\n        libs (\"libfieldFunctionObjects.so\");\n        writeFields no;\n        log no;\n        regionType patch;\n        name {p};\n        operation areaAverage;\n        fields (p U);\n        writeControl timeStep;\n        writeInterval 1;\n    }}\n"
                )
            })
            .collect()
    } else {
        String::new()
    };
    let control = match spec.duct_iterations {
        Some(n) => format!(
            "application     simpleFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {n};\ndeltaT          1;\nwriteControl    timeStep;\nwriteInterval   {n};\npurgeWrite      2;\nwriteFormat     ascii;\ntimeFormat      general;\nrunTimeModifiable false;\nfunctions\n{{\n{forces}{averages}}}\n"
        ),
        None => format!(
            "application     pimpleFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {end:e};\ndeltaT          1e-5;\nwriteControl    adjustableRunTime;\nwriteInterval   {end:e};\nadjustTimeStep  yes;\nmaxCo           {co};\nmaxDeltaT       1e-3;\npurgeWrite      2;\nwriteFormat     ascii;\ntimeFormat      general;\nrunTimeModifiable false;\nfunctions\n{{\n{forces}{averages}}}\n",
            co = spec.max_courant
        ),
    };
    one(write(dir, "system/controlDict", "dictionary", &control))?;
    let steady = spec.duct_iterations.is_some();
    one(write(
        dir,
        "system/fvSchemes",
        "dictionary",
        &format!(
            // not-ui-text: OpenFOAM fvSchemes text
            "ddtSchemes {{ default {}; }}\ngradSchemes {{ default Gauss linear; }}\ndivSchemes\n{{\n    default none;\n    div(phi,U) bounded Gauss linearUpwind grad(U);\n    div(phi,k) bounded Gauss upwind;\n    div(phi,epsilon) bounded Gauss upwind;\n    div((nuEff*dev2(T(grad(U))))) Gauss linear;\n}}\nlaplacianSchemes {{ default Gauss linear corrected; }}\ninterpolationSchemes {{ default linear; }}\nsnGradSchemes {{ default corrected; }}\nwallDist {{ method meshWave; }}\n",
            // not-ui-text: OpenFOAM fvSchemes text
            if steady { "steadyState" } else { "Euler" }
        ),
    ))?;
    one(write(
        dir,
        "system/fvSolution",
        "dictionary",
        if steady {
            "solvers\n{\n    p { solver GAMG; smoother GaussSeidel; tolerance 1e-7; relTol 0.1; }\n    \"(U|k|epsilon)\" { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-8; relTol 0.1; }\n}\nSIMPLE { nNonOrthogonalCorrectors 1; consistent yes; }\nrelaxationFactors { equations { U 0.9; \".*\" 0.9; } }\n"
        } else {
            "solvers\n{\n    p { solver GAMG; smoother GaussSeidel; tolerance 1e-7; relTol 0.01; }\n    pFinal { $p; relTol 0; }\n    \"(U|k|epsilon)\" { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-8; relTol 0.01; }\n    \"(U|k|epsilon)Final\" { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-8; relTol 0; }\n}\nPIMPLE { nOuterCorrectors 1; nCorrectors 2; nNonOrthogonalCorrectors 1; pRefCell 0; pRefValue 0; }\nrelaxationFactors { equations { \".*\" 1; } }\n"
        },
    ))?;
    one(write(
        dir,
        "constant/transportProperties",
        "dictionary",
        "transportModel Newtonian;\nnu 1.5e-5;\n",
    ))?;
    for name in ["momentumTransport", "turbulenceProperties"] {
        one(write(
            dir,
            &format!("constant/{name}"),
            "dictionary",
            "simulationType RAS;\nRAS { model kEpsilon; turbulence on; printCoeffs on; }\n",
        ))?;
    }
    let u = spec.inflow_m_s;
    let blade_bc = |bc: &str| -> String {
        patches
            .iter()
            .map(|p| format!("    {p} {bc}\n"))
            .collect::<String>()
    };
    let field = |name: &str,
                 class: &str,
                 dims: &str,
                 internal: &str,
                 inlet: &str,
                 outlet: &str,
                 wall: &str,
                 sides: &str| {
        one(write(
            dir,
            &format!("0/{name}"),
            class,
            &format!(
                "dimensions      {dims};\ninternalField   uniform {internal};\nboundaryField\n{{\n    inlet {inlet}\n    outlet {outlet}\n    sides {sides}\n{walls}}}\n",
                walls = blade_bc(wall)
            ),
        ))
    };
    let duct = spec.duct_iterations.is_some();
    field(
        "U",
        "volVectorField",
        "[0 1 -1 0 0 0 0]",
        &format!("({u} 0 0)"),
        &format!("{{ type fixedValue; value uniform ({u} 0 0); }}"),
        "{ type inletOutlet; inletValue uniform (0 0 0); value uniform (0 0 0); }",
        "{ type noSlip; }",
        if duct {
            "{ type noSlip; }"
        } else {
            "{ type slip; }"
        },
    )?;
    field(
        "p",
        "volScalarField",
        "[0 2 -2 0 0 0 0]",
        "0",
        "{ type zeroGradient; }",
        "{ type fixedValue; value uniform 0; }",
        "{ type zeroGradient; }",
        "{ type zeroGradient; }",
    )?;
    field(
        "k",
        "volScalarField",
        "[0 2 -2 0 0 0 0]",
        "0.1",
        "{ type fixedValue; value uniform 0.1; }",
        "{ type inletOutlet; inletValue uniform 0.1; value uniform 0.1; }",
        "{ type kqRWallFunction; value uniform 0.1; }",
        if duct {
            "{ type kqRWallFunction; value uniform 0.1; }"
        } else {
            "{ type zeroGradient; }"
        },
    )?;
    field(
        "epsilon",
        "volScalarField",
        "[0 2 -3 0 0 0 0]",
        "1",
        "{ type fixedValue; value uniform 1; }",
        "{ type inletOutlet; inletValue uniform 1; value uniform 1; }",
        "{ type epsilonWallFunction; value uniform 1; }",
        if duct {
            "{ type epsilonWallFunction; value uniform 1; }"
        } else {
            "{ type zeroGradient; }"
        },
    )?;
    field(
        "nut",
        "volScalarField",
        "[0 2 -1 0 0 0 0]",
        "0",
        "{ type calculated; value uniform 0; }",
        "{ type calculated; value uniform 0; }",
        "{ type nutkWallFunction; value uniform 0; }",
        if duct {
            "{ type nutkWallFunction; value uniform 0; }"
        } else {
            "{ type calculated; value uniform 0; }"
        },
    )?;
    Ok(())
}

/// One rotor's result: its own forces, from its own blades only.
#[derive(Clone, Debug, PartialEq)]
pub struct RotorReport {
    pub name: String,
    pub rpm: f64,
    /// Revolutions this rotor made in the run (rate x time).
    pub revolutions: f64,
    pub performance: RotorPerformance,
}

/// The time of the last row of a rotor's first blade's forces file, s.
fn last_time(case_dir: &Path, rotor: &RotorSpec) -> Result<f64, String> {
    let patch = rotor.blade_patches().into_iter().next().unwrap_or_default();
    let files = post_processing::forces_reader::patch_forces_source_files(case_dir, &patch);
    let text = files
        .first()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .ok_or_else(|| {
            ui_text::tr!("meshing.multi_rotor.the_forces_output_is_empty_run").to_string()
        })?;
    text.lines()
        .rev()
        .find(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .and_then(|l| l.split_whitespace().next())
        .and_then(|t| t.parse().ok())
        .ok_or_else(|| {
            ui_text::tr!("meshing.multi_rotor.the_forces_output_has_no_rows").to_string()
        })
}

/// ADV-21: every rotor's thrust, torque, power and coefficients from the run in `case_dir`,
/// each from its own blades' forces, with the revolutions it made.
pub fn case_report(case_dir: &Path, spec: &MultiRotorSpec) -> Result<Vec<RotorReport>, String> {
    spec.rotors
        .iter()
        .map(|r| {
            let setup = RotorSetup {
                radius_m: r.radius_m,
                omega_rad_s: r.rpm * std::f64::consts::TAU / 60.0,
                axis: THRUST_AXIS,
                axial_speed_m_s: spec.inflow_m_s,
                density_kg_m3: spec.density_kg_m3,
            };
            let performance = case_performance(case_dir, &r.blade_patches(), r.centre_m, &setup)?;
            let time = last_time(case_dir, r)?;
            Ok(RotorReport {
                name: r.name.clone(),
                rpm: r.rpm,
                revolutions: r.rpm.abs() / 60.0 * time,
                performance,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(label: &str) -> std::path::PathBuf {
        let d =
            std::env::temp_dir().join(format!("orion-multi-rotor-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn adv_21_default_case_is_valid_and_times_the_run_by_the_slowest_rotor() {
        let spec = MultiRotorSpec::default();
        assert!(spec.problems().is_empty(), "{:?}", spec.problems());
        assert_eq!(spec.slowest_rpm(), 1200.0);
        // One revolution of the 1200 rpm rotor is 0.05 s.
        assert!((spec.end_time_s() - 0.05).abs() < 1e-12);
    }

    #[test]
    fn adv_21_case_has_one_mrf_zone_per_rotor_with_its_own_signed_rate() {
        let dir = tmp("files");
        write_multi_rotor(&dir, &MultiRotorSpec::default()).unwrap();
        let mrf = std::fs::read_to_string(dir.join("constant/MRFProperties")).unwrap();
        assert!(mrf.contains("MRF1") && mrf.contains("MRF2") && !mrf.contains("MRF3"));
        let omega: Vec<f64> = mrf
            .lines()
            .filter_map(|l| l.trim().strip_prefix("omega"))
            .map(|v| v.trim().trim_end_matches(';').parse().unwrap())
            .collect();
        assert_eq!(omega.len(), 2);
        assert!((omega[0] - 1200.0 * std::f64::consts::TAU / 60.0).abs() < 1e-9);
        assert!((omega[1] + 1800.0 * std::f64::consts::TAU / 60.0).abs() < 1e-9);
        let topo = std::fs::read_to_string(dir.join("system/topoSetDict")).unwrap();
        assert!(topo.contains("cellZoneSet") && topo.contains("rotorA") && topo.contains("rotorB"));
        // One forces function object per rotor, over that rotor's own blades.
        let control = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        for p in [
            "rotorA_blade1",
            "rotorA_blade2",
            "rotorB_blade1",
            "rotorB_blade2",
        ] {
            assert!(control.contains(&format!("{p}_forces")), "{p}");
            assert!(control.contains(&format!("patches ({p});")), "{p}");
        }
        let stl = std::fs::read_to_string(dir.join("constant/triSurface/blades.stl")).unwrap();
        for k in [
            "rotorA_blade1",
            "rotorA_blade2",
            "rotorB_blade1",
            "rotorB_blade2",
        ] {
            assert!(stl.contains(&format!("solid {k}\n")), "{k}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Normal of a blade's face `n = +thickness` side minus ... the blade's chord direction:
    /// from its vertices, the largest extent that is not radial.
    fn blade_vertices(stl: &str, name: &str) -> Vec<[f64; 3]> {
        let mut inside = false;
        let mut v = Vec::new();
        for l in stl.lines() {
            let t = l.trim();
            if let Some(n) = t.strip_prefix("solid ") {
                inside = n == name;
            } else if inside {
                if let Some(rest) = t.strip_prefix("vertex ") {
                    let p: Vec<f64> = rest
                        .split_whitespace()
                        .map(|x| x.parse().unwrap())
                        .collect();
                    v.push([p[0], p[1], p[2]]);
                }
            }
        }
        v
    }

    /// The pitch of a blade is measured from its vertices: the chord line (the c = -0.15 R to
    /// +0.15 R edge) makes the given angle with the rotor plane (x = const), and a rotor
    /// turning the other way is pitched the other way.
    #[test]
    fn adv_21_blades_are_pitched_and_mirrored_for_the_opposite_direction() {
        let spec = MultiRotorSpec::default();
        let measure = |r: &RotorSpec| {
            let v = blade_vertices(&blades_stl(r), &format!("rotor{}_blade1", r.name));
            // Blade 1 lies along +y; its chord edges (0.3 R long) join two vertices of the
            // same y, and the edge's x part against its length gives the pitch.
            let chord = 0.3 * r.radius_m;
            let mut best = (0.0, [0.0; 3]);
            for a in &v {
                for b in &v {
                    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                    if d[1].abs() < 1e-6 && (len - chord).abs() < 1e-6 && d[2] < 0.0 {
                        best = (len, d);
                    }
                }
            }
            assert!(best.0 > 0.0, "no chord edge found");
            // The chord direction's angle out of the rotor plane (the y-z plane): the x part.
            (best.1[0] / best.0).asin().to_degrees()
        };
        let a = measure(&spec.rotors[0]);
        let b = measure(&spec.rotors[1]);
        // The chord runs along the positive turn's blade motion (-z for blade 1): a positive
        // rotor's chord rises toward -x per -z (here -10 degrees out of the plane), the
        // opposite-way rotor's the mirror (+10).
        assert!((a + 10.0).abs() < 0.01, "A pitch {a}");
        assert!((b - 10.0).abs() < 0.01, "B pitch {b}");
    }

    #[test]
    fn adv_21_overlapping_or_unnamed_rotors_are_refused_with_the_fix() {
        let mut spec = MultiRotorSpec::default();
        spec.rotors[1].centre_m = [0.0, -0.2, 0.0];
        assert!(spec.problems().iter().any(|p| p.contains("overlap")));
        let mut spec = MultiRotorSpec::default();
        spec.rotors[1].name = "A".into();
        assert!(spec.problems().iter().any(|p| p.contains("both called A")));
        let mut spec = MultiRotorSpec::default();
        spec.rotors[0].rpm = 0.0;
        assert!(spec.problems().iter().any(|p| p.contains("rotation rate")));
        let dir = tmp("refused");
        assert!(write_multi_rotor(&dir, &spec).is_err());
        assert!(!dir.exists(), "nothing is written on invalid input");
    }
}
