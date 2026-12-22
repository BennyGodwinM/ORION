//! ADV-19: an actuator disk as the lower-cost option for a rotor. The case is an axisymmetric
//! wedge (5 degree sector) of a disk of radius `R` in a uniform stream, solved laminar with
//! `simpleFoam`; the disk is OpenFOAM's `actuationDiskSource` (Froude's one-dimensional disk) set
//! by a thrust coefficient `Ct`.
//!
//! The delivered thrust is read from the solution, not from the source term: a momentum balance
//! over the slab between two planes either side of the disk (the outer boundary is a slip wall, so
//! no axial force acts on it) gives `T = integral (p + u^2) dA` upstream minus the same
//! downstream, per unit density. It is compared with the set value `T = Ct A U^2 / 2`. The mean
//! velocity through the disk is compared with momentum theory, `U (1 - a)` with `Ct = 4 a (1 - a)`.
//!
//! In a wedge the disk area given to the source is the area of the sector, so that the force per
//! volume equals the full disk's.

use crate::case_io::{graded_widths, latest_time, read_field, write};
use crate::transonic_airfoil::{internal_scalars, internal_vectors};
use std::path::Path;

/// The disk case (SI units; the solver is incompressible, so forces are per unit density).
#[derive(Clone, Debug, PartialEq)]
pub struct DiskSpec {
    pub radius_m: f64,
    pub u_inf_m_s: f64,
    pub nu_m2_s: f64,
    /// Thrust coefficient `T / (A U^2 / 2)`, below 1 (the one-dimensional theory's limit).
    pub thrust_coefficient: f64,
    /// Sector angle of the wedge, degrees.
    pub wedge_deg: f64,
    /// Lengths in disk radii.
    pub upstream_radii: f64,
    pub downstream_radii: f64,
    pub outer_radii: f64,
    /// Disk thickness in radii (two cells).
    pub thickness_radii: f64,
    /// Radial cells inside the disk (the outside has twice as many, graded).
    pub radial_cells: u32,
    pub iterations: u32,
    /// Free-stream turbulence intensity (fraction) for a `kOmegaSST` run; `None` is laminar.
    pub turbulence_intensity: Option<f64>,
    /// Cells along the downstream block (graded, 10 times wider at the outlet than at the disk).
    pub downstream_cells: u32,
    /// The outer boundary is a real wall (a wind tunnel's), so it may be close: the side clearance
    /// check is skipped (only the disk must fit inside).
    pub outer_is_wall: bool,
}

impl Default for DiskSpec {
    fn default() -> Self {
        DiskSpec {
            radius_m: 1.0,
            u_inf_m_s: 10.0,
            nu_m2_s: 0.01,
            thrust_coefficient: 0.75,
            wedge_deg: 5.0,
            upstream_radii: 10.0,
            downstream_radii: 20.0,
            outer_radii: 10.0,
            thickness_radii: 0.1,
            radial_cells: 20,
            iterations: 2500,
            turbulence_intensity: None,
            downstream_cells: DOWNSTREAM_CELLS,
            outer_is_wall: false,
        }
    }
}

/// Grading used on the stretched blocks (last cell over first).
const UPSTREAM_EXPANSION: f64 = 0.1;
const DOWNSTREAM_EXPANSION: f64 = 10.0;
const OUTER_EXPANSION: f64 = 8.0;
const UPSTREAM_CELLS: u32 = 60;
const DOWNSTREAM_CELLS: u32 = 80;

impl DiskSpec {
    /// Axial induction factor `a` from `Ct = 4 a (1 - a)`.
    pub fn induction(&self) -> f64 {
        0.5 * (1.0 - (1.0 - self.thrust_coefficient).sqrt())
    }

    /// Power coefficient of the ideal disk, `Cp = Ct (1 - a)`.
    pub fn power_coefficient(&self) -> f64 {
        self.thrust_coefficient * (1.0 - self.induction())
    }

    /// Area of the whole disk, m2.
    pub fn disk_area_m2(&self) -> f64 {
        std::f64::consts::PI * self.radius_m * self.radius_m
    }

    /// Area of the disk's sector in the wedge, m2.
    pub fn sector_area_m2(&self) -> f64 {
        self.disk_area_m2() * self.wedge_deg / 360.0
    }

    /// The set thrust of the whole disk per unit density, `Ct A U^2 / 2`, m4/s2.
    pub fn set_thrust(&self) -> f64 {
        0.5 * self.thrust_coefficient * self.disk_area_m2() * self.u_inf_m_s * self.u_inf_m_s
    }

    /// Momentum theory's velocity through the disk, `U (1 - a)`.
    pub fn disk_velocity_m_s(&self) -> f64 {
        self.u_inf_m_s * (1.0 - self.induction())
    }

    /// Problems with the inputs, each naming the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let pos = |v: f64| v > 0.0 && v.is_finite();
        if ![
            self.radius_m,
            self.u_inf_m_s,
            self.nu_m2_s,
            self.upstream_radii,
            self.downstream_radii,
            self.outer_radii,
            self.thickness_radii,
        ]
        .into_iter()
        .all(pos)
        {
            out.push(
                "Radius, speed, viscosity and domain lengths must be positive. Enter SI values."
                    .into(),
            );
        }
        if !(self.thrust_coefficient > 0.0 && self.thrust_coefficient < 1.0) {
            out.push(
                "The thrust coefficient must be above 0 and below 1: the one-dimensional disk theory has no solution at 1 or more. Enter 0.75 for the reference case."
                    .into(),
            );
        }
        if !(self.wedge_deg > 0.5 && self.wedge_deg <= 10.0) {
            out.push("The wedge angle must be between 0.5 and 10 degrees. Enter 5.".into());
        }
        if let Some(ti) = self.turbulence_intensity {
            if !(ti > 0.0 && ti <= 0.5) {
                out.push("The turbulence intensity must be above 0 and at most 0.5 (50 percent). Enter 0.0023 for 0.23 percent.".into());
            }
        }
        if self.downstream_cells < 20 {
            out.push("Use at least 20 cells along the downstream block.".into());
        }
        if self.radial_cells < 8 || self.iterations < 100 {
            out.push("Use at least 8 radial cells in the disk and 100 iterations.".into());
        }
        let side_ok = if self.outer_is_wall {
            self.outer_radii > 1.2
        } else {
            self.outer_radii >= 4.0
        };
        if self.upstream_radii < 4.0 || !side_ok || self.downstream_radii < 6.0 {
            out.push("Make the domain at least 4 radii upstream and to the side and 6 radii downstream, so the boundaries stay out of the disk's flow.".into());
        }
        out
    }

    fn x_edges(&self) -> [f64; 4] {
        let r = self.radius_m;
        let t = 0.5 * self.thickness_radii * r;
        [-self.upstream_radii * r, -t, t, self.downstream_radii * r]
    }

    /// Cell edges along x over the three blocks (upstream, disk, downstream).
    pub fn x_cell_edges(&self) -> Vec<f64> {
        let e = self.x_edges();
        let mut out = vec![e[0]];
        let blocks = [
            (e[1] - e[0], UPSTREAM_CELLS, UPSTREAM_EXPANSION),
            (e[2] - e[1], 2, 1.0),
            (e[3] - e[2], self.downstream_cells, DOWNSTREAM_EXPANSION),
        ];
        for (len, n, g) in blocks {
            for w in graded_widths(len, n, g) {
                let last = *out.last().unwrap_or(&0.0);
                out.push(last + w);
            }
        }
        out
    }
}

/// The `fvOptions` entry of the disk: a Froude `actuationDiskSource` on the cell zone `disk`.
/// `area_m2` is the area the source spreads its thrust over (the sector's in a wedge), and the
/// incoming velocity is monitored at `monitor` points upstream.
pub fn actuation_disk_entry(
    zone: &str,
    area_m2: f64,
    direction: [f64; 3],
    ct: f64,
    cp: f64,
    monitor: &[[f64; 3]],
) -> String {
    let points: String = monitor
        .iter()
        .map(|p| format!("            ({} {} {})\n", p[0], p[1], p[2]))
        .collect();
    format!(
        "disk\n{{\n    type            actuationDiskSource;\n    variant         Froude;\n    selectionMode   cellZone;\n    cellZone        {zone};\n    diskArea        {area_m2:e};\n    diskDir         ({} {} {});\n    Cp              {cp};\n    Ct              {ct};\n    sink            true;\n    monitorMethod   points;\n    monitorCoeffs\n    {{\n        points\n        (\n{points}        );\n    }}\n}}\n",
        direction[0], direction[1], direction[2]
    )
}

/// Writes the case into `dir`; nothing is written on invalid input. Run `blockMesh`, `simpleFoam`,
/// `postProcess -func writeCellCentres -latestTime` and `postProcess -func writeCellVolumes
/// -latestTime` afterwards.
pub fn write_disk(dir: &Path, spec: &DiskSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    let r = spec.radius_m;
    let half = (0.5 * spec.wedge_deg).to_radians();
    let (c, s) = (half.cos(), half.sin());
    let xs = spec.x_edges();
    let rs = [0.0, r, spec.outer_radii * r];
    // Vertex ids: per x level, the axis vertex, then (lower, upper) per radius level above it.
    let id = |ix: usize, ir: usize, upper: bool| -> usize {
        ix * 5
            + if ir == 0 {
                0
            } else {
                1 + 2 * (ir - 1) + usize::from(upper)
            }
    };
    let mut verts = String::new();
    for x in xs {
        verts.push_str(&format!("    ({x} 0 0)\n"));
        for rr in &rs[1..] {
            verts.push_str(&format!("    ({x} {} {})\n", rr * c, -rr * s));
            verts.push_str(&format!("    ({x} {} {})\n", rr * c, rr * s));
        }
    }
    let nr_in = spec.radial_cells;
    let nr_out = 2 * spec.radial_cells;
    let nx = [UPSTREAM_CELLS, 2, spec.downstream_cells];
    let gx = [UPSTREAM_EXPANSION, 1.0, DOWNSTREAM_EXPANSION];
    let mut blocks = String::new();
    for bx in 0..3 {
        for br in 0..2 {
            let (ny, gy) = if br == 0 {
                (nr_in, 1.0)
            } else {
                (nr_out, OUTER_EXPANSION)
            };
            let zone = if bx == 1 && br == 0 { "disk " } else { "" };
            blocks.push_str(&format!(
                "    hex ({} {} {} {} {} {} {} {}) {zone}({} {ny} 1) simpleGrading ({} {gy} 1)\n",
                id(bx, br, false),
                id(bx + 1, br, false),
                id(bx + 1, br + 1, false),
                id(bx, br + 1, false),
                id(bx, br, true),
                id(bx + 1, br, true),
                id(bx + 1, br + 1, true),
                id(bx, br + 1, true),
                nx[bx],
                gx[bx],
            ));
        }
    }
    let q = |a: usize, b: usize, c: usize, d: usize| format!("({a} {b} {c} {d})");
    let mut inlet = String::new();
    let mut outlet = String::new();
    let mut axis = String::new();
    let mut back = String::new();
    let mut front = String::new();
    let mut outer = String::new();
    for br in 0..2 {
        inlet.push_str(&q(
            id(0, br, false),
            id(0, br, true),
            id(0, br + 1, true),
            id(0, br + 1, false),
        ));
        outlet.push_str(&q(
            id(3, br, false),
            id(3, br + 1, false),
            id(3, br + 1, true),
            id(3, br, true),
        ));
    }
    for bx in 0..3 {
        axis.push_str(&q(
            id(bx, 0, false),
            id(bx + 1, 0, false),
            id(bx + 1, 0, false),
            id(bx, 0, false),
        ));
        outer.push_str(&q(
            id(bx, 2, false),
            id(bx + 1, 2, false),
            id(bx + 1, 2, true),
            id(bx, 2, true),
        ));
        for br in 0..2 {
            back.push_str(&q(
                id(bx, br, false),
                id(bx, br + 1, false),
                id(bx + 1, br + 1, false),
                id(bx + 1, br, false),
            ));
            front.push_str(&q(
                id(bx, br, true),
                id(bx + 1, br, true),
                id(bx + 1, br + 1, true),
                id(bx, br + 1, true),
            ));
        }
    }
    one(write(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &format!(
            "mergeType points;\nscale 1;\nvertices\n(\n{verts});\nblocks\n(\n{blocks});\nedges ();\nboundary\n(\n    inlet {{ type patch; faces ({inlet}); }}\n    outlet {{ type patch; faces ({outlet}); }}\n    outer {{ type patch; faces ({outer}); }}\n    axis {{ type empty; faces ({axis}); }}\n    back {{ type wedge; faces ({back}); }}\n    front {{ type wedge; faces ({front}); }}\n);\n"
        ),
    ))?;
    one(write(
        dir,
        "system/controlDict",
        "dictionary",
        &format!(
            "application     simpleFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {n};\ndeltaT          1;\nwriteControl    timeStep;\nwriteInterval   {n};\npurgeWrite      1;\nwriteFormat     ascii;\nwritePrecision  8;\ntimeFormat      general;\ntimePrecision   6;\nrunTimeModifiable false;\n",
            n = spec.iterations
        ),
    ))?;
    let turbulent = spec.turbulence_intensity.is_some();
    let turb_div = if turbulent {
        "    div(phi,k) bounded Gauss upwind;\n    div(phi,omega) bounded Gauss upwind;\n"
    } else {
        ""
    };
    one(write(
        dir,
        "system/fvSchemes",
        "dictionary",
        &format!("ddtSchemes {{ default steadyState; }}\ngradSchemes {{ default Gauss linear; }}\ndivSchemes\n{{\n    default none;\n    div(phi,U) bounded Gauss linearUpwind grad(U);\n{turb_div}    div((nuEff*dev2(T(grad(U))))) Gauss linear;\n}}\nlaplacianSchemes {{ default Gauss linear corrected; }}\ninterpolationSchemes {{ default linear; }}\nsnGradSchemes {{ default corrected; }}\nwallDist {{ method meshWave; }}\n"),
    ))?;
    one(write(
        dir,
        "system/fvSolution",
        "dictionary",
        if turbulent {
            "solvers\n{\n    p { solver GAMG; tolerance 1e-8; relTol 0.01; smoother GaussSeidel; }\n    \"(U|k|omega)\" { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-9; relTol 0.01; }\n}\nSIMPLE\n{\n    consistent yes;\n    residualControl { p 1e-6; U 1e-7; \"(k|omega)\" 1e-7; }\n}\nrelaxationFactors { equations { U 0.9; \".*\" 0.9; } }\n"
        } else {
            "solvers\n{\n    p { solver GAMG; tolerance 1e-8; relTol 0.01; smoother GaussSeidel; }\n    U { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-9; relTol 0.01; }\n}\nSIMPLE\n{\n    consistent yes;\n    residualControl { p 1e-6; U 1e-7; }\n}\nrelaxationFactors { equations { U 0.9; } }\n"
        },
    ))?;
    one(write(
        dir,
        "constant/transportProperties",
        "dictionary",
        &format!("transportModel Newtonian;\nnu {:e};\n", spec.nu_m2_s),
    ))?;
    let turb = if turbulent {
        "simulationType RAS;\nRAS\n{\n    model kOmegaSST;\n    turbulence on;\n    printCoeffs off;\n}\n"
    } else {
        "simulationType laminar;\n"
    };
    one(write(
        dir,
        "constant/turbulenceProperties",
        "dictionary",
        turb,
    ))?;
    one(write(dir, "constant/momentumTransport", "dictionary", turb))?;
    let monitor = [[-0.6 * spec.upstream_radii * r, 0.5 * r, 0.0]];
    one(write(
        dir,
        "constant/fvOptions",
        "dictionary",
        &actuation_disk_entry(
            "disk",
            spec.sector_area_m2(),
            [1.0, 0.0, 0.0],
            spec.thrust_coefficient,
            spec.power_coefficient(),
            &monitor,
        ),
    ))?;
    let field = |name: &str,
                 class: &str,
                 dims: &str,
                 internal: &str,
                 inlet: &str,
                 outlet: &str,
                 outer: &str| {
        one(write(
            dir,
            &format!("0/{name}"),
            class,
            &format!(
                "dimensions      {dims};\ninternalField   uniform {internal};\nboundaryField\n{{\n    inlet {inlet}\n    outlet {outlet}\n    outer {outer}\n    axis {{ type empty; }}\n    back {{ type wedge; }}\n    front {{ type wedge; }}\n}}\n"
            ),
        ))
    };
    let uvec = format!("({} 0 0)", spec.u_inf_m_s);
    field(
        "U",
        "volVectorField",
        "[0 1 -1 0 0 0 0]",
        &uvec,
        &format!("{{ type fixedValue; value uniform {uvec}; }}"),
        "{ type zeroGradient; }",
        "{ type slip; }",
    )?;
    field(
        "p",
        "volScalarField",
        "[0 2 -2 0 0 0 0]",
        "0",
        "{ type zeroGradient; }",
        "{ type fixedValue; value uniform 0; }",
        "{ type zeroGradient; }",
    )?;
    if let Some(ti) = spec.turbulence_intensity {
        // Intensity `ti` of the free stream and a viscosity ratio of 10.
        let k0 = 1.5 * (ti * spec.u_inf_m_s).powi(2);
        let omega0 = k0 / (10.0 * spec.nu_m2_s);
        field(
            "k",
            "volScalarField",
            "[0 2 -2 0 0 0 0]",
            &format!("{k0:e}"),
            &format!("{{ type fixedValue; value uniform {k0:e}; }}"),
            "{ type zeroGradient; }",
            "{ type zeroGradient; }",
        )?;
        field(
            "omega",
            "volScalarField",
            "[0 0 -1 0 0 0 0]",
            &format!("{omega0:e}"),
            &format!("{{ type fixedValue; value uniform {omega0:e}; }}"),
            "{ type zeroGradient; }",
            "{ type zeroGradient; }",
        )?;
        field(
            "nut",
            "volScalarField",
            "[0 2 -1 0 0 0 0]",
            "0",
            "{ type calculated; value uniform 0; }",
            "{ type calculated; value uniform 0; }",
            "{ type calculated; value uniform 0; }",
        )?;
    }
    Ok(())
}

/// The result of one disk run.
#[derive(Clone, Debug, PartialEq)]
pub struct DiskResult {
    /// Thrust per unit density from the momentum balance, whole disk, m4/s2, by plane distance
    /// (in radii) either side of the disk.
    pub thrust_by_plane: Vec<(f64, f64)>,
    pub set_thrust: f64,
    /// Volume-weighted mean axial velocity in the disk cells over momentum theory's `U (1 - a)`.
    pub disk_velocity_ratio: f64,
}

impl DiskResult {
    /// Thrust error of the plane at 1 radius, percent of the set value.
    pub fn thrust_error_percent(&self) -> f64 {
        let t = self
            .thrust_by_plane
            .iter()
            .find(|(d, _)| (*d - 1.0).abs() < 1e-9)
            .map(|(_, t)| *t)
            .unwrap_or(f64::NAN);
        100.0 * (t / self.set_thrust - 1.0)
    }
}

/// The cells whose x is that of the cell nearest `x_target`.
fn column(centres: &[[f64; 3]], x_target: f64) -> Vec<usize> {
    let nearest = centres
        .iter()
        .map(|c| c[0])
        .min_by(|a, b| (a - x_target).abs().total_cmp(&(b - x_target).abs()));
    match nearest {
        Some(x) => (0..centres.len())
            .filter(|&i| (centres[i][0] - x).abs() < 1e-7 * (1.0 + x.abs()))
            .collect(),
        None => Vec::new(),
    }
}

/// Reads a solved case (after `writeCellCentres` and `writeCellVolumes`).
pub fn case_report(dir: &Path, time: &str, spec: &DiskSpec) -> Result<DiskResult, String> {
    let centres = internal_vectors(&read_field(dir, time, "C")?)?;
    let u = internal_vectors(&read_field(dir, time, "U")?)?;
    let p = internal_scalars(&read_field(dir, time, "p")?)?;
    let v = internal_scalars(&read_field(dir, time, "V")?)?;
    if [u.len(), p.len(), v.len()]
        .iter()
        .any(|n| *n != centres.len())
    {
        return Err(
            "The solved fields differ in size. Run the solver and the post-processing again."
                .into(),
        );
    }
    let edges = spec.x_cell_edges();
    let width = |x: f64| -> f64 {
        edges
            .windows(2)
            .find(|w| x >= w[0] && x <= w[1])
            .map(|w| w[1] - w[0])
            .unwrap_or(f64::NAN)
    };
    let plane = |x_target: f64| -> f64 {
        let col = column(&centres, x_target);
        let x = col.first().map(|&i| centres[i][0]).unwrap_or(0.0);
        let dx = width(x);
        col.iter()
            .map(|&i| (p[i] + u[i][0] * u[i][0]) * v[i] / dx)
            .sum::<f64>()
    };
    let scale = 360.0 / spec.wedge_deg;
    let r = spec.radius_m;
    let thrust_by_plane = [0.5, 1.0, 2.0, 4.0]
        .iter()
        .map(|&d| {
            let t = scale * (plane(-d * r) - plane(d * r));
            (d, t)
        })
        .collect();
    let t = 0.5 * spec.thickness_radii * r;
    let (mut sum_uv, mut sum_v) = (0.0, 0.0);
    for i in 0..centres.len() {
        if centres[i][0].abs() < t && centres[i][1] < r {
            sum_uv += u[i][0] * v[i];
            sum_v += v[i];
        }
    }
    if sum_v <= 0.0 {
        return Err("The case has no cells in the disk. Run blockMesh again.".into());
    }
    Ok(DiskResult {
        thrust_by_plane,
        set_thrust: spec.set_thrust(),
        disk_velocity_ratio: (sum_uv / sum_v) / spec.disk_velocity_m_s(),
    })
}

/// The newest solved time of a case folder.
pub fn solved_time(dir: &Path) -> Result<String, String> {
    latest_time(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_19_momentum_theory_numbers() {
        let s = DiskSpec::default();
        // Ct 0.75 = 4 a (1 - a): a = 0.25, Cp = 0.5625, the Betz-style ideal values.
        assert!((s.induction() - 0.25).abs() < 1e-12);
        assert!((s.power_coefficient() - 0.5625).abs() < 1e-12);
        assert!((s.disk_velocity_m_s() - 7.5).abs() < 1e-12);
        // T = 0.5 * 0.75 * pi * 100.
        assert!((s.set_thrust() - 0.375 * std::f64::consts::PI * 100.0).abs() < 1e-9);
        assert!((s.sector_area_m2() * 72.0 - s.disk_area_m2()).abs() < 1e-12);
    }

    #[test]
    fn adv_19_fv_options_entry_names_the_zone_and_monitor() {
        let e = actuation_disk_entry(
            "disk",
            0.2,
            [1.0, 0.0, 0.0],
            0.75,
            0.5625,
            &[[-6.0, 0.5, 0.0]],
        );
        for want in [
            "actuationDiskSource",
            "cellZone        disk",
            "Ct              0.75",
            "Cp              0.5625",
            "(-6 0.5 0)",
        ] {
            assert!(e.contains(want), "{want}\n{e}");
        }
    }

    #[test]
    fn adv_19_invalid_inputs_name_the_fix() {
        assert!(DiskSpec::default().problems().is_empty());
        let s = DiskSpec {
            thrust_coefficient: 1.2,
            ..DiskSpec::default()
        };
        assert!(s.problems()[0].contains("below 1"));
        let s = DiskSpec {
            outer_radii: 2.0,
            ..DiskSpec::default()
        };
        assert!(s.problems()[0].contains("4 radii"));
    }

    #[test]
    fn adv_19_case_files_are_written() {
        let dir = std::env::temp_dir().join(format!("orion-adv19-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_disk(&dir, &DiskSpec::default()).unwrap();
        let mesh = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert!(mesh.contains("disk (2 20 1)"), "{mesh}");
        assert!(mesh.contains("mergeType points"));
        let fv = std::fs::read_to_string(dir.join("constant/fvOptions")).unwrap();
        assert!(fv.contains("diskArea"));
        for f in ["U", "p"] {
            assert!(dir.join("0").join(f).exists());
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn adv_19_x_cell_edges_cover_the_domain() {
        let s = DiskSpec::default();
        let e = s.x_cell_edges();
        assert_eq!(
            e.len(),
            (UPSTREAM_CELLS + 2 + DOWNSTREAM_CELLS + 1) as usize
        );
        assert!((e[0] + 10.0).abs() < 1e-9 && (e[e.len() - 1] - 20.0).abs() < 1e-9);
    }
}
