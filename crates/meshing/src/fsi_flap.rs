//! ADV-28: two-way fluid-structure interaction through preCICE, on the flexible-flap reference
//! case.
//!
//! The case is the perpendicular flap that the preCICE project uses to compare its coupled
//! solvers (preCICE tutorials, release v202404.0, `perpendicular-flap`): a 2D channel 6 m long and
//! 4 m tall with a 10 m/s inflow (fluid density 1 kg/m3, kinematic viscosity 1 m2/s, laminar), and
//! an elastic flap 1 m tall and 0.1 m thick fixed to the floor in the middle (Young's modulus
//! 4e6 Pa, Poisson ratio 0.3, density 3000 kg/m3). The flow bends the flap, which springs back
//! and swings, and the swing decays.
//!
//! ORION writes three things into the case folder:
//!
//! - `precice-config.xml`: the coupling (forces from the fluid to the solid, displacements back,
//!   implicit parallel coupling with IQN-ILS acceleration, a 0.01 s time window, a watch point at
//!   the flap tip);
//! - `fluid/`: an OpenFOAM `pimpleFoam` case on a moving mesh (`displacementLaplacian`) whose
//!   flap patch is coupled by the OpenFOAM-preCICE adapter (`preciceAdapterFunctionObject`);
//! - `solid/`: a CalculiX model of the flap (8-node incompatible-mode bricks, linear elastic,
//!   direct time integration) coupled by the CalculiX-preCICE adapter (`ccx_preCICE`).
//!
//! Run `blockMesh` then `pimpleFoam` in `fluid/` and, at the same time, `ccx_preCICE -i flap
//! -precice-participant Solid` in `solid/`. `--report` reads the watch point
//! (`solid/precice-Solid-watchpoint-Flap-Tip.log`) and compares the flap tip's first, largest
//! swing with the reference.
//!
//! The reference is the preCICE project's published result of the same case with the
//! fourth-order deal.II solid solver and OpenFOAM (`reference-results/watchpoints`, file
//! `openfoam-dealii-v2404.log`): the tip's first peak displacement is 0.19912 m at 0.75 s. A
//! different structural solver (CalculiX, linear bricks) makes the check a real one.

use crate::case_io::write;
use std::path::Path;

/// The reference first-peak tip displacement (m) and its time (s): preCICE tutorials v202404.0,
/// perpendicular flap, OpenFOAM with deal.II.
pub const REFERENCE_PEAK_M: f64 = 0.19912;
pub const REFERENCE_PEAK_TIME_S: f64 = 0.75;
/// ADV-28.1: the tip displacement must agree with the reference within this percentage.
pub const TOLERANCE_PERCENT: f64 = 5.0;
/// The watch-point file the solid participant writes.
pub const WATCHPOINT_FILE: &str = "solid/precice-Solid-watchpoint-Flap-Tip.log";

/// The flexible-flap case (SI units).
#[derive(Clone, Debug, PartialEq)]
pub struct FlapSpec {
    pub inflow_m_s: f64,
    pub fluid_density_kg_m3: f64,
    pub fluid_viscosity_m2_s: f64,
    pub flap_height_m: f64,
    pub flap_thickness_m: f64,
    pub youngs_modulus_pa: f64,
    pub poisson_ratio: f64,
    pub solid_density_kg_m3: f64,
    /// Coupling time window, s.
    pub time_window_s: f64,
    pub end_time_s: f64,
    /// Solid elements across the thickness and up the height.
    pub solid_cells: (u32, u32),
}

impl Default for FlapSpec {
    fn default() -> Self {
        FlapSpec {
            inflow_m_s: 10.0,
            fluid_density_kg_m3: 1.0,
            fluid_viscosity_m2_s: 1.0,
            flap_height_m: 1.0,
            flap_thickness_m: 0.1,
            youngs_modulus_pa: 4e6,
            poisson_ratio: 0.3,
            solid_density_kg_m3: 3000.0,
            time_window_s: 0.01,
            end_time_s: 5.0,
            solid_cells: (2, 122),
        }
    }
}

/// The channel: half-length and height, m.
const HALF_LENGTH: f64 = 3.0;
const HEIGHT: f64 = 4.0;

impl FlapSpec {
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let positive = [
            self.inflow_m_s,
            self.fluid_density_kg_m3,
            self.fluid_viscosity_m2_s,
            self.flap_height_m,
            self.flap_thickness_m,
            self.youngs_modulus_pa,
            self.solid_density_kg_m3,
            self.time_window_s,
            self.end_time_s,
        ];
        if !positive.iter().all(|v| v.is_finite() && *v > 0.0) {
            out.push(
                "Speeds, densities, sizes, stiffness and times must be positive. Enter SI values \
                 such as 10 m/s and 4e6 Pa."
                    .into(),
            );
        }
        if !(self.poisson_ratio > 0.0 && self.poisson_ratio < 0.5) {
            out.push("The Poisson ratio must be between 0 and 0.5. Enter 0.3.".into());
        }
        if !(self.flap_height_m < 0.75 * HEIGHT && self.flap_thickness_m < 0.5 * HALF_LENGTH) {
            out.push(
                "The flap must be shorter than 3 m and thinner than 1.5 m to fit the 6 m by 4 m \
                 channel. Enter 1 m and 0.1 m."
                    .into(),
            );
        }
        if self.time_window_s * 10.0 > self.end_time_s {
            out.push("The run must hold at least 10 time windows. Enter 0.01 s and 5 s.".into());
        }
        if self.solid_cells.0 < 1 || self.solid_cells.1 < 10 {
            out.push(
                "Use at least 1 solid element across and 10 up the flap. Enter 2 and 122.".into(),
            );
        }
        out
    }
}

fn precice_config(spec: &FlapSpec) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" ?>
<!-- ORION: flexible-flap fluid-structure interaction -->
<precice-configuration>
  <log>
    <sink filter="%Severity% > debug and %Rank% = 0" format="---[precice] %ColorizedSeverity% %Message%" enabled="true" />
  </log>
  <data:vector name="Force" />
  <data:vector name="Displacement" />
  <mesh name="Fluid-Mesh" dimensions="2">
    <use-data name="Force" />
    <use-data name="Displacement" />
  </mesh>
  <mesh name="Solid-Mesh" dimensions="2">
    <use-data name="Displacement" />
    <use-data name="Force" />
  </mesh>
  <participant name="Fluid">
    <provide-mesh name="Fluid-Mesh" />
    <receive-mesh name="Solid-Mesh" from="Solid" />
    <write-data name="Force" mesh="Fluid-Mesh" />
    <read-data name="Displacement" mesh="Fluid-Mesh" />
    <mapping:rbf direction="write" from="Fluid-Mesh" to="Solid-Mesh" constraint="conservative">
      <basis-function:compact-polynomial-c6 support-radius="{r}" />
    </mapping:rbf>
    <mapping:rbf direction="read" from="Solid-Mesh" to="Fluid-Mesh" constraint="consistent">
      <basis-function:compact-polynomial-c6 support-radius="{r}" />
    </mapping:rbf>
  </participant>
  <participant name="Solid">
    <provide-mesh name="Solid-Mesh" />
    <write-data name="Displacement" mesh="Solid-Mesh" />
    <read-data name="Force" mesh="Solid-Mesh" />
    <watch-point mesh="Solid-Mesh" name="Flap-Tip" coordinate="0.0;{h}" />
  </participant>
  <m2n:sockets acceptor="Fluid" connector="Solid" exchange-directory=".." />
  <coupling-scheme:parallel-implicit>
    <time-window-size value="{dt}" />
    <max-time value="{end}" />
    <participants first="Fluid" second="Solid" />
    <exchange data="Force" mesh="Solid-Mesh" from="Fluid" to="Solid" />
    <exchange data="Displacement" mesh="Solid-Mesh" from="Solid" to="Fluid" />
    <max-iterations value="50" />
    <relative-convergence-measure limit="5e-3" data="Displacement" mesh="Solid-Mesh" />
    <relative-convergence-measure limit="5e-3" data="Force" mesh="Solid-Mesh" />
    <acceleration:IQN-ILS>
      <data name="Displacement" mesh="Solid-Mesh" />
      <data name="Force" mesh="Solid-Mesh" />
      <preconditioner type="residual-sum" />
      <filter type="QR2" limit="1e-2" />
      <initial-relaxation value="0.5" />
      <max-used-iterations value="100" />
      <time-windows-reused value="15" />
    </acceleration:IQN-ILS>
  </coupling-scheme:parallel-implicit>
</precice-configuration>
"#,
        r = spec.flap_height_m,
        h = spec.flap_height_m,
        dt = spec.time_window_s,
        end = spec.end_time_s,
    )
}

fn fluid_block_mesh(spec: &FlapSpec) -> String {
    let (x0, x1, x2, x3) = (
        -HALF_LENGTH,
        -0.5 * spec.flap_thickness_m,
        0.5 * spec.flap_thickness_m,
        HALF_LENGTH,
    );
    let (y0, y1, y2) = (0.0, spec.flap_height_m, HEIGHT);
    let mut v = String::new();
    for z in [0.0, 1.0] {
        for y in [y0, y1, y2] {
            for x in [x0, x1, x2, x3] {
                v.push_str(&format!("    ({x} {y} {z})\n"));
            }
        }
    }
    // Vertices: index = 12 z + 4 row + column.
    let hex = |a: usize, b: usize, c: usize, d: usize| {
        format!(
            "{a} {b} {c} {d} {} {} {} {}",
            a + 12,
            b + 12,
            c + 12,
            d + 12
        )
    };
    let quad = |a: usize, b: usize| format!("({a} {b} {} {})", b + 12, a + 12);
    let blocks = [
        (hex(0, 1, 5, 4), "30 15 1", "0.5 1 1"),
        (hex(2, 3, 7, 6), "30 15 1", "2 1 1"),
        (hex(4, 5, 9, 8), "30 30 1", "0.5 2 1"),
        (hex(5, 6, 10, 9), "3 30 1", "1 2 1"),
        (hex(6, 7, 11, 10), "30 30 1", "2 2 1"),
    ];
    let mut b = String::new();
    let mut sides = String::new();
    for (h, n, g) in blocks {
        b.push_str(&format!("    hex ({h}) ({n}) simpleGrading ({g})\n"));
        let ids: Vec<usize> = h.split_whitespace().map(|s| s.parse().unwrap()).collect();
        sides.push_str(&format!(
            "({} {} {} {}) ({} {} {} {}) ",
            ids[0], ids[1], ids[2], ids[3], ids[4], ids[5], ids[6], ids[7]
        ));
    }
    format!(
        "scale 1;\nvertices\n(\n{v});\nblocks\n(\n{b});\nboundary\n(\n    inlet {{ type patch; faces ({} {}); }}\n    outlet {{ type patch; faces ({} {}); }}\n    flap {{ type wall; faces ({} {} {}); }}\n    upperWall {{ type wall; faces ({} {} {}); }}\n    lowerWall {{ type wall; faces ({} {}); }}\n    frontAndBack {{ type empty; faces ({sides}); }}\n);\n",
        quad(0, 4),
        quad(4, 8),
        quad(3, 7),
        quad(7, 11),
        quad(1, 5),
        quad(5, 6),
        quad(6, 2),
        quad(8, 9),
        quad(9, 10),
        quad(10, 11),
        quad(0, 1),
        quad(2, 3),
    )
}

/// The CalculiX mesh: nodes, C3D8I elements and the node sets `Nfix1` (the clamped base) and
/// `Nsurface` (the faces wetted by the fluid).
pub fn solid_mesh(spec: &FlapSpec) -> (String, String, String) {
    let (nx, ny) = (spec.solid_cells.0 as usize, spec.solid_cells.1 as usize);
    let t = spec.flap_thickness_m;
    let h = spec.flap_height_m;
    let id = |i: usize, j: usize, k: usize| 1 + i + (nx + 1) * (j + (ny + 1) * k);
    let mut nodes = String::from("*NODE, NSET=Nall\n");
    let mut fix = String::from("*NSET,NSET=Nfix1\n");
    let mut wet = String::from("*NSET,NSET=Nsurface\n");
    for k in 0..2 {
        for j in 0..=ny {
            for i in 0..=nx {
                let x = -0.5 * t + t * i as f64 / nx as f64;
                let y = h * j as f64 / ny as f64;
                let n = id(i, j, k);
                nodes.push_str(&format!("{n}, {x:.12e}, {y:.12e}, {:.12e}\n", k as f64));
                if j == 0 {
                    fix.push_str(&format!("{n},\n"));
                } else if i == 0 || i == nx || j == ny {
                    wet.push_str(&format!("{n},\n"));
                }
            }
        }
    }
    nodes.push_str("*ELEMENT, TYPE=C3D8I, ELSET=Eall\n");
    let mut e = 1;
    for j in 0..ny {
        for i in 0..nx {
            // Bottom face (k = 0) counter-clockwise seen from +z, then the top face.
            let c = [
                id(i, j, 0),
                id(i + 1, j, 0),
                id(i + 1, j + 1, 0),
                id(i, j + 1, 0),
                id(i, j, 1),
                id(i + 1, j, 1),
                id(i + 1, j + 1, 1),
                id(i, j + 1, 1),
            ];
            nodes.push_str(&format!(
                "{e}, {}, {}, {}, {}, {}, {}, {}, {}\n",
                c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]
            ));
            e += 1;
        }
    }
    (nodes, fix, wet)
}

fn put(dir: &Path, rel: &str, body: &str) -> Result<(), Vec<String>> {
    let path = dir.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            vec![format!(
                "Could not create the folder for {rel} ({}). Choose a folder you can write to.",
                e.kind()
            )]
        })?;
    }
    std::fs::write(&path, body).map_err(|e| {
        vec![format!(
            "Could not write {rel} ({}). Choose a folder you can write to.",
            e.kind()
        )]
    })
}

/// Writes the coupled case into `dir`; nothing is written on invalid input.
pub fn write_flap_case(dir: &Path, spec: &FlapSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    put(dir, "precice-config.xml", &precice_config(spec))?;
    let f = dir.join("fluid");
    one(write(
        &f,
        "system/blockMeshDict",
        "dictionary",
        &fluid_block_mesh(spec),
    ))?;
    one(write(
        &f,
        "system/controlDict",
        "dictionary",
        &format!(
            "application     pimpleFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {end};\ndeltaT          {dt};\nwriteControl    adjustableRunTime;\nwriteInterval   {wi};\npurgeWrite      0;\nwriteFormat     ascii;\nwritePrecision  8;\ntimeFormat      general;\ntimePrecision   8;\n\
             functions\n{{\n    preCICE_Adapter\n    {{\n        type preciceAdapterFunctionObject;\n        libs (\"libpreciceAdapterFunctionObject.so\");\n    }}\n}}\n",
            end = spec.end_time_s,
            dt = spec.time_window_s,
            wi = 10.0 * spec.time_window_s,
        ),
    ))?;
    one(write(
        &f,
        "system/preciceDict",
        "dictionary",
        &format!(
            "preciceConfig \"../precice-config.xml\";\nparticipant Fluid;\nmodules (FSI);\ninterfaces\n{{\n    Interface1\n    {{\n        mesh Fluid-Mesh;\n        patches (flap);\n        locations faceCenters;\n        readData (Displacement);\n        writeData (Force);\n    }}\n}}\nFSI\n{{\n    rho rho [1 -3 0 0 0 0 0] {};\n}}\n",
            spec.fluid_density_kg_m3
        ),
    ))?;
    one(write(
        &f,
        "system/fvSchemes",
        "dictionary",
        "ddtSchemes { default Euler; }\ngradSchemes { default Gauss linear; }\ndivSchemes\n{\n    default none;\n    div(phi,U) bounded Gauss upwind;\n    div((nuEff*dev2(T(grad(U))))) Gauss linear;\n}\nlaplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\n",
    ))?;
    one(write(
        &f,
        "system/fvSolution",
        "dictionary",
        "solvers\n{\n    p { solver PCG; preconditioner DIC; tolerance 1e-8; relTol 1e-3; }\n    pFinal { $p; relTol 0; }\n    pcorr { $p; }\n    pcorrFinal { $pcorr; relTol 0; }\n    Phi { $p; }\n    \"(U|cellDisplacement)\" { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-6; relTol 1e-4; minIter 2; }\n    \"(U|cellDisplacement)Final\" { $U; relTol 0; }\n}\nPIMPLE\n{\n    nCorrectors 4;\n    nNonOrthogonalCorrectors 1;\n    consistent true;\n    correctPhi true;\n    momentumPredictor true;\n    nOuterCorrectors 1;\n}\npotentialFlow { nNonOrthogonalCorrectors 10; }\n",
    ))?;
    one(write(
        &f,
        "constant/dynamicMeshDict",
        "dictionary",
        "dynamicFvMesh dynamicMotionSolverFvMesh;\nmotionSolverLibs (fvMotionSolvers);\nsolver displacementLaplacian;\ndisplacementLaplacianCoeffs { diffusivity quadratic inverseDistance (flap); }\n",
    ))?;
    one(write(
        &f,
        "constant/transportProperties",
        "dictionary",
        &format!(
            "transportModel Newtonian;\nnu [0 2 -1 0 0 0 0] {};\n",
            spec.fluid_viscosity_m2_s
        ),
    ))?;
    for name in ["momentumTransport", "turbulenceProperties"] {
        one(write(
            &f,
            &format!("constant/{name}"),
            "dictionary",
            "simulationType laminar;\n",
        ))?;
    }
    let field = |dims: &str, internal: &str, patches: [&str; 5]| {
        format!(
            "dimensions {dims};\ninternalField uniform {internal};\nboundaryField\n{{\n    inlet {{ {} }}\n    outlet {{ {} }}\n    flap {{ {} }}\n    upperWall {{ {} }}\n    lowerWall {{ {} }}\n    frontAndBack {{ type empty; }}\n}}\n",
            patches[0], patches[1], patches[2], patches[3], patches[4]
        )
    };
    let u = format!("({} 0 0)", spec.inflow_m_s);
    one(write(
        &f,
        "0/U",
        "volVectorField",
        &field(
            "[0 1 -1 0 0 0 0]",
            &u,
            [
                &format!("type fixedValue; value uniform {u};"),
                "type zeroGradient;",
                "type movingWallVelocity; value uniform (0 0 0);",
                "type noSlip;",
                "type noSlip;",
            ],
        ),
    ))?;
    one(write(
        &f,
        "0/p",
        "volScalarField",
        &field(
            "[0 2 -2 0 0 0 0]",
            "0",
            [
                "type zeroGradient;",
                "type fixedValue; value uniform 0;",
                "type zeroGradient;",
                "type zeroGradient;",
                "type zeroGradient;",
            ],
        ),
    ))?;
    one(write(
        &f,
        "0/pointDisplacement",
        "pointVectorField",
        &field(
            "[0 1 0 0 0 0 0]",
            "(0 0 0)",
            [
                "type fixedValue; value uniform (0 0 0);",
                "type fixedValue; value uniform (0 0 0);",
                "type fixedValue; value uniform (0 0 0);",
                "type slip;",
                "type slip;",
            ],
        ),
    ))?;
    let (mesh, fix, wet) = solid_mesh(spec);
    put(dir, "solid/all.msh", &mesh)?;
    put(dir, "solid/fix1_beam.nam", &fix)?;
    put(dir, "solid/interface_beam.nam", &wet)?;
    put(
        dir,
        "solid/flap.inp",
        &format!(
            "** ORION: flexible flap, CalculiX coupled through preCICE\n*INCLUDE, INPUT=all.msh\n*INCLUDE, INPUT=fix1_beam.nam\n*INCLUDE, INPUT=interface_beam.nam\n*MATERIAL, Name=EL\n*ELASTIC\n {}, {}\n*DENSITY\n {}\n*SOLID SECTION, Elset=Eall, Material=EL\n*STEP, INC=1000000\n*DYNAMIC, ALPHA=0.0, DIRECT\n{}, {}\n*BOUNDARY\nNfix1, 1, 3\n*BOUNDARY\nNall, 3\n*CLOAD\n Nsurface, 1, 0.0\n Nsurface, 2, 0.0\n Nsurface, 3, 0.0\n*NODE FILE\n U\n*EL FILE\n S, E\n*END STEP\n",
            spec.youngs_modulus_pa,
            spec.poisson_ratio,
            spec.solid_density_kg_m3,
            spec.time_window_s,
            spec.end_time_s
        ),
    )?;
    put(
        dir,
        "solid/config.yml",
        "participants:\n    Solid:\n        interfaces:\n        - nodes-mesh: Solid-Mesh\n          patch: surface\n          read-data: [Force]\n          write-data: [Displacement]\nprecice-config-file: ../precice-config.xml\n",
    )?;
    Ok(())
}

/// The flap tip's watch-point history: `(time, x displacement)`.
pub fn parse_watchpoint(text: &str) -> Result<Vec<(f64, f64)>, String> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let header: Vec<&str> = lines
        .next()
        .ok_or("The watch-point file is empty. Run both participants to the end.")?
        .split_whitespace()
        .collect();
    let col = header.iter().position(|h| *h == "Displacement0").ok_or(
        "The watch-point file has no Displacement0 column. Use the precice-config.xml ORION wrote.",
    )?;
    let tcol = header.iter().position(|h| *h == "Time").unwrap_or(0);
    let mut out = Vec::new();
    for l in lines {
        let v: Vec<f64> = l
            .split_whitespace()
            .filter_map(|s| s.parse().ok())
            .collect();
        if v.len() == header.len() {
            out.push((v[tcol], v[col]));
        }
    }
    if out.len() < 3 {
        return Err(
            "The watch-point file holds fewer than 3 time windows. Run both participants longer."
                .into(),
        );
    }
    Ok(out)
}

/// The report: the first peak of the tip's x displacement against the reference.
#[derive(Clone, Debug, PartialEq)]
pub struct FlapResult {
    pub peak_m: f64,
    pub peak_time_s: f64,
    pub end_time_s: f64,
    pub windows: usize,
}

impl FlapResult {
    pub fn error_percent(&self) -> f64 {
        100.0 * (self.peak_m / REFERENCE_PEAK_M - 1.0)
    }

    pub fn passes(&self) -> bool {
        self.error_percent().abs() <= TOLERANCE_PERCENT
    }
}

/// The first local maximum of the history (the flow's first push on the flap).
pub fn first_peak(history: &[(f64, f64)]) -> Option<(f64, f64)> {
    history
        .windows(3)
        .find(|w| w[1].1 > w[0].1 && w[1].1 >= w[2].1 && w[1].1 > 0.0)
        .map(|w| w[1])
}

pub fn flap_report(dir: &Path) -> Result<FlapResult, String> {
    let text = std::fs::read_to_string(dir.join(WATCHPOINT_FILE)).map_err(|e| {
        format!(
            "Could not read {WATCHPOINT_FILE} ({}). Run pimpleFoam in fluid/ and ccx_preCICE in solid/ first.",
            e.kind()
        )
    })?;
    let h = parse_watchpoint(&text)?;
    let (t, d) = first_peak(&h).ok_or(
        "The flap tip has not reached its first peak yet. Run both participants to at least 1.5 s.",
    )?;
    Ok(FlapResult {
        peak_m: d,
        peak_time_s: t,
        end_time_s: h[h.len() - 1].0,
        windows: h.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_28_case_files_are_written() {
        let dir = std::env::temp_dir().join(format!("orion-flap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write_flap_case(&dir, &FlapSpec::default()).unwrap();
        for f in [
            "precice-config.xml",
            "fluid/system/blockMeshDict",
            "fluid/system/preciceDict",
            "fluid/constant/dynamicMeshDict",
            "fluid/0/pointDisplacement",
            "solid/flap.inp",
            "solid/all.msh",
            "solid/config.yml",
        ] {
            assert!(dir.join(f).exists(), "{f}");
        }
        let xml = std::fs::read_to_string(dir.join("precice-config.xml")).unwrap();
        assert!(xml.contains("watch-point") && xml.contains("parallel-implicit"));
        let (mesh, fix, wet) = solid_mesh(&FlapSpec::default());
        // 3 x 123 nodes a layer, 2 layers; 2 x 122 elements.
        let node_lines = mesh
            .lines()
            .take_while(|l| !l.starts_with("*ELEMENT"))
            .count()
            - 1;
        assert_eq!(node_lines, 2 * 3 * 123);
        assert_eq!(
            mesh.lines()
                .skip_while(|l| !l.starts_with("*ELEMENT"))
                .count()
                - 1,
            2 * 122
        );
        assert_eq!(fix.lines().count() - 1, 2 * 3);
        // Two sides (121 inner rows each) and the top (3), on both layers.
        assert_eq!(wet.lines().count() - 1, 2 * (2 * 121 + 3));
        let bad = FlapSpec {
            poisson_ratio: 0.6,
            ..FlapSpec::default()
        };
        let dir2 = dir.join("bad");
        let e = write_flap_case(&dir2, &bad).unwrap_err();
        assert!(e.iter().any(|p| p.contains("Poisson")), "{e:?}");
        assert!(!dir2.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn adv_28_watchpoint_peak_is_read() {
        let text = "  Time  Coordinate0  Coordinate1  Displacement0  Displacement1  Force0  Force1\n\
                    0.01 0 1 0.001 0 1 1\n0.02 0 1 0.1 0 1 1\n0.03 0 1 0.199 0 1 1\n0.04 0 1 0.15 0 1 1\n0.05 0 1 0.18 0 1 1\n";
        let h = parse_watchpoint(text).unwrap();
        assert_eq!(h.len(), 5);
        assert_eq!(first_peak(&h), Some((0.03, 0.199)));
        assert!(parse_watchpoint("Time a b\n").is_err());
        let r = FlapResult {
            peak_m: 0.19,
            peak_time_s: 0.74,
            end_time_s: 5.0,
            windows: 500,
        };
        assert!(r.passes() && (r.error_percent() + 4.58).abs() < 0.01);
    }
}
