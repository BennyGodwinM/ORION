//! ADV-20 with blades: the NTNU model wind turbine as a blade-element rotor (OpenFOAM's
//! `rotorDisk` source) in its real, rectangular wind tunnel, against the same wake measurements
//! as the actuator disk of [`crate::wind_tunnel_wake`].
//!
//! The actuator disk spreads the thrust evenly and gives the wake no swirl, no radial loading and
//! no root or tip structure; the blade-element source takes the chord and twist of the real blade
//! and the lift and drag of its airfoil at the local flow angle, so the loading follows the blade
//! and the wake turns. The blade is the one tabulated in the documentation of the data set
//! (Schottler, Bartl and Muehle, Zenodo 10.5281/zenodo.1193656, appendix C; the table of chord and
//! twist is a published dimension of the turbine, cited here, with only the numbers). The airfoil
//! is the NREL S826; its lift and drag at Reynolds number 90 000 were computed with NeuralFoil
//! (a neural network trained on XFOIL results) and extended to large angles of attack by flat
//! plate values. The collective pitch is trimmed by the `targetCoeffTrim` model so that the rotor's
//! thrust equals the measured one (`Ct` 0.87), the same input the disk model is given.
//!
//! The domain is the tunnel's own box: 2.71 m wide, 1.8 m high, from the 1.788 m of tunnel ahead of
//! the rotor to 7.5 m behind it, slip walls, the rotor on the axis of the box.

use crate::case_io::{read_field, write};
use crate::transonic_airfoil::internal_vectors;
use crate::wind_tunnel_wake::{
    WakeResult, FREE_STREAM_TURBULENCE, MEASURED_CT, MEASURED_DISK_MEAN, MEASURED_PROFILE,
    ROTOR_DIAMETER_M, TUNNEL_SPEED_M_S, WAKE_DISTANCE_DIAMETERS,
};
use std::path::Path;

/// Tip speed ratio of the measured case.
pub const TIP_SPEED_RATIO: f64 = 6.0;

/// The NTNU blade, `(radius m, chord m, twist degrees)`: elements 4 to 30 of table 8 of the data
/// set's documentation, a tip point, and the root cylinder (elements 1 to 3, chord 13.5 mm) held
/// at the twist of element 4 from the axis out to 49 mm: the source takes the blade data for
/// every cell of the disk and would extrapolate the chord towards the axis without them.
pub const BLADE: [(f64, f64, f64); 30] = [
    (0.0000, 0.013500, 38.0),
    (0.0490, 0.013500, 38.0),
    (0.0550, 0.049500, 38.0),
    (0.0675, 0.081433, 37.1),
    (0.0825, 0.080111, 32.5),
    (0.0975, 0.077012, 28.7),
    (0.1125, 0.073126, 25.3),
    (0.1275, 0.069008, 22.4),
    (0.1425, 0.064952, 20.0),
    (0.1575, 0.061102, 18.0),
    (0.1725, 0.057520, 16.3),
    (0.1875, 0.054223, 14.7),
    (0.2025, 0.051204, 13.1),
    (0.2175, 0.048447, 11.8),
    (0.2325, 0.045931, 10.8),
    (0.2475, 0.043632, 9.8),
    (0.2625, 0.041529, 8.9),
    (0.2775, 0.039601, 8.0),
    (0.2925, 0.037831, 7.3),
    (0.3075, 0.036201, 6.6),
    (0.3225, 0.034697, 5.9),
    (0.3375, 0.033306, 5.3),
    (0.3525, 0.032017, 4.7),
    (0.3675, 0.030819, 4.1),
    (0.3825, 0.029704, 3.5),
    (0.3975, 0.028664, 2.9),
    (0.4125, 0.027691, 2.2),
    (0.4275, 0.026780, 1.1),
    (0.4425, 0.025926, -0.7),
    (0.4470, 0.025700, -1.0),
];

/// NREL S826 at Reynolds number 90 000: `(angle of attack deg, Cd, Cl)`, from NeuralFoil for -20
/// to 30 degrees and flat plate values outside.
pub const POLAR: [(f64, f64, f64); 33] = [
    (-90.0, 1.32, 0.0),
    (-60.0, 0.995, -0.866),
    (-40.0, 0.557, -0.985),
    (-30.0, 0.345, -0.866),
    (-20.0, 0.2267, -0.52),
    (-18.0, 0.2082, -0.467),
    (-16.0, 0.1891, -0.418),
    (-14.0, 0.1677, -0.379),
    (-12.0, 0.1435, -0.356),
    (-10.0, 0.1197, -0.359),
    (-8.0, 0.0988, -0.395),
    (-6.0, 0.0564, -0.481),
    (-4.0, 0.0299, -0.104),
    (-2.0, 0.0327, 0.113),
    (0.0, 0.0295, 0.391),
    (2.0, 0.0296, 0.667),
    (4.0, 0.0317, 0.908),
    (6.0, 0.0301, 1.173),
    (8.0, 0.0246, 1.382),
    (10.0, 0.0379, 1.337),
    (12.0, 0.057, 1.452),
    (14.0, 0.0876, 1.452),
    (16.0, 0.1739, 1.171),
    (18.0, 0.2321, 0.863),
    (20.0, 0.2548, 0.917),
    (22.0, 0.2825, 1.005),
    (24.0, 0.3091, 1.062),
    (26.0, 0.334, 1.119),
    (28.0, 0.3581, 1.17),
    (30.0, 0.3811, 1.221),
    (40.0, 0.557, 0.985),
    (60.0, 0.995, 0.866),
    (90.0, 1.32, 0.0),
];

/// The settings of the blade-element tunnel case.
#[derive(Clone, Debug, PartialEq)]
pub struct TunnelRotorSpec {
    /// Edge of the cells around the rotor and wake, m.
    pub cell_m: f64,
    pub iterations: u32,
    /// Starting collective pitch of the turbine blade, degrees, for the trim (the trim finds
    /// about 15).
    pub theta0_deg: f64,
    /// Fixed collective pitch instead of the trim, degrees.
    pub fixed_theta0_deg: Option<f64>,
}

impl Default for TunnelRotorSpec {
    fn default() -> Self {
        TunnelRotorSpec {
            cell_m: 0.036,
            iterations: 2500,
            theta0_deg: 15.0,
            fixed_theta0_deg: None,
        }
    }
}

impl TunnelRotorSpec {
    pub fn radius_m(&self) -> f64 {
        0.5 * ROTOR_DIAMETER_M
    }

    pub fn rpm(&self) -> f64 {
        TIP_SPEED_RATIO * TUNNEL_SPEED_M_S / self.radius_m() * 60.0 / std::f64::consts::TAU
    }

    /// The thrust over density the rotor must give, m4/s2: `Ct A U^2 / 2`.
    pub fn target_thrust(&self) -> f64 {
        MEASURED_CT * std::f64::consts::PI * self.radius_m().powi(2) * TUNNEL_SPEED_M_S.powi(2)
            / 2.0
    }

    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !(0.01..=0.1).contains(&self.cell_m) {
            out.push(
                ui_text::tr!("meshing.wind_tunnel_rotor.the_cell_size_must_be_between").into(),
            );
        }
        if self.iterations < 100 {
            out.push(ui_text::tr!("meshing.wind_tunnel_rotor.run_at_least_100_iterations").into());
        }
        out
    }
}

/// Tunnel box: `x` from the inlet to the outlet, half width, half height (m).
const X_IN: f64 = -1.788;
const X_OUT: f64 = 7.5;
const HALF_W: f64 = 1.355;
const HALF_H: f64 = 0.9;
/// Half width of the fine central region across the flow, m.
const FINE_HALF: f64 = 0.7;

/// Cells of a graded block of length `len` that starts at size `h` and grows by 15 percent per
/// cell, and the expansion ratio (last over first) blockMesh needs.
fn graded(len: f64, h: f64) -> (u32, f64) {
    let (mut n, mut sum, mut d) = (0u32, 0.0, h);
    while sum < len && n < 400 {
        sum += d;
        d *= 1.15;
        n += 1;
    }
    let n = n.max(2);
    (n, 1.15f64.powi(n as i32 - 1))
}

/// Writes the case into `dir`. Run `blockMesh`, `topoSet`, then `simpleFoam` (serial, or after
/// `decomposePar` in parallel), then `postProcess -func writeCellCentres -latestTime`.
pub fn write_case(dir: &Path, spec: &TunnelRotorSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    let h = spec.cell_m;
    // x: the fine part starts (m + 1/2) cells upstream of the rotor so that a cell centre lies in
    // the rotor plane; it ends at 6.4 m.
    let m = 8.0;
    let x_fine0 = -(m + 0.5) * h;
    let x_fine1 = 6.4;
    let nx_fine = ((x_fine1 - x_fine0) / h).round() as u32;
    let x_fine1 = x_fine0 + f64::from(nx_fine) * h;
    let (nx_up, ex_up) = graded(x_fine0 - X_IN, h);
    let (nx_dn, ex_dn) = graded(X_OUT - x_fine1, h);
    // An even number of cells across, so that no cell centre lies on the rotor axis (the blade
    // element source divides by the radius).
    let ny_fine = 2 * (FINE_HALF / h).round() as u32;
    let (ny_out, ey_out) = graded(HALF_W - FINE_HALF, h);
    let nz_fine = ny_fine;
    let (nz_out, ez_out) = graded(HALF_H - FINE_HALF, h);
    // Per direction: (coordinates of the four planes, cells, grading) of its three blocks.
    let xs = [X_IN, x_fine0, x_fine1, X_OUT];
    let ys = [-HALF_W, -FINE_HALF, FINE_HALF, HALF_W];
    let zs = [-HALF_H, -FINE_HALF, FINE_HALF, HALF_H];
    let nxs = [nx_up, nx_fine, nx_dn];
    let nys = [ny_out, ny_fine, ny_out];
    let nzs = [nz_out, nz_fine, nz_out];
    let gx = [1.0 / ex_up, 1.0, ex_dn];
    let gy = [1.0 / ey_out, 1.0, ey_out];
    let gz = [1.0 / ez_out, 1.0, ez_out];
    let v = |i: usize, j: usize, k: usize| i + 4 * j + 16 * k;
    let mut verts = String::new();
    for z in &zs {
        for y in &ys {
            for x in &xs {
                verts.push_str(&format!("    ({x:.6} {y:.6} {z:.6})\n"));
            }
        }
    }
    let (mut blocks, mut inlet, mut outlet, mut walls) =
        (String::new(), String::new(), String::new(), String::new());
    for k in 0..3 {
        for j in 0..3 {
            for i in 0..3 {
                let p = [
                    v(i, j, k),
                    v(i + 1, j, k),
                    v(i + 1, j + 1, k),
                    v(i, j + 1, k),
                    v(i, j, k + 1),
                    v(i + 1, j, k + 1),
                    v(i + 1, j + 1, k + 1),
                    v(i, j + 1, k + 1),
                ];
                blocks.push_str(&format!(
                    // not-ui-text: OpenFOAM dictionary text
                    "    hex ({} {} {} {} {} {} {} {}) ({} {} {}) simpleGrading ({:.6} {:.6} {:.6})\n",
                    p[0], p[1], p[2], p[3], p[4], p[5], p[6], p[7], nxs[i], nys[j], nzs[k], gx[i],
                    gy[j], gz[k]
                ));
                let face = |a: usize, b: usize, c: usize, d: usize| {
                    format!("        ({} {} {} {})\n", p[a], p[b], p[c], p[d])
                };
                if i == 0 {
                    inlet.push_str(&face(0, 4, 7, 3));
                }
                if i == 2 {
                    outlet.push_str(&face(1, 2, 6, 5));
                }
                if j == 0 {
                    walls.push_str(&face(0, 1, 5, 4));
                }
                if j == 2 {
                    walls.push_str(&face(3, 7, 6, 2));
                }
                if k == 0 {
                    walls.push_str(&face(0, 3, 2, 1));
                }
                if k == 2 {
                    walls.push_str(&face(4, 5, 6, 7));
                }
            }
        }
    }
    one(write(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &format!(
            "scale 1;\nvertices\n(\n{verts});\nblocks\n(\n{blocks});\nedges ();\nboundary\n(\n    inlet\n    {{\n        type patch;\n        faces\n        (\n{inlet}        );\n    }}\n    outlet\n    {{\n        type patch;\n        faces\n        (\n{outlet}        );\n    }}\n    walls\n    {{\n        type patch;\n        faces\n        (\n{walls}        );\n    }}\n);\n"
        ),
    ))?;
    let r = spec.radius_m();
    one(write(
        dir,
        "system/topoSetDict",
        "dictionary",
        &format!(
            "actions\n(\n    {{\n        name    rotorCells;\n        type    cellSet;\n        action  new;\n        source  cylinderToCell;\n        sourceInfo {{ p1 ({:.5} 0 0); p2 ({:.5} 0 0); radius {r}; }}\n    }}\n    {{\n        name    rotor;\n        type    cellZoneSet;\n        action  new;\n        source  setToCellZone;\n        sourceInfo {{ set rotorCells; }}\n    }}\n);\n",
            -0.2 * h,
            0.2 * h
        ),
    ))?;
    // The source treats the blade as a propeller: with positive lift the force on the blade is
    // along the axis, and the angle of attack is the chord angle minus the flow angle measured
    // for a flow against the axis. A turbine takes thrust from the flow (the force on the blade
    // is downstream) and its blade sees the flow from the other face, which the source handles
    // as a rotor turning backwards (negative rpm) with the axis pointing downstream: its angle
    // of attack is then minus the chord angle minus the flow angle, so the chord angles (twist
    // and collective) are entered with their signs reversed, and the angle of attack comes out
    // as the turbine's own, the chord angle minus the flow angle. The rotor turns left-handed
    // about +x: anticlockwise seen from upstream, as the NTNU turbine does.
    let blade: String = BLADE
        .iter()
        .map(|&(r, c, t)| format!("            (s826 ({r} {} {c}))\n", -t))
        .collect();
    let polar: String = POLAR
        .iter()
        .map(|&(a, cd, cl)| format!("                ({a} {cd} {cl})\n"))
        .collect();
    let trim = match spec.fixed_theta0_deg {
        Some(t) => format!(
            "    trimModel       fixedTrim;\n    fixedTrimCoeffs {{ theta0 {}; theta1c 0; theta1s 0; }}\n",
            -t
        ),
        None => format!(
            "    trimModel       targetCoeffTrim;\n    targetCoeffTrimCoeffs\n    {{\n        calcFrequency 1;\n        nIter 50;\n        tol 1e-6;\n        target {{ useCoeffs false; thrust {:.6}; pitch 0; roll 0; }}\n        pitchAngles {{ theta0Ini {}; theta1cIni 0; theta1sIni 0; }}\n    }}\n",
            spec.target_thrust(),
            -spec.theta0_deg
        ),
    };
    one(write(
        dir,
        "constant/fvOptions",
        "dictionary",
        &format!(
            "disk\n{{\n    type            rotorDisk;\n    selectionMode   cellZone;\n    cellZone        rotor;\n    fields          (U);\n    nBlades         3;\n    tipEffect       0.98;\n    inletFlowType   local;\n    inletVelocity   ({u} 0 0);\n    geometryMode    specified;\n    origin          (0 0 0);\n    axis            (1 0 0);\n    refDirection    (0 0 1);\n    rpm             -{rpm:.5};\n    rhoRef          1;\n    rhoInf          1;\n{trim}    flapCoeffs {{ beta0 0; beta1c 0; beta2s 0; }}\n    blade\n    {{\n        data\n        (\n{blade}        );\n    }}\n    profiles\n    {{\n        s826\n        {{\n            type lookup;\n            data\n            (\n{polar}            );\n        }}\n    }}\n}}\n",
            u = TUNNEL_SPEED_M_S,
            rpm = spec.rpm()
        ),
    ))?;
    one(write(
        dir,
        "system/controlDict",
        "dictionary",
        &format!(
            "application     simpleFoam;\nstartFrom       latestTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {};\ndeltaT          1;\nwriteControl    timeStep;\nwriteInterval   100;\npurgeWrite      2;\nwriteFormat     ascii;\ntimeFormat      general;\ntimePrecision   6;\nrunTimeModifiable false;\n",
            spec.iterations
        ),
    ))?;
    one(write(
        dir,
        "system/fvSchemes",
        "dictionary",
        "ddtSchemes { default steadyState; }\ngradSchemes\n{\n    default Gauss linear;\n    grad(U) cellLimited Gauss linear 1;\n}\ndivSchemes\n{\n    default none;\n    div(phi,U) bounded Gauss linearUpwind grad(U);\n    div(phi,k) bounded Gauss upwind;\n    div(phi,omega) bounded Gauss upwind;\n    div((nuEff*dev2(T(grad(U))))) Gauss linear;\n}\nlaplacianSchemes { default Gauss linear corrected; }\ninterpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\nwallDist { method meshWave; }\n",
    ))?;
    one(write(
        dir,
        "system/fvSolution",
        "dictionary",
        "solvers\n{\n    p { solver GAMG; smoother GaussSeidel; tolerance 1e-7; relTol 0.01; }\n    \"(U|k|omega)\" { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-8; relTol 0.1; }\n}\nSIMPLE\n{\n    nNonOrthogonalCorrectors 0;\n    consistent no;\n    residualControl { p 1e-5; U 1e-6; \"(k|omega)\" 1e-6; }\n}\nrelaxationFactors\n{\n    fields { p 0.3; }\n    equations { U 0.7; \".*\" 0.7; }\n}\n",
    ))?;
    one(write(
        dir,
        "system/decomposeParDict",
        "dictionary",
        "numberOfSubdomains 4;\nmethod simple;\nsimpleCoeffs { n (4 1 1); delta 0.001; }\n",
    ))?;
    one(write(
        dir,
        "constant/transportProperties",
        "dictionary",
        "transportModel Newtonian;\nnu 1.5e-5;\n",
    ))?;
    let turb = "simulationType RAS;\nRAS\n{\n    model kOmegaSST;\n    turbulence on;\n    printCoeffs on;\n}\n";
    one(write(dir, "constant/momentumTransport", "dictionary", turb))?;
    one(write(
        dir,
        "constant/turbulenceProperties",
        "dictionary",
        turb,
    ))?;
    // Inlet turbulence: 0.23 percent intensity, viscosity ratio 10.
    let k0 = 1.5 * (FREE_STREAM_TURBULENCE * TUNNEL_SPEED_M_S).powi(2);
    let omega0 = k0 / (10.0 * 1.5e-5);
    let nut0 = k0 / omega0;
    let field = |name: &str, class: &str, dims: &str, internal: &str, inlet: &str, outlet: &str| {
        one(write(
            dir,
            &format!("0/{name}"),
            class,
            &format!(
                "dimensions      {dims};\ninternalField   uniform {internal};\nboundaryField\n{{\n    inlet {inlet}\n    outlet {outlet}\n    walls {{ type slip; }}\n}}\n"
            ),
        ))
    };
    field(
        "U",
        "volVectorField",
        "[0 1 -1 0 0 0 0]",
        &format!("({TUNNEL_SPEED_M_S} 0 0)"),
        &format!("{{ type fixedValue; value uniform ({TUNNEL_SPEED_M_S} 0 0); }}"),
        "{ type inletOutlet; inletValue uniform (0 0 0); value uniform (0 0 0); }",
    )?;
    field(
        "p",
        "volScalarField",
        "[0 2 -2 0 0 0 0]",
        "0",
        "{ type zeroGradient; }",
        "{ type fixedValue; value uniform 0; }",
    )?;
    field(
        "k",
        "volScalarField",
        "[0 2 -2 0 0 0 0]",
        &format!("{k0:e}"),
        &format!("{{ type fixedValue; value uniform {k0:e}; }}"),
        &format!("{{ type inletOutlet; inletValue uniform {k0:e}; value uniform {k0:e}; }}"),
    )?;
    field(
        "omega",
        "volScalarField",
        "[0 0 -1 0 0 0 0]",
        &format!("{omega0:e}"),
        &format!("{{ type fixedValue; value uniform {omega0:e}; }}"),
        &format!(
            "{{ type inletOutlet; inletValue uniform {omega0:e}; value uniform {omega0:e}; }}"
        ),
    )?;
    field(
        "nut",
        "volScalarField",
        "[0 2 -1 0 0 0 0]",
        &format!("{nut0:e}"),
        "{ type calculated; value uniform 0; }",
        "{ type calculated; value uniform 0; }",
    )?;
    Ok(())
}

/// The plane compared: 6 diameters behind the rotor; the mean of `u / U` over the cells inside
/// the rotor radius there (the mesh is uniform in that region, so each cell stands for the same
/// area), and the same by 90 mm bands of radius for the table of profiles.
pub fn wake_report(dir: &Path, time: &str, spec: &TunnelRotorSpec) -> Result<WakeResult, String> {
    let centres = internal_vectors(&read_field(dir, time, "C")?)?;
    let u = internal_vectors(&read_field(dir, time, "U")?)?;
    if centres.len() != u.len() || centres.is_empty() {
        return Err(
            ui_text::tr!("meshing.wind_tunnel_rotor.the_solved_fields_differ_in_size").into(),
        );
    }
    let x_target = WAKE_DISTANCE_DIAMETERS * ROTOR_DIAMETER_M;
    let nearest = centres
        .iter()
        .map(|c| c[0])
        .min_by(|a, b| (a - x_target).abs().total_cmp(&(b - x_target).abs()))
        .unwrap_or(0.0);
    if (nearest - x_target).abs() > spec.cell_m {
        return Err(ui_text::tr!(
            "meshing.wind_tunnel_rotor.the_domain_ends_before_the_plane",
            WAKE_DISTANCE_DIAMETERS = WAKE_DISTANCE_DIAMETERS
        ));
    }
    let plane: Vec<(f64, f64)> = (0..centres.len())
        .filter(|&i| (centres[i][0] - nearest).abs() < 1e-7 * (1.0 + nearest.abs()))
        .map(|i| {
            (
                centres[i][1].hypot(centres[i][2]),
                u[i][0] / TUNNEL_SPEED_M_S,
            )
        })
        .collect();
    let r = spec.radius_m();
    let inside: Vec<f64> = plane.iter().filter(|p| p.0 < r).map(|p| p.1).collect();
    if inside.is_empty() {
        return Err(ui_text::tr!("meshing.wind_tunnel_rotor.no_cell_of_the_plane_lies").into());
    }
    let band = |lo: f64, hi: f64| -> f64 {
        let v: Vec<f64> = plane
            .iter()
            .filter(|p| p.0 >= lo && p.0 < hi)
            .map(|p| p.1)
            .collect();
        if v.is_empty() {
            f64::NAN
        } else {
            v.iter().sum::<f64>() / v.len() as f64
        }
    };
    let profile = MEASURED_PROFILE
        .iter()
        .map(|&(r_mm, exp, _)| {
            let c = r_mm / 1000.0;
            (r_mm, band((c - 0.045).max(0.0), c + 0.045), exp)
        })
        .collect();
    Ok(WakeResult {
        profile,
        sim_disk_mean: inside.iter().sum::<f64>() / inside.len() as f64,
        measured_disk_mean: MEASURED_DISK_MEAN,
        sim_centre: band(0.0, 0.045),
        plane_x_m: nearest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blade_table_is_the_published_one_in_order() {
        assert!(BLADE.windows(2).all(|w| w[1].0 > w[0].0));
        // Chord falls and twist falls from the root to the tip.
        assert!(BLADE.windows(2).skip(3).all(|w| w[1].1 < w[0].1));
        assert!(BLADE.windows(2).skip(2).all(|w| w[1].2 < w[0].2));
        assert_eq!(BLADE[3], (0.0675, 0.081433, 37.1));
        assert!((BLADE[BLADE.len() - 1].0 - 0.447).abs() < 1e-9);
    }

    #[test]
    fn polar_is_sorted_and_has_positive_lift_slope_in_the_working_range() {
        assert!(POLAR.windows(2).all(|w| w[1].0 > w[0].0));
        let at = |a: f64| POLAR.iter().find(|p| p.0 == a).unwrap().2;
        assert!(at(4.0) > at(0.0) && at(8.0) > at(4.0));
        assert!(POLAR.iter().all(|p| p.1 > 0.0));
    }

    #[test]
    fn rotation_and_thrust_follow_the_measured_case() {
        let s = TunnelRotorSpec::default();
        // Tip speed ratio 6 at 10 m/s on 0.447 m: 134.2 rad/s.
        assert!((s.rpm() - 1281.8).abs() < 0.5, "{}", s.rpm());
        // Ct 0.87 on 0.6277 m2 at 10 m/s: 27.3 m4/s2 (thrust over density).
        assert!(
            (s.target_thrust() - 27.3).abs() < 0.05,
            "{}",
            s.target_thrust()
        );
        assert!(s.problems().is_empty());
        let bad = TunnelRotorSpec { cell_m: 0.5, ..s };
        assert!(bad.problems()[0].contains("Enter 0.036"));
    }

    #[test]
    fn case_files_are_written_with_one_rotor_layer_centre_on_the_plane() {
        let dir = std::env::temp_dir().join(format!("orion-adv20-rotor-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_case(&dir, &TunnelRotorSpec::default()).expect("case");
        for f in [
            "system/blockMeshDict",
            "system/topoSetDict",
            "constant/fvOptions",
            "system/fvSolution",
            "0/U",
            "0/p",
            "0/k",
            "0/omega",
            "0/nut",
        ] {
            assert!(dir.join(f).exists(), "{f}");
        }
        let o = std::fs::read_to_string(dir.join("constant/fvOptions")).unwrap();
        assert!(o.contains("targetCoeffTrim") && o.contains("axis            (1 0 0)"));
        assert!(o.contains("rpm             -1281."), "{o}");
        assert!(o.contains("theta0Ini -15"));
        assert!(
            o.contains("(s826 (0.0675 -37.1 0.081433))"),
            "radius, twist (sign reversed), chord"
        );
        let fixed = TunnelRotorSpec {
            fixed_theta0_deg: Some(2.5),
            ..TunnelRotorSpec::default()
        };
        write_case(&dir, &fixed).expect("case");
        let o = std::fs::read_to_string(dir.join("constant/fvOptions")).unwrap();
        assert!(o.contains("fixedTrim") && o.contains("theta0 -2.5"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
