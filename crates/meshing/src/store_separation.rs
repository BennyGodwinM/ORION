//! ADV-26: store separation from a wing pylon on a moving mesh, on the Eglin wing/pylon/finned
//! store reference case.
//!
//! The case is the generic store-release test the US Air Force ran at Eglin and AEDC (Heim,
//! "CFD wing/pylon/finned store mutual interference wind tunnel experiment", AEDC-TSR-91-P4,
//! 1991): a 45 degree clipped-delta wing (NACA 64A010 section, root chord 7.62 m, semi-span
//! 6.604 m at full scale), a pylon at mid semi-span, and a 2000 lb ogive-cylinder store with four
//! NACA 0008 fins in an X, released at Mach 0.95 at 26 000 ft. Two ejectors (2400 lbf forward and
//! 9600 lbf aft, 0.33 ft stroke) push the store off the pylon. The published path is the captive
//! trajectory (CTS) of the store's centre of gravity and attitude every 0.01 s to 0.33 s, as
//! tabulated in Dere, "External store separation from fighter aircraft" (M.Sc. thesis, Istanbul
//! Technical University, June 2025), tables 3.3 and 3.4, which copy the Eglin report.
//!
//! ORION simulates the free flight after the ejector stroke. The case starts at the end of the
//! stroke (0.06 s, when both ejector forces read zero in the published table) with the store at
//! its published position, attitude, velocity and body rates there. The flow around the wing,
//! pylon and store is first settled with the store held (local time stepping), then the store is
//! released: `rhoPimpleFoam` on a moving mesh, with the store's six-degree-of-freedom motion
//! integrated from the pressure forces and gravity (`sixDoFRigidBodyDisplacement` on the store
//! patch, `displacementLaplacian` mesh motion). The flow is inviscid (Euler, zero viscosity), as
//! in the original time-accurate studies of this case.
//!
//! The path check is fixed before any run. The store path is its centre of gravity. At every
//! published time after the start, the distance between the computed and the published centre of
//! gravity is taken, divided by the distance the published centre of gravity travels from the
//! start to the end (0.06 s to 0.33 s, 3.85 ft). The largest such ratio must be at most 10 percent.
//! The attitude angles are reported beside it. A store with no aerodynamic forces (gravity only
//! from the same start) misses the published path by about 19 percent on this measure, so the check
//! needs the aerodynamics to be right.
//!
//! Frames: ORION's case has `x` downstream (aft), `y` outboard along the span and `z` up, with the
//! origin at the wing apex. The published data use the aircraft axes: `X` forward, `Y` outboard
//! (starboard wing) and `Z` down, positions in feet from the carriage position, Euler angles yaw,
//! pitch and roll in degrees. One axis map turns one into the other: `(x, y, z) = (-X, Y, -Z)`, a
//! half turn about the span axis.

use crate::case_io::{write, write_raw};
use std::path::{Path, PathBuf};

/// Metres in one foot.
pub const FT: f64 = 0.3048;
/// ADV-26.1: the store path must agree with the published path within this percentage.
pub const TOLERANCE_PERCENT: f64 = 10.0;
/// The wind-tunnel model is 1/20 scale; its dimensions are in inches. Metres per model inch.
const MODEL_INCH_M: f64 = 20.0 * 0.0254;

/// Full-scale store mass properties (Eglin report): 2000 lb, centre of gravity 4.65 ft behind the
/// nose, roll inertia 20 and pitch and yaw inertia 360 slug ft2.
pub const STORE_MASS_KG: f64 = 2000.0 * 0.453_592_37;
pub const STORE_CG_FROM_NOSE_M: f64 = 4.65 * FT;
pub const STORE_IXX_KG_M2: f64 = 20.0 * 14.593_903 * FT * FT;
pub const STORE_IYY_KG_M2: f64 = 360.0 * 14.593_903 * FT * FT;
/// Store length and diameter (model 5.941 in and 1.0 in).
pub const STORE_LENGTH_M: f64 = 5.941 * MODEL_INCH_M;
pub const STORE_DIAMETER_M: f64 = 1.0 * MODEL_INCH_M;
/// Wing: root chord 15 in, tip chord 2 in, semi-span 13 in, leading edge swept 45 degrees.
pub const WING_ROOT_CHORD_M: f64 = 15.0 * MODEL_INCH_M;
pub const WING_TIP_CHORD_M: f64 = 2.0 * MODEL_INCH_M;
pub const WING_SEMI_SPAN_M: f64 = 13.0 * MODEL_INCH_M;
/// The pylon's span station (6.5 in from the root), the store nose (5.6 in behind the wing apex),
/// the pylon leading edge (1.667 in behind the store nose) and the gap between the pylon and the
/// store (0.070 in).
pub const PYLON_SPAN_M: f64 = 6.5 * MODEL_INCH_M;
pub const STORE_NOSE_X_M: f64 = 5.6 * MODEL_INCH_M;
pub const PYLON_LE_X_M: f64 = (5.6 + 1.667) * MODEL_INCH_M;
pub const PYLON_GAP_M: f64 = 0.070 * MODEL_INCH_M;
/// Read from the report's side-view drawing, so less certain: the pylon chord (4.4 in), its
/// thickness (0.24 in) and the depth of the store axis below the wing chord plane (1.6 in).
pub const PYLON_CHORD_M: f64 = 4.4 * MODEL_INCH_M;
pub const PYLON_THICKNESS_M: f64 = 0.24 * MODEL_INCH_M;
pub const STORE_AXIS_DEPTH_M: f64 = 1.6 * MODEL_INCH_M;

/// NACA 64A010 half thickness, percent of chord (straight from 80 percent chord to the blunt
/// trailing edge, as the A-series sections are).
const NACA_64A010: [(f64, f64); 26] = [
    (0.0, 0.0),
    (0.5, 0.804),
    (0.75, 0.969),
    (1.25, 1.225),
    (2.5, 1.688),
    (5.0, 2.327),
    (7.5, 2.805),
    (10.0, 3.199),
    (15.0, 3.813),
    (20.0, 4.272),
    (25.0, 4.606),
    (30.0, 4.837),
    (35.0, 4.968),
    (40.0, 5.002),
    (45.0, 4.937),
    (50.0, 4.781),
    (55.0, 4.541),
    (60.0, 4.227),
    (65.0, 3.846),
    (70.0, 3.415),
    (75.0, 2.933),
    (80.0, 2.435),
    (85.0, 1.932),
    (90.0, 1.429),
    (95.0, 0.926),
    (100.0, 0.423),
];

/// The published captive trajectory (CTS) of the store: time (s), then `X`, `Y`, `Z` (ft, from the
/// carriage position, aircraft axes) and yaw, pitch, roll (degrees).
#[allow(clippy::approx_constant)] // 3.14 ft is a published value, not pi.
pub const REFERENCE_POSITION: [(f64, [f64; 6]); 34] = [
    (0.000, [0.00, 0.00, 0.00, 0.00, 0.00, 0.00]),
    (0.010, [0.00, 0.00, 0.01, 0.02, 0.05, 0.00]),
    (0.020, [0.00, 0.00, 0.04, 0.08, 0.20, 0.10]),
    (0.030, [-0.01, -0.01, 0.10, 0.19, 0.45, 0.20]),
    (0.040, [-0.01, -0.01, 0.17, 0.34, 0.80, 0.30]),
    (0.050, [-0.02, -0.02, 0.27, 0.52, 1.26, 0.50]),
    (0.060, [-0.03, -0.03, 0.38, 0.75, 1.78, 0.70]),
    (0.070, [-0.04, -0.04, 0.50, 1.01, 2.28, 0.80]),
    (0.080, [-0.05, -0.05, 0.62, 1.30, 2.73, 1.00]),
    (0.090, [-0.06, -0.06, 0.74, 1.62, 3.16, 1.20]),
    (0.100, [-0.07, -0.07, 0.87, 1.97, 3.54, 1.40]),
    (0.110, [-0.09, -0.09, 0.99, 2.34, 3.89, 1.60]),
    (0.120, [-0.10, -0.10, 1.12, 2.73, 4.20, 1.80]),
    (0.130, [-0.12, -0.12, 1.25, 3.14, 4.48, 2.00]),
    (0.140, [-0.14, -0.13, 1.38, 3.57, 4.71, 2.20]),
    (0.150, [-0.16, -0.14, 1.51, 4.02, 4.91, 2.40]),
    (0.160, [-0.18, -0.16, 1.64, 4.48, 5.07, 2.60]),
    (0.170, [-0.21, -0.17, 1.78, 4.95, 5.20, 2.80]),
    (0.180, [-0.24, -0.19, 1.91, 5.44, 5.28, 3.00]),
    (0.190, [-0.26, -0.20, 2.05, 5.94, 5.32, 3.30]),
    (0.200, [-0.29, -0.22, 2.19, 6.43, 5.33, 3.50]),
    (0.210, [-0.32, -0.23, 2.33, 6.94, 5.29, 3.70]),
    (0.220, [-0.36, -0.24, 2.48, 7.44, 5.22, 4.00]),
    (0.230, [-0.39, -0.26, 2.62, 7.94, 5.10, 4.20]),
    (0.240, [-0.43, -0.27, 2.77, 8.43, 4.95, 4.40]),
    (0.250, [-0.46, -0.28, 2.91, 8.92, 4.75, 4.70]),
    (0.260, [-0.50, -0.29, 3.06, 9.40, 4.52, 4.90]),
    (0.270, [-0.54, -0.29, 3.21, 9.87, 4.24, 5.20]),
    (0.280, [-0.59, -0.30, 3.36, 10.32, 3.92, 5.40]),
    (0.290, [-0.63, -0.30, 3.51, 10.77, 3.56, 5.60]),
    (0.300, [-0.68, -0.31, 3.67, 11.19, 3.17, 5.90]),
    (0.310, [-0.73, -0.31, 3.83, 11.61, 2.74, 6.10]),
    (0.320, [-0.78, -0.31, 3.98, 12.01, 2.27, 6.30]),
    (0.330, [-0.83, -0.31, 4.14, 12.39, 1.77, 6.50]),
];

/// The published velocities (ft/s, aircraft axes) and body rates P, Q, R (rad/s).
pub const REFERENCE_RATES: [(f64, [f64; 6]); 34] = [
    (0.000, [0.0, 0.0, 0.0, 0.00, 0.00, 0.00]),
    (0.010, [-0.2, -0.2, 2.1, 0.08, 0.18, 0.07]),
    (0.020, [-0.3, -0.3, 4.3, 0.17, 0.35, 0.15]),
    (0.030, [-0.5, -0.5, 6.4, 0.22, 0.52, 0.22]),
    (0.040, [-0.7, -0.6, 8.5, 0.25, 0.70, 0.29]),
    (0.050, [-0.9, -0.7, 10.7, 0.27, 0.88, 0.35]),
    (0.060, [-1.2, -0.8, 11.7, 0.29, 0.90, 0.41]),
    (0.070, [-1.5, -0.9, 11.9, 0.29, 0.84, 0.47]),
    (0.080, [-1.7, -0.9, 12.0, 0.29, 0.78, 0.52]),
    (0.090, [-2.0, -0.9, 12.2, 0.29, 0.72, 0.57]),
    (0.100, [-2.2, -0.9, 12.4, 0.29, 0.66, 0.61]),
    (0.110, [-2.5, -0.9, 12.5, 0.30, 0.59, 0.65]),
    (0.120, [-2.7, -0.9, 12.7, 0.30, 0.53, 0.68]),
    (0.130, [-3.0, -0.9, 12.8, 0.30, 0.47, 0.72]),
    (0.140, [-3.2, -0.9, 13.0, 0.30, 0.41, 0.75]),
    (0.150, [-3.4, -0.8, 13.1, 0.30, 0.35, 0.78]),
    (0.160, [-3.6, -0.7, 13.2, 0.30, 0.29, 0.8]),
    (0.170, [-3.8, -0.6, 13.3, 0.31, 0.22, 0.83]),
    (0.180, [-4.1, -0.5, 13.5, 0.31, 0.16, 0.85]),
    (0.190, [-4.2, -0.4, 13.6, 0.32, 0.09, 0.86]),
    (0.200, [-4.4, -0.2, 13.7, 0.32, 0.03, 0.87]),
    (0.210, [-4.6, 0.0, 13.8, 0.33, -0.04, 0.88]),
    (0.220, [-4.8, 0.2, 14.0, 0.34, -0.10, 0.88]),
    (0.230, [-4.9, 0.4, 14.1, 0.35, -0.17, 0.88]),
    (0.240, [-5.0, 0.6, 14.2, 0.35, -0.24, 0.88]),
    (0.250, [-5.2, 0.8, 14.4, 0.35, -0.31, 0.87]),
    (0.260, [-5.3, 1.1, 14.5, 0.35, -0.38, 0.86]),
    (0.270, [-5.4, 1.4, 14.6, 0.35, -0.45, 0.85]),
    (0.280, [-5.5, 1.7, 14.8, 0.36, -0.51, 0.84]),
    (0.290, [-5.5, 2.0, 14.9, 0.36, -0.58, 0.82]),
    (0.300, [-5.6, 2.3, 15.1, 0.35, -0.64, 0.81]),
    (0.310, [-5.6, 2.6, 15.3, 0.35, -0.71, 0.79]),
    (0.320, [-5.6, 2.9, 15.5, 0.35, -0.77, 0.77]),
    (0.330, [-5.6, 3.2, 15.7, 0.34, -0.83, 0.76]),
];

/// The store release case (SI units).
#[derive(Clone, Debug, PartialEq)]
pub struct StoreSpec {
    pub mach: f64,
    pub pressure_pa: f64,
    pub temperature_k: f64,
    /// Release time: the end of the ejector stroke, s. Must be a published time.
    pub start_time_s: f64,
    pub end_time_s: f64,
    /// Background cell size, m; each refinement level halves it.
    pub background_cell_m: f64,
    /// Refinement levels: wing, pylon and store body, fins, and the box the store falls through.
    pub wing_level: u32,
    pub store_level: u32,
    pub fin_level: u32,
    pub path_level: u32,
    /// Largest Courant number of the released run.
    pub max_courant: f64,
    /// Iterations of the settling run (store held, local time stepping).
    pub settle_iterations: u32,
}

impl Default for StoreSpec {
    /// Mach 0.95 at 26 000 ft (standard atmosphere: 36.0 kPa, 236.6 K), released at 0.06 s and
    /// flown to 0.33 s, the end of the published path.
    fn default() -> Self {
        StoreSpec {
            mach: 0.95,
            pressure_pa: 36_040.0,
            temperature_k: 236.6,
            start_time_s: 0.06,
            end_time_s: 0.33,
            background_cell_m: 0.8,
            wing_level: 4,
            store_level: 5,
            fin_level: 6,
            path_level: 4,
            max_courant: 8.0,
            settle_iterations: 2000,
        }
    }
}

/// Gas constant (J/kg K) and ratio of specific heats of air.
const R_AIR: f64 = 287.05;
const GAMMA: f64 = 1.4;
/// Standard gravity, m/s2.
const G0: f64 = 9.80665;

/// A 3x3 matrix, row major.
type Mat = [[f64; 3]; 3];

fn mat_mul(a: &Mat, b: &Mat) -> Mat {
    let mut c = [[0.0; 3]; 3];
    for (i, row) in c.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    c
}

fn mat_vec(a: &Mat, v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| a[i][0] * v[0] + a[i][1] * v[1] + a[i][2] * v[2])
}

/// The half turn about the span axis that maps the published axes to ORION's: `(-X, Y, -Z)`.
const AXIS_MAP: Mat = [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]];

/// Body-to-aircraft rotation for yaw, pitch, roll (degrees), in the published axes (3-2-1).
fn euler_matrix(yaw_deg: f64, pitch_deg: f64, roll_deg: f64) -> Mat {
    let (sy, cy) = yaw_deg.to_radians().sin_cos();
    let (sp, cp) = pitch_deg.to_radians().sin_cos();
    let (sr, cr) = roll_deg.to_radians().sin_cos();
    [
        [cp * cy, sr * sp * cy - cr * sy, cr * sp * cy + sr * sy],
        [cp * sy, sr * sp * sy + cr * cy, cr * sp * sy - sr * cy],
        [-sp, sr * cp, cr * cp],
    ]
}

/// Yaw, pitch, roll (degrees) of a body-to-aircraft rotation in the published axes.
fn euler_angles(r: &Mat) -> [f64; 3] {
    [
        r[1][0].atan2(r[0][0]).to_degrees(),
        (-r[2][0]).clamp(-1.0, 1.0).asin().to_degrees(),
        r[2][1].atan2(r[2][2]).to_degrees(),
    ]
}

/// The store's rotation in ORION's axes for a published attitude.
fn orientation_for(yaw_deg: f64, pitch_deg: f64, roll_deg: f64) -> Mat {
    mat_mul(
        &mat_mul(&AXIS_MAP, &euler_matrix(yaw_deg, pitch_deg, roll_deg)),
        &AXIS_MAP,
    )
}

/// The published attitude of a rotation in ORION's axes.
fn attitude_of(q: &Mat) -> [f64; 3] {
    euler_angles(&mat_mul(&mat_mul(&AXIS_MAP, q), &AXIS_MAP))
}

/// Centre of gravity at carriage, ORION axes (m).
pub fn carriage_cg() -> [f64; 3] {
    [
        STORE_NOSE_X_M + STORE_CG_FROM_NOSE_M,
        PYLON_SPAN_M,
        -STORE_AXIS_DEPTH_M,
    ]
}

/// One published row at `t` (exact to the 0.01 s table).
fn row(table: &[(f64, [f64; 6]); 34], t: f64) -> Option<[f64; 6]> {
    table
        .iter()
        .find(|(rt, _)| (rt - t).abs() < 1e-6)
        .map(|(_, v)| *v)
}

/// The store's state at release, ORION axes: centre of gravity (m), rotation, velocity (m/s), and
/// angular velocity in the body frame (rad/s).
#[derive(Clone, Debug, PartialEq)]
pub struct ReleaseState {
    pub cg: [f64; 3],
    pub orientation: Mat,
    pub velocity: [f64; 3],
    pub body_rates: [f64; 3],
}

/// The published state at `t`, turned into ORION's axes.
pub fn release_state(t: f64) -> Option<ReleaseState> {
    let p = row(&REFERENCE_POSITION, t)?;
    let r = row(&REFERENCE_RATES, t)?;
    let c = carriage_cg();
    let d = mat_vec(&AXIS_MAP, [p[0] * FT, p[1] * FT, p[2] * FT]);
    Some(ReleaseState {
        cg: [c[0] + d[0], c[1] + d[1], c[2] + d[2]],
        orientation: orientation_for(p[3], p[4], p[5]),
        velocity: mat_vec(&AXIS_MAP, [r[0] * FT, r[1] * FT, r[2] * FT]),
        // The body axes map the same way as the aircraft axes.
        body_rates: mat_vec(&AXIS_MAP, [r[3], r[4], r[5]]),
    })
}

impl StoreSpec {
    pub fn speed_of_sound(&self) -> f64 {
        (GAMMA * R_AIR * self.temperature_k).sqrt()
    }
    pub fn velocity_m_s(&self) -> f64 {
        self.mach * self.speed_of_sound()
    }
    pub fn density_kg_m3(&self) -> f64 {
        self.pressure_pa / (R_AIR * self.temperature_k)
    }
    pub fn cell_m(&self, level: u32) -> f64 {
        self.background_cell_m / f64::from(1u32 << level)
    }
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !(self.mach > 0.3 && self.mach < 3.0) {
            out.push(
                ui_text::tr!("meshing.store_separation.the_mach_number_must_be_between").into(),
            );
        }
        if !(self.pressure_pa > 0.0 && self.temperature_k > 0.0) {
            out.push(
                ui_text::tr!("meshing.store_separation.the_pressure_and_temperature_must_be")
                    .into(),
            );
        }
        if release_state(self.start_time_s).is_none() {
            out.push(ui_text::tr!("meshing.store_separation.the_release_time_must_be_one").into());
        }
        if !(self.end_time_s > self.start_time_s && self.end_time_s <= 0.33 + 1e-9) {
            out.push(ui_text::tr!("meshing.store_separation.the_end_time_must_be_after").into());
        }
        if !(self.background_cell_m > 0.0 && self.max_courant > 0.0) || self.settle_iterations == 0
        {
            out.push(
                ui_text::tr!("meshing.store_separation.the_cell_size_courant_number_and").into(),
            );
        }
        let levels = [
            self.wing_level,
            self.store_level,
            self.fin_level,
            self.path_level,
        ];
        if levels.iter().any(|l| *l > 8) {
            out.push(
                ui_text::tr!("meshing.store_separation.refinement_levels_must_be_8_or").into(),
            );
        }
        out
    }
}

// ---------------------------------------------------------------------------------------------
// Surfaces

/// A closed surface made of triangles.
struct Shell {
    tris: Vec<[[f64; 3]; 3]>,
}

impl Shell {
    fn new() -> Self {
        Shell { tris: Vec::new() }
    }

    /// Joins consecutive closed rings (same point count) with quads; closes both ends with fans to
    /// their centroids, or to a single point when an end ring has one point.
    fn loft(&mut self, rings: &[Vec<[f64; 3]>]) {
        for w in rings.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if a.len() == 1 || b.len() == 1 {
                let (tip, ring, flip) = if a.len() == 1 {
                    (a[0], b, false)
                } else {
                    (b[0], a, true)
                };
                for i in 0..ring.len() {
                    let j = (i + 1) % ring.len();
                    if flip {
                        self.tris.push([tip, ring[j], ring[i]]);
                    } else {
                        self.tris.push([tip, ring[i], ring[j]]);
                    }
                }
                continue;
            }
            for i in 0..a.len() {
                let j = (i + 1) % a.len();
                self.tris.push([a[i], b[i], b[j]]);
                self.tris.push([a[i], b[j], a[j]]);
            }
        }
        for (ring, flip) in [(rings.first(), false), (rings.last(), true)] {
            let Some(ring) = ring.filter(|r| r.len() > 2) else {
                continue;
            };
            let n = ring.len() as f64;
            let c = [0, 1, 2].map(|k| ring.iter().map(|p| p[k]).sum::<f64>() / n);
            for i in 0..ring.len() {
                let j = (i + 1) % ring.len();
                if flip {
                    self.tris.push([c, ring[j], ring[i]]);
                } else {
                    self.tris.push([c, ring[i], ring[j]]);
                }
            }
        }
    }

    /// Turns every triangle so the normals point out (positive enclosed volume).
    fn orient_outward(&mut self) {
        let vol: f64 = self
            .tris
            .iter()
            .map(|[a, b, c]| {
                a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0])
            })
            .sum();
        if vol < 0.0 {
            for t in &mut self.tris {
                t.swap(1, 2);
            }
        }
    }

    #[cfg(test)]
    fn volume(&self) -> f64 {
        self.tris
            .iter()
            .map(|[a, b, c]| {
                (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]))
                    / 6.0
            })
            .sum()
    }
}

fn stl(name: &str, shells: &[Shell]) -> String {
    // not-ui-text: STL file syntax
    let mut s = format!("solid {name}\n");
    for shell in shells {
        for [a, b, c] in &shell.tris {
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-300);
            s.push_str(&format!(
                // not-ui-text: STL file syntax
                "facet normal {:e} {:e} {:e}\n outer loop\n",
                n[0] / l,
                n[1] / l,
                n[2] / l
            ));
            for p in [a, b, c] {
                s.push_str(&format!(
                    // not-ui-text: STL file syntax
                    "  vertex {:.7e} {:.7e} {:.7e}\n",
                    p[0], p[1], p[2]
                ));
            }
            // not-ui-text: STL file syntax
            s.push_str(" endloop\nendfacet\n");
        }
    }
    // not-ui-text: STL file syntax
    s.push_str(&format!("endsolid {name}\n"));
    s
}

/// NACA 64A010 half thickness at `x` (fraction of chord), as a fraction of chord.
fn naca_64a010(x: f64) -> f64 {
    let xp = 100.0 * x.clamp(0.0, 1.0);
    for w in NACA_64A010.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if xp <= x1 {
            // Round nose: interpolate in the square root of x over the first interval.
            if x0 == 0.0 {
                return y1 * (xp / x1).sqrt() / 100.0;
            }
            return (y0 + (y1 - y0) * (xp - x0) / (x1 - x0)) / 100.0;
        }
    }
    NACA_64A010[25].1 / 100.0
}

/// NACA four-digit symmetric half thickness (fraction of chord), closed trailing edge.
fn naca_four_digit(x: f64, t: f64) -> f64 {
    5.0 * t
        * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3)
            - 0.1036 * x.powi(4))
}

/// Chordwise stations, clustered at both ends.
fn stations(n: usize) -> Vec<f64> {
    (0..=n)
        .map(|i| 0.5 * (1.0 - (std::f64::consts::PI * i as f64 / n as f64).cos()))
        .collect()
}

/// A closed section loop: upper surface from the leading edge back, then the lower surface
/// forward, as `(chordwise fraction, half thickness sign)` points through `place`.
fn section<F: Fn(f64, f64) -> [f64; 3]>(
    n: usize,
    half: impl Fn(f64) -> f64,
    place: F,
) -> Vec<[f64; 3]> {
    let xs = stations(n);
    let mut ring = Vec::new();
    for &x in &xs {
        ring.push(place(x, half(x)));
    }
    for &x in xs.iter().rev().skip(1).take(xs.len() - 2) {
        ring.push(place(x, -half(x)));
    }
    ring
}

/// The wing, from just inside the root plane to the tip.
fn wing_shell() -> Shell {
    let mut s = Shell::new();
    let chord =
        |y: f64| WING_ROOT_CHORD_M - (WING_ROOT_CHORD_M - WING_TIP_CHORD_M) * y / WING_SEMI_SPAN_M;
    let rings: Vec<Vec<[f64; 3]>> = [-0.2, WING_SEMI_SPAN_M]
        .iter()
        .map(|&y| {
            let c = chord(y);
            // 45 degree leading edge: the local leading edge is at x = y.
            section(80, naca_64a010, |x, h| [y + c * x, y, c * h])
        })
        .collect();
    s.loft(&rings);
    s.orient_outward();
    s
}

/// The pylon: a thin symmetric section from the gap above the store up into the wing.
fn pylon_shell() -> Shell {
    let mut s = Shell::new();
    let bottom = -(STORE_AXIS_DEPTH_M - 0.5 * STORE_DIAMETER_M - PYLON_GAP_M);
    let t = PYLON_THICKNESS_M / PYLON_CHORD_M;
    let rings: Vec<Vec<[f64; 3]>> = [bottom, 0.0]
        .iter()
        .map(|&z| {
            section(
                40,
                |x| naca_four_digit(x, t),
                |x, h| {
                    [
                        PYLON_LE_X_M + PYLON_CHORD_M * x,
                        PYLON_SPAN_M + PYLON_CHORD_M * h,
                        z,
                    ]
                },
            )
        })
        .collect();
    s.loft(&rings);
    s.orient_outward();
    s
}

/// Store body radius at `s` from the nose: tangent-ogive nose 1.5 diameters long, cylinder, and a
/// boattail over the last 0.6 of the length behind 4.2 model inches down to 0.6 of the radius.
pub fn store_radius(s: f64) -> f64 {
    let r = 0.5 * STORE_DIAMETER_M;
    let nose = 1.5 * STORE_DIAMETER_M;
    let tail_start = 4.2 * MODEL_INCH_M;
    if s <= 0.0 {
        0.0
    } else if s < nose {
        // Tangent ogive of radius rho.
        let rho = (r * r + nose * nose) / (2.0 * r);
        let x = nose - s;
        (rho * rho - x * x).sqrt() - (rho - r)
    } else if s <= tail_start {
        r
    } else {
        let xi = ((s - tail_start) / (STORE_LENGTH_M - tail_start)).min(1.0);
        r - 0.4 * r * xi * xi
    }
}

/// Fins: root chord 1.3 model inches at a radius inside the boattail, tip chord 0.6 inches at a
/// radius of one diameter, trailing edges at the base, NACA 0008, in an X.
const FIN_ROOT_CHORD_M: f64 = 1.3 * MODEL_INCH_M;
const FIN_TIP_CHORD_M: f64 = 0.6 * MODEL_INCH_M;
const FIN_TIP_RADIUS_M: f64 = STORE_DIAMETER_M;

/// Points on the store in its body frame (ORION axes, `x` aft from the centre of gravity) are
/// placed by the release orientation about the release centre of gravity.
fn place(state: &ReleaseState, s: f64, r: f64, theta: f64) -> [f64; 3] {
    let b = [s - STORE_CG_FROM_NOSE_M, r * theta.cos(), r * theta.sin()];
    let g = mat_vec(&state.orientation, b);
    [state.cg[0] + g[0], state.cg[1] + g[1], state.cg[2] + g[2]]
}

fn store_body_shell(state: &ReleaseState) -> Shell {
    let mut s = Shell::new();
    let n_around = 64;
    let n_axial = 90;
    let mut rings = vec![vec![place(state, 0.0, 0.0, 0.0)]];
    for i in 1..=n_axial {
        // Cluster toward the nose, where the radius changes fastest.
        let f = i as f64 / n_axial as f64;
        let sx = STORE_LENGTH_M * (1.0 - (0.5 * std::f64::consts::PI * f).cos()).max(0.0) * 0.35
            + STORE_LENGTH_M * f * 0.65;
        let r = store_radius(sx);
        rings.push(
            (0..n_around)
                .map(|k| {
                    place(
                        state,
                        sx,
                        r,
                        2.0 * std::f64::consts::PI * k as f64 / n_around as f64,
                    )
                })
                .collect(),
        );
    }
    s.loft(&rings);
    s.orient_outward();
    s
}

fn fin_shells(state: &ReleaseState) -> Vec<Shell> {
    let root_r = 0.5 * store_radius(STORE_LENGTH_M);
    (0..4)
        .map(|k| {
            let theta = std::f64::consts::FRAC_PI_4 + std::f64::consts::FRAC_PI_2 * k as f64;
            let (st, ct) = theta.sin_cos();
            let mut s = Shell::new();
            let rings: Vec<Vec<[f64; 3]>> = [
                (root_r, FIN_ROOT_CHORD_M),
                (FIN_TIP_RADIUS_M, FIN_TIP_CHORD_M),
            ]
            .iter()
            .map(|&(r, c)| {
                let le = STORE_LENGTH_M - c;
                section(
                    30,
                    |x| naca_four_digit(x, 0.08),
                    |x, h| {
                        // Thickness is across the fin plane: the tangential direction.
                        let b = [
                            le + c * x - STORE_CG_FROM_NOSE_M,
                            r * ct - c * h * st,
                            r * st + c * h * ct,
                        ];
                        let g = mat_vec(&state.orientation, b);
                        [state.cg[0] + g[0], state.cg[1] + g[1], state.cg[2] + g[2]]
                    },
                )
            })
            .collect();
            s.loft(&rings);
            s.orient_outward();
            s
        })
        .collect()
}

/// The four surfaces at the release state: wing, pylon, store body and fins (ASCII STL).
pub fn surfaces(state: &ReleaseState) -> [(String, String); 4] {
    [
        ("wing".into(), stl("wing", &[wing_shell()])),
        ("pylon".into(), stl("pylon", &[pylon_shell()])),
        (
            "storeBody".into(),
            stl("storeBody", &[store_body_shell(state)]),
        ),
        ("storeFins".into(), stl("storeFins", &fin_shells(state))),
    ]
}

// ---------------------------------------------------------------------------------------------
// Case files

/// Domain, ORION axes (m): around the wing, the root on the symmetry plane `y = 0`.
const DOMAIN_MIN: [f64; 3] = [-8.0, 0.0, -9.6];
const DOMAIN_MAX: [f64; 3] = [16.0, 12.0, 6.4];

fn block_mesh(spec: &StoreSpec) -> String {
    let n = [0, 1, 2].map(|k| {
        ((DOMAIN_MAX[k] - DOMAIN_MIN[k]) / spec.background_cell_m)
            .round()
            .max(1.0) as u32
    });
    let (a, b) = (DOMAIN_MIN, DOMAIN_MAX);
    format!(
        "convertToMeters 1;\n\nvertices\n(\n    ({} {} {})\n    ({} {} {})\n    ({} {} {})\n    ({} {} {})\n    ({} {} {})\n    ({} {} {})\n    ({} {} {})\n    ({} {} {})\n);\n\nblocks\n(\n    hex (0 1 2 3 4 5 6 7) ({} {} {}) simpleGrading (1 1 1)\n);\n\nboundary\n(\n    farField\n    {{\n        type patch;\n        faces\n        (\n            (0 4 7 3)\n            (1 2 6 5)\n            (3 7 6 2)\n            (4 5 6 7)\n            (0 3 2 1)\n        );\n    }}\n    root\n    {{\n        type symmetryPlane;\n        faces ((0 1 5 4));\n    }}\n);\n",
        a[0], a[1], a[2], b[0], a[1], a[2], b[0], b[1], a[2], a[0], b[1], a[2],
        a[0], a[1], b[2], b[0], a[1], b[2], b[0], b[1], b[2], a[0], b[1], b[2],
        n[0], n[1], n[2]
    )
}

/// Merges the store body and fins into one `store` patch: the moving body.
fn create_patch_dict() -> String {
    "pointSync false;\n\npatches\n(\n    {\n        name store;\n        patchInfo { type wall; }\n        constructFrom patches;\n        patches (storeBody storeFins);\n    }\n);\n".into()
}

/// The box the store falls through, from the release to the end of the path with a margin.
fn path_box(spec: &StoreSpec) -> ([f64; 3], [f64; 3]) {
    let c = carriage_cg();
    let end = row(&REFERENCE_POSITION, spec.end_time_s)
        .or_else(|| row(&REFERENCE_POSITION, 0.33))
        .unwrap_or([0.0; 6]);
    let drop = end[2] * FT;
    let aft = -end[0] * FT;
    let m = 0.6 * STORE_DIAMETER_M;
    let half_span = FIN_TIP_RADIUS_M + m;
    (
        [
            STORE_NOSE_X_M - m,
            c[1] - half_span - 0.6 * end[1].abs() * FT,
            c[2] - drop - half_span,
        ],
        [
            STORE_NOSE_X_M + STORE_LENGTH_M + aft + m,
            c[1] + half_span + 0.6 * end[1].abs() * FT,
            c[2] + half_span,
        ],
    )
}

fn snappy_dict(spec: &StoreSpec) -> String {
    let (lo, hi) = path_box(spec);
    let w = spec.wing_level;
    let s = spec.store_level;
    let f = spec.fin_level;
    let p = spec.path_level;
    format!(
        "castellatedMesh true;\nsnap            true;\naddLayers       false;\n\ngeometry\n{{\n    wing.stl      {{ type triSurfaceMesh; name wing; }}\n    pylon.stl     {{ type triSurfaceMesh; name pylon; }}\n    storeBody.stl {{ type triSurfaceMesh; name storeBody; }}\n    storeFins.stl {{ type triSurfaceMesh; name storeFins; }}\n    path\n    {{\n        type searchableBox;\n        min ({} {} {});\n        max ({} {} {});\n    }}\n}}\n\ncastellatedMeshControls\n{{\n    maxLocalCells 4000000;\n    maxGlobalCells 12000000;\n    minRefinementCells 0;\n    maxLoadUnbalance 0.10;\n    nCellsBetweenLevels 3;\n    features ();\n    refinementSurfaces\n    {{\n        wing      {{ level ({w} {w}); patchInfo {{ type wall; }} }}\n        pylon     {{ level ({s} {s}); patchInfo {{ type wall; }} }}\n        storeBody {{ level ({s} {s}); patchInfo {{ type wall; }} }}\n        storeFins {{ level ({f} {f}); patchInfo {{ type wall; }} }}\n    }}\n    resolveFeatureAngle 30;\n    refinementRegions\n    {{\n        path {{ mode inside; levels ((1e15 {p})); }}\n    }}\n    locationInMesh ({} {} {});\n    allowFreeStandingZoneFaces true;\n}}\n\nsnapControls\n{{\n    nSmoothPatch 3;\n    tolerance 2.0;\n    nSolveIter 100;\n    nRelaxIter 5;\n    nFeatureSnapIter 10;\n    implicitFeatureSnap true;\n    explicitFeatureSnap false;\n    multiRegionFeatureSnap false;\n}}\n\naddLayersControls\n{{\n    relativeSizes true;\n    layers {{}}\n    expansionRatio 1.2;\n    finalLayerThickness 0.5;\n    minThickness 0.1;\n    nGrow 0;\n    featureAngle 60;\n    nRelaxIter 3;\n    nSmoothSurfaceNormals 1;\n    nSmoothNormals 3;\n    nSmoothThickness 10;\n    maxFaceThicknessRatio 0.5;\n    maxThicknessToMedialRatio 0.3;\n    minMedialAxisAngle 90;\n    nBufferCellsNoExtrude 0;\n    nLayerIter 50;\n}}\n\nmeshQualityControls\n{{\n    maxNonOrtho 65;\n    maxBoundarySkewness 20;\n    maxInternalSkewness 4;\n    maxConcave 80;\n    minVol 1e-13;\n    minTetQuality 1e-15;\n    minArea -1;\n    minTwist 0.02;\n    minDeterminant 0.001;\n    minFaceWeight 0.05;\n    minVolRatio 0.01;\n    minTriangleTwist -1;\n    nSmoothScale 4;\n    errorReduction 0.75;\n}}\n\nmergeTolerance 1e-6;\n",
        lo[0], lo[1], lo[2], hi[0], hi[1], hi[2],
        // A fluid point off every cell face: ahead of and outboard of the wing.
        DOMAIN_MIN[0] + 0.3137, 0.5 * DOMAIN_MAX[1] + 3.0371, 0.5 * (DOMAIN_MIN[2] + DOMAIN_MAX[2]) + 2.1129,
    )
}

fn fmt_vec(v: [f64; 3]) -> String {
    format!("({:.9e} {:.9e} {:.9e})", v[0], v[1], v[2])
}

fn fmt_mat(m: &Mat) -> String {
    format!(
        "({:.12e} {:.12e} {:.12e} {:.12e} {:.12e} {:.12e} {:.12e} {:.12e} {:.12e})",
        m[0][0], m[0][1], m[0][2], m[1][0], m[1][1], m[1][2], m[2][0], m[2][1], m[2][2]
    )
}

/// The store patch's motion entry: mass properties, release state, gravity.
fn store_motion(state: &ReleaseState) -> String {
    let inertia = [STORE_IXX_KG_M2, STORE_IYY_KG_M2, STORE_IYY_KG_M2];
    let pi = [0, 1, 2].map(|k| inertia[k] * state.body_rates[k]);
    format!(
        "        type            sixDoFRigidBodyDisplacement;\n        mass            {:.9e};\n        centreOfMass    {};\n        momentOfInertia {};\n        orientation     {};\n        velocity        {};\n        angularMomentum {};\n        g               (0 0 {:.6});\n        rho             rho;\n        report          on;\n        accelerationRelaxation 1;\n        solver          {{ type Newmark; }}\n        value           uniform (0 0 0);\n",
        STORE_MASS_KG,
        fmt_vec(state.cg),
        fmt_vec(inertia),
        fmt_mat(&state.orientation),
        fmt_vec(state.velocity),
        fmt_vec(pi),
        -G0
    )
}

fn time_name(t: f64) -> String {
    let s = format!("{t:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() {
        "0".into()
    } else {
        s.to_string()
    }
}

/// The settling run's controlDict: local time stepping, the store held. Part 1 (first-order
/// schemes) runs `settle_iterations`; part 2 (second-order) runs half as many again. The
/// pseudo-time stays below the release time so the released run starts from its own folder.
fn settle_control(spec: &StoreSpec, part: u32) -> String {
    let dt = settle_step(spec);
    format!(
        "application     rhoPimpleFoam;\nstartFrom       latestTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {:.9e};\ndeltaT          {dt:.9e};\nwriteControl    timeStep;\nwriteInterval   {};\npurgeWrite      2;\nwriteFormat     ascii;\nwritePrecision  10;\ntimeFormat      general;\ntimePrecision   10;\nrunTimeModifiable true;\n",
        settle_end(spec, part),
        (spec.settle_iterations / 4).max(1),
    )
}

fn settle_step(spec: &StoreSpec) -> f64 {
    0.5 * spec.start_time_s / f64::from(spec.settle_iterations)
}

/// End of settling part 1 or 2 (pseudo-time).
fn settle_end(spec: &StoreSpec, part: u32) -> f64 {
    let n = f64::from(spec.settle_iterations);
    settle_step(spec) * if part == 1 { n } else { 1.5 * n }
}

fn release_control(spec: &StoreSpec) -> String {
    let dt = 0.2 * spec.cell_m(spec.fin_level) / (spec.velocity_m_s() + spec.speed_of_sound());
    format!(
        "application     rhoPimpleFoam;\nstartFrom       latestTime;\nstartTime       {};\nstopAt          endTime;\nendTime         {};\ndeltaT          {dt:.6e};\nadjustTimeStep  yes;\nmaxCo           {};\nmaxDeltaT       1e-4;\nwriteControl    adjustableRunTime;\nwriteInterval   0.01;\nwriteFormat     ascii;\nwritePrecision  10;\ntimeFormat      general;\ntimePrecision   10;\nrunTimeModifiable true;\n\nfunctions\n{{\n    storeForces\n    {{\n        type            forces;\n        libs            (forces);\n        patches         (store);\n        rho             rho;\n        CofR            {};\n        writeControl    timeStep;\n        writeInterval   1;\n    }}\n}}\n",
        time_name(spec.start_time_s),
        time_name(spec.end_time_s),
        spec.max_courant,
        fmt_vec(release_state(spec.start_time_s).map(|s| s.cg).unwrap_or(carriage_cg())),
    )
}

/// Upwind schemes for the first settling part: on the full mesh the second-order schemes
/// diverge within ten iterations of the uniform start, from the settled first-order flow they do
/// not.
fn fv_schemes(local_time_stepping: bool, second_order: bool) -> String {
    // not-ui-text-block: OpenFOAM fvSchemes text
    let text = format!(
        "ddtSchemes\n{{\n    default         {};\n}}\n\ngradSchemes\n{{\n    default         Gauss linear;\n    limited         cellLimited Gauss linear 1;\n    grad(U)         $limited;\n    grad(e)         $limited;\n}}\n\ndivSchemes\n{{\n    default         none;\n    div(phi,U)      Gauss linearUpwindV grad(U);\n    div(phi,e)      Gauss linearUpwind grad(e);\n    div(phi,K)      Gauss limitedLinear 1;\n    div(phiv,p)     Gauss limitedLinear 1;\n    div(phid,p)     Gauss limitedLinear 1;\n    div(meshPhi,p)  Gauss linear;\n    div(((rho*nuEff)*dev2(T(grad(U))))) Gauss linear;\n}}\n\nlaplacianSchemes\n{{\n    default         Gauss linear limited 0.5;\n}}\n\ninterpolationSchemes\n{{\n    default         linear;\n}}\n\nsnGradSchemes\n{{\n    default         limited 0.5;\n}}\n\nwallDist\n{{\n    method meshWave;\n}}\n",
        if local_time_stepping { "localEuler" } else { "Euler" }
    );
    if second_order {
        text
    } else {
        text.replace("Gauss linearUpwindV grad(U)", "Gauss upwind")
            .replace("Gauss linearUpwind grad(e)", "Gauss upwind")
            .replace(
                "div(phi,K)      Gauss limitedLinear 1",
                "div(phi,K)      Gauss upwind",
            )
            .replace(
                "div(phid,p)     Gauss limitedLinear 1",
                "div(phid,p)     Gauss upwind",
            )
    }
}

/// Local Courant number of the settling run: 1 diverges from the uniform start at Mach 0.95 on
/// v2406, 0.3 does not.
const SETTLE_COURANT: f64 = 0.3;

fn fv_solution(local_time_stepping: bool) -> String {
    let pimple = if local_time_stepping {
        format!(
            "PIMPLE\n{{\n    momentumPredictor yes;\n    transonic       yes;\n    nOuterCorrectors 1;\n    nCorrectors     3;\n    nNonOrthogonalCorrectors 1;\n    maxCo           {};\n    rDeltaTSmoothingCoeff 0.5;\n    rDeltaTDampingCoeff 0.5;\n    maxDeltaT       1;\n}}\n",
            SETTLE_COURANT
        )
    } else {
        "PIMPLE\n{\n    momentumPredictor yes;\n    transonic       yes;\n    nOuterCorrectors 3;\n    nCorrectors     2;\n    nNonOrthogonalCorrectors 1;\n    moveMeshOuterCorrectors no;\n    correctPhi      no;\n    checkMeshCourantNo yes;\n}\n".to_string()
    };
    format!(
        "solvers\n{{\n    \"rho.*\"\n    {{\n        solver          diagonal;\n    }}\n    \"p.*\"\n    {{\n        solver          PBiCGStab;\n        preconditioner  DILU;\n        tolerance       1e-8;\n        relTol          0.01;\n    }}\n    \"pFinal\"\n    {{\n        $p;\n        relTol          0;\n    }}\n    \"(U|e).*\"\n    {{\n        solver          PBiCGStab;\n        preconditioner  DILU;\n        tolerance       1e-9;\n        relTol          0.01;\n    }}\n    \"(U|e)Final\"\n    {{\n        $U;\n        relTol          0;\n    }}\n    cellDisplacement\n    {{\n        solver          GAMG;\n        smoother        GaussSeidel;\n        tolerance       1e-7;\n        relTol          0;\n    }}\n}}\n\n{pimple}\nrelaxationFactors\n{{\n    equations\n    {{\n        \".*\"            1;\n    }}\n}}\n"
    )
}

fn thermo() -> String {
    format!(
        "thermoType\n{{\n    type            hePsiThermo;\n    mixture         pureMixture;\n    transport       const;\n    thermo          hConst;\n    equationOfState perfectGas;\n    specie          specie;\n    energy          sensibleInternalEnergy;\n}}\n\nmixture\n{{\n    specie\n    {{\n        molWeight       {:.6};\n    }}\n    thermodynamics\n    {{\n        Cp              {:.6};\n        Hf              0;\n    }}\n    transport\n    {{\n        // Inviscid (Euler) flow.\n        mu              0;\n        Pr              0.71;\n    }}\n}}\n",
        8_314.462_618 / R_AIR,
        GAMMA * R_AIR / (GAMMA - 1.0),
    )
}

fn fields(dir: &Path, time: &str, spec: &StoreSpec, moving: bool) -> Result<(), String> {
    let u = spec.velocity_m_s();
    let walls_u = if moving {
        // not-ui-text: OpenFOAM dictionary text
        "movingWallVelocity; value uniform (0 0 0)"
    } else {
        "slip"
    };
    write(
        dir,
        &format!("{time}/U"),
        "volVectorField",
        &format!(
            "dimensions      [0 1 -1 0 0 0 0];\ninternalField   uniform ({u:.6} 0 0);\nboundaryField\n{{\n    farField\n    {{\n        type            freestreamVelocity;\n        freestreamValue uniform ({u:.6} 0 0);\n        value           uniform ({u:.6} 0 0);\n    }}\n    root\n    {{\n        type            symmetryPlane;\n    }}\n    \"(wing|pylon)\"\n    {{\n        type            slip;\n    }}\n    store\n    {{\n        type            {walls_u};\n    }}\n}}\n"
        ),
    )?;
    write(
        dir,
        &format!("{time}/p"),
        "volScalarField",
        &format!(
            "dimensions      [1 -1 -2 0 0 0 0];\ninternalField   uniform {p:.6};\nboundaryField\n{{\n    farField\n    {{\n        type            freestreamPressure;\n        freestreamValue uniform {p:.6};\n        supersonic      false;\n        value           uniform {p:.6};\n    }}\n    root\n    {{\n        type            symmetryPlane;\n    }}\n    \"(wing|pylon|store)\"\n    {{\n        type            zeroGradient;\n    }}\n}}\n",
            p = spec.pressure_pa
        ),
    )?;
    write(
        dir,
        &format!("{time}/T"),
        "volScalarField",
        &format!(
            "dimensions      [0 0 0 1 0 0 0];\ninternalField   uniform {t:.6};\nboundaryField\n{{\n    farField\n    {{\n        type            inletOutlet;\n        inletValue      uniform {t:.6};\n        value           uniform {t:.6};\n    }}\n    root\n    {{\n        type            symmetryPlane;\n    }}\n    \"(wing|pylon|store)\"\n    {{\n        type            zeroGradient;\n    }}\n}}\n",
            t = spec.temperature_k
        ),
    )
}

/// The record of what the case was written for, read back by the release and the report.
pub const SPEC_FILE: &str = "constant/storeRelease";

fn spec_text(spec: &StoreSpec) -> String {
    format!(
        "// ORION: store release case (Eglin wing, pylon and finned store)\nmach {}\npressure {}\ntemperature {}\nstart {}\nend {}\ncell {}\nlevels {} {} {} {}\ncourant {}\nsettle {}\n",
        spec.mach,
        spec.pressure_pa,
        spec.temperature_k,
        spec.start_time_s,
        spec.end_time_s,
        spec.background_cell_m,
        spec.wing_level,
        spec.store_level,
        spec.fin_level,
        spec.path_level,
        spec.max_courant,
        spec.settle_iterations
    )
}

/// Reads the spec record back.
pub fn read_spec(dir: &Path) -> Result<StoreSpec, String> {
    let text = std::fs::read_to_string(dir.join(SPEC_FILE)).map_err(|_| {
        ui_text::tr!("meshing.store_separation.this_folder_has_no_orion_store").to_string()
    })?;
    let mut spec = StoreSpec::default();
    for line in text.lines() {
        let mut it = line.split_whitespace();
        let key = it.next().unwrap_or("");
        let nums: Vec<f64> = it.filter_map(|s| s.parse().ok()).collect();
        let first = nums.first().copied();
        match (key, first) {
            ("mach", Some(v)) => spec.mach = v,
            ("pressure", Some(v)) => spec.pressure_pa = v,
            ("temperature", Some(v)) => spec.temperature_k = v,
            ("start", Some(v)) => spec.start_time_s = v,
            ("end", Some(v)) => spec.end_time_s = v,
            ("cell", Some(v)) => spec.background_cell_m = v,
            ("courant", Some(v)) => spec.max_courant = v,
            ("settle", Some(v)) => spec.settle_iterations = v as u32,
            ("levels", _) if nums.len() == 4 => {
                spec.wing_level = nums[0] as u32;
                spec.store_level = nums[1] as u32;
                spec.fin_level = nums[2] as u32;
                spec.path_level = nums[3] as u32;
            }
            _ => {}
        }
    }
    Ok(spec)
}

/// Writes the settling stage of the case into `dir`: surfaces, meshing dictionaries, a held store,
/// local time stepping. Mesh with `blockMesh`, `snappyHexMesh -overwrite`, `createPatch
/// -overwrite`, then run `rhoPimpleFoam`. Nothing is written on invalid input.
pub fn write_store_case(dir: &Path, spec: &StoreSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let state = release_state(spec.start_time_s).ok_or_else(|| {
        vec![ui_text::tr!("meshing.store_separation.no_published_state_at_the_release").to_string()]
    })?;
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    for (name, text) in surfaces(&state) {
        one(write_raw(
            dir,
            &format!("constant/triSurface/{name}.stl"),
            &text,
        ))?;
    }
    one(write(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &block_mesh(spec),
    ))?;
    one(write(
        dir,
        "system/snappyHexMeshDict",
        "dictionary",
        &snappy_dict(spec),
    ))?;
    one(write(
        dir,
        "system/createPatchDict",
        "dictionary",
        &create_patch_dict(),
    ))?;
    one(write(
        dir,
        "system/meshQualityDict",
        "dictionary",
        "#includeEtc \"caseDicts/meshQualityDict\"\n",
    ))?;
    one(write(
        dir,
        "system/controlDict",
        "dictionary",
        &settle_control(spec, 1),
    ))?;
    one(write(
        dir,
        "system/fvSchemes",
        "dictionary",
        &fv_schemes(true, false),
    ))?;
    one(write(
        dir,
        "system/fvSolution",
        "dictionary",
        &fv_solution(true),
    ))?;
    one(write(
        dir,
        "system/decomposeParDict",
        "dictionary",
        "numberOfSubdomains 4;\nmethod          scotch;\n",
    ))?;
    one(write(
        dir,
        "constant/thermophysicalProperties",
        "dictionary",
        &thermo(),
    ))?;
    one(write(
        dir,
        "constant/momentumTransport",
        "dictionary",
        "simulationType laminar;\n",
    ))?;
    one(write(
        dir,
        "constant/turbulenceProperties",
        "dictionary",
        "simulationType laminar;\n",
    ))?;
    one(write(
        dir,
        "constant/dynamicMeshDict",
        "dictionary",
        "dynamicFvMesh   staticFvMesh;\n",
    ))?;
    one(fields(dir, "0", spec, false))?;
    one(write_raw(dir, SPEC_FILE, &spec_text(spec)))?;
    Ok(())
}

/// The newest time folder below the release time: the settled flow.
fn settled_time(dir: &Path, start: f64) -> Option<(f64, PathBuf)> {
    let mut best: Option<(f64, PathBuf)> = None;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(t) = name.parse::<f64>() else { continue };
        if t > 0.0
            && t < start - 1e-9
            && e.path().join("p").is_file()
            && best.as_ref().is_none_or(|b| t > b.0)
        {
            best = Some((t, e.path()));
        }
    }
    best
}

/// What `start_release` did.
#[derive(Clone, Debug, PartialEq)]
pub enum ReleaseStep {
    /// The first-order settling part was done; the case now settles with second-order schemes.
    SecondOrderSettle,
    /// The store is released.
    Released(StoreSpec),
}

/// Moves a settled case on. After the first settling part, switches to the second-order part.
/// After the second, copies the settled flow into the release-time folder, writes the store's
/// motion (its published state at release), and switches the solver to time-accurate steps on a
/// moving mesh. Run `rhoPimpleFoam` after either step.
pub fn start_release(dir: &Path) -> Result<ReleaseStep, String> {
    let spec = read_spec(dir)?;
    if !dir.join("constant/polyMesh/boundary").is_file() {
        return Err(ui_text::tr!("meshing.store_separation.the_case_has_no_mesh_yet").into());
    }
    let boundary =
        std::fs::read_to_string(dir.join("constant/polyMesh/boundary")).unwrap_or_default();
    if !boundary.contains("store") || boundary.contains("storeBody") {
        return Err(ui_text::tr!("meshing.store_separation.the_mesh_has_no_single_store").into());
    }
    let (t, settled) = settled_time(dir, spec.start_time_s).ok_or(ui_text::tr!(
        "meshing.store_separation.the_case_has_no_settled_flow"
    ))?;
    let eps = 0.25 * settle_step(&spec);
    if t < settle_end(&spec, 1) - eps {
        return Err(
            ui_text::tr!("meshing.store_separation.the_first_settling_part_has_not").into(),
        );
    }
    if t < settle_end(&spec, 2) - eps {
        let schemes = std::fs::read_to_string(dir.join("system/fvSchemes")).unwrap_or_default();
        if schemes.contains("linearUpwindV") {
            return Err(
                ui_text::tr!("meshing.store_separation.the_second_settling_part_has_not").into(),
            );
        }
        write(
            dir,
            "system/controlDict",
            "dictionary",
            &settle_control(&spec, 2),
        )?;
        write(
            dir,
            "system/fvSchemes",
            "dictionary",
            &fv_schemes(true, true),
        )?;
        return Ok(ReleaseStep::SecondOrderSettle);
    }
    let start = time_name(spec.start_time_s);
    let state = release_state(spec.start_time_s).ok_or(ui_text::tr!(
        "meshing.store_separation.no_published_state_at_the_release"
    ))?;
    fields(dir, &start, &spec, true)?;
    // The settled internal fields replace the uniform ones.
    for name in ["U", "p", "T"] {
        let settled_text = std::fs::read_to_string(settled.join(name)).map_err(|_| {
            ui_text::tr!(
                "meshing.store_separation.the_settled_flow_has_no_field",
                name = name
            )
        })?;
        let new_text =
            std::fs::read_to_string(dir.join(&start).join(name)).map_err(|e| e.to_string())?;
        let merged = splice_internal(&new_text, &settled_text).ok_or_else(|| {
            ui_text::tr!(
                "meshing.store_separation.could_not_read_the_settled_field",
                name = name
            )
        })?;
        write_raw(dir, &format!("{start}/{name}"), &merged)?;
    }
    write(
        dir,
        &format!("{start}/pointDisplacement"),
        "pointVectorField",
        &format!(
            "dimensions      [0 1 0 0 0 0 0];\ninternalField   uniform (0 0 0);\nboundaryField\n{{\n    \"(farField|wing|pylon)\"\n    {{\n        type            fixedValue;\n        value           uniform (0 0 0);\n    }}\n    root\n    {{\n        type            symmetryPlane;\n    }}\n    store\n    {{\n{}    }}\n}}\n",
            store_motion(&state)
        ),
    )?;
    write(
        dir,
        "constant/dynamicMeshDict",
        "dictionary",
        "dynamicFvMesh   dynamicMotionSolverFvMesh;\nmotionSolverLibs (fvMotionSolvers sixDoFRigidBodyMotion);\nmotionSolver    displacementLaplacian;\ndisplacementLaplacianCoeffs\n{\n    diffusivity     inverseDistance (store pylon wing);\n}\n",
    )?;
    write(
        dir,
        "system/controlDict",
        "dictionary",
        &release_control(&spec),
    )?;
    write(
        dir,
        "system/fvSchemes",
        "dictionary",
        &fv_schemes(false, true),
    )?;
    write(dir, "system/fvSolution", "dictionary", &fv_solution(false))?;
    Ok(ReleaseStep::Released(spec))
}

/// Replaces the `internalField` entry of `target` with the one in `source`.
fn splice_internal(target: &str, source: &str) -> Option<String> {
    let span = |t: &str| -> Option<(usize, usize)> {
        let a = t.find("internalField")?;
        let rest = &t[a..];
        let b = if rest
            .trim_start_matches("internalField")
            .trim_start()
            .starts_with("uniform")
        {
            a + rest.find(';')? + 1
        } else {
            // A list: ends at the closing parenthesis followed by ';'.
            a + rest
                .find(")\n;")
                .map(|i| i + 3)
                .or_else(|| rest.find(");").map(|i| i + 2))?
        };
        Some((a, b))
    };
    let (ta, tb) = span(target)?;
    let (sa, sb) = span(source)?;
    Some(format!(
        "{}{}{}",
        &target[..ta],
        &source[sa..sb],
        &target[tb..]
    ))
}

// ---------------------------------------------------------------------------------------------
// Report

/// One written state of the store: time, centre of gravity (ORION axes, m), rotation.
#[derive(Clone, Debug, PartialEq)]
pub struct StoreSample {
    pub time_s: f64,
    pub cg: [f64; 3],
    pub orientation: Mat,
}

/// Reads the motion state the store patch writes into `pointDisplacement`. The body's centre of
/// rotation starts at its centre of mass and moves with it; the `centreOfMass` entry keeps the
/// starting value.
pub fn parse_motion(text: &str) -> Option<([f64; 3], Mat)> {
    let store = text.find("    store\n").map(|i| &text[i..])?;
    let vals = |key: &str| -> Option<Vec<f64>> {
        let i = store.find(&format!("\n        {key} "))?;
        let line = store[i + 1..].lines().next()?;
        let v: Vec<f64> = line
            .replace(['(', ')', ';'], " ")
            .split_whitespace()
            .skip(1)
            .filter_map(|s| s.parse().ok())
            .collect();
        Some(v)
    };
    let c = vals("centreOfRotation")?;
    let q = vals("orientation")?;
    (c.len() == 3 && q.len() == 9).then(|| {
        (
            [c[0], c[1], c[2]],
            [[q[0], q[1], q[2]], [q[3], q[4], q[5]], [q[6], q[7], q[8]]],
        )
    })
}

/// Every written state from the release on, in time order; from the first processor folder when
/// the run was parallel and not reconstructed (every processor writes the same store state).
pub fn read_samples(dir: &Path, start: f64) -> Vec<StoreSample> {
    let here = read_samples_in(dir, start);
    if here.len() > 1 {
        return here;
    }
    let parallel = read_samples_in(&dir.join("processor0"), start);
    if parallel.len() > here.len() {
        parallel
    } else {
        here
    }
}

fn read_samples_in(dir: &Path, start: f64) -> Vec<StoreSample> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(t) = name.parse::<f64>() else { continue };
        if t < start - 1e-9 {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(e.path().join("pointDisplacement")) else {
            continue;
        };
        if let Some((cg, orientation)) = parse_motion(&text) {
            out.push(StoreSample {
                time_s: t,
                cg,
                orientation,
            });
        }
    }
    out.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));
    out
}

/// One compared time: the computed and published displacement from carriage (ft, published axes)
/// and attitude (degrees).
#[derive(Clone, Debug, PartialEq)]
pub struct PathPoint {
    pub time_s: f64,
    pub computed: [f64; 6],
    pub published: [f64; 6],
    /// Distance between the two centres of gravity, ft.
    pub miss_ft: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoreResult {
    pub points: Vec<PathPoint>,
    /// The published centre-of-gravity travel from release to the last compared time, ft.
    pub travel_ft: f64,
    /// Largest miss over the travel, percent.
    pub path_error_percent: f64,
    /// The same measure for a store with no aerodynamic forces.
    pub gravity_only_error_percent: f64,
}

impl StoreResult {
    pub fn passes(&self) -> bool {
        self.path_error_percent <= TOLERANCE_PERCENT
    }
}

/// Displacement from carriage (ft) and attitude (degrees), published axes.
fn published_frame(cg: [f64; 3], q: &Mat) -> [f64; 6] {
    let c = carriage_cg();
    let d = mat_vec(&AXIS_MAP, [cg[0] - c[0], cg[1] - c[1], cg[2] - c[2]]);
    let a = attitude_of(q);
    [d[0] / FT, d[1] / FT, d[2] / FT, a[0], a[1], a[2]]
}

/// Linear interpolation of the samples at `t`.
fn sample_at(samples: &[StoreSample], t: f64) -> Option<([f64; 3], Mat)> {
    let i = samples.iter().position(|s| s.time_s >= t - 1e-9)?;
    let b = &samples[i];
    if (b.time_s - t).abs() < 1e-9 || i == 0 {
        return ((b.time_s - t).abs() < 1e-6).then_some((b.cg, b.orientation));
    }
    let a = &samples[i - 1];
    let w = (t - a.time_s) / (b.time_s - a.time_s);
    let cg = [0, 1, 2].map(|k| a.cg[k] + w * (b.cg[k] - a.cg[k]));
    let mut q = a.orientation;
    for (r, row) in q.iter_mut().enumerate() {
        for (c, v) in row.iter_mut().enumerate() {
            *v += w * (b.orientation[r][c] - a.orientation[r][c]);
        }
    }
    Some((cg, q))
}

/// Gravity-only path from the published release state (ft, published axes, `Z` down).
fn gravity_only(start: f64, t: f64) -> Option<[f64; 3]> {
    let p = row(&REFERENCE_POSITION, start)?;
    let v = row(&REFERENCE_RATES, start)?;
    let tau = t - start;
    let g_ft = G0 / FT;
    Some([
        p[0] + v[0] * tau,
        p[1] + v[1] * tau,
        p[2] + v[2] * tau + 0.5 * g_ft * tau * tau,
    ])
}

fn distance(a: &[f64], b: &[f64]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Compares written samples with the published path at every published time after the release
/// that the run reached.
pub fn compare_path(samples: &[StoreSample], start: f64) -> Result<StoreResult, String> {
    let p0 = row(&REFERENCE_POSITION, start).ok_or(ui_text::tr!(
        "meshing.store_separation.no_published_state_at_the_release"
    ))?;
    let mut points = Vec::new();
    for (t, published) in REFERENCE_POSITION.iter().filter(|(t, _)| *t > start + 1e-9) {
        let Some((cg, q)) = sample_at(samples, *t) else {
            continue;
        };
        let computed = published_frame(cg, &q);
        points.push(PathPoint {
            time_s: *t,
            computed,
            published: *published,
            miss_ft: distance(&computed, published),
        });
    }
    let last = points.last().ok_or(ui_text::tr!(
        "meshing.store_separation.the_run_has_written_no_store"
    ))?;
    let travel_ft = distance(&last.published, &p0);
    let path_error_percent =
        100.0 * points.iter().map(|p| p.miss_ft).fold(0.0, f64::max) / travel_ft;
    let gravity_only_error_percent = 100.0
        * points
            .iter()
            .filter_map(|p| gravity_only(start, p.time_s).map(|g| distance(&g, &p.published)))
            .fold(0.0, f64::max)
        / travel_ft;
    Ok(StoreResult {
        points,
        travel_ft,
        path_error_percent,
        gravity_only_error_percent,
    })
}

/// Reads a released run and compares the store path with the published one.
pub fn store_report(dir: &Path) -> Result<StoreResult, String> {
    let spec = read_spec(dir)?;
    let samples = read_samples(dir, spec.start_time_s);
    compare_path(&samples, spec.start_time_s)
}

/// The settled-flow header text, for a quick check that the solver wrote the store patch.
pub fn describe(spec: &StoreSpec) -> String {
    ui_text::tr!(
        "meshing.store_separation.eglin_store_release_mach_pa_k",
        mach = format!("{:.2}", spec.mach),
        pressure_pa = format!("{:.0}", spec.pressure_pa),
        temperature_k = format!("{:.1}", spec.temperature_k),
        velocity_m_s = format!("{:.0}", spec.velocity_m_s()),
        start_time_s = time_name(spec.start_time_s),
        end_time_s = time_name(spec.end_time_s)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_state_maps_the_published_axes() {
        let s = release_state(0.06).unwrap();
        let c = carriage_cg();
        // Published Z 0.38 ft down is ORION z down by 0.38 ft; W 11.7 ft/s down.
        assert!((s.cg[2] - (c[2] - 0.38 * FT)).abs() < 1e-9);
        assert!((s.velocity[2] + 11.7 * FT).abs() < 1e-9);
        assert!((s.cg[0] - (c[0] + 0.03 * FT)).abs() < 1e-9);
        // The rotation is proper and reads back as the published attitude.
        let a = attitude_of(&s.orientation);
        assert!(
            (a[0] - 0.75).abs() < 1e-9 && (a[1] - 1.78).abs() < 1e-9 && (a[2] - 0.70).abs() < 1e-9
        );
        // Positive published pitch (nose up) raises ORION's nose: the nose is ahead (-x) and up.
        let q = orientation_for(0.0, 10.0, 0.0);
        let nose = mat_vec(&q, [-1.0, 0.0, 0.0]);
        assert!(nose[2] > 0.1);
    }

    #[test]
    fn surfaces_are_closed_and_outward() {
        let s = release_state(0.06).unwrap();
        let body = store_body_shell(&s);
        let r = 0.5 * STORE_DIAMETER_M;
        // Between a cylinder of the same length and half of it.
        let v = body.volume();
        let cyl = std::f64::consts::PI * r * r * STORE_LENGTH_M;
        assert!(v > 0.5 * cyl && v < cyl, "store volume {v}");
        assert!(wing_shell().volume() > 0.0);
        assert!(pylon_shell().volume() > 0.0);
        for f in fin_shells(&s) {
            assert!(f.volume() > 0.0);
        }
        // Thickness table: 10 percent thick at 40 percent chord.
        assert!((naca_64a010(0.4) - 0.05002).abs() < 1e-9);
        assert!((store_radius(STORE_LENGTH_M) - 0.6 * r).abs() < 1e-9);
    }

    #[test]
    fn gravity_only_misses_the_published_path() {
        // Samples from the gravity-only path itself compare at that path's error.
        let mut samples = Vec::new();
        let c = carriage_cg();
        for i in 6..=33 {
            let t = i as f64 * 0.01;
            let g = gravity_only(0.06, t).unwrap();
            let d = mat_vec(&AXIS_MAP, [g[0] * FT, g[1] * FT, g[2] * FT]);
            samples.push(StoreSample {
                time_s: t,
                cg: [c[0] + d[0], c[1] + d[1], c[2] + d[2]],
                orientation: orientation_for(0.0, 0.0, 0.0),
            });
        }
        let r = compare_path(&samples, 0.06).unwrap();
        assert_eq!(r.points.len(), 27);
        assert!((r.path_error_percent - r.gravity_only_error_percent).abs() < 1e-9);
        assert!(
            r.gravity_only_error_percent > 1.5 * TOLERANCE_PERCENT,
            "{}",
            r.gravity_only_error_percent
        );
        assert!(!r.passes());
        // The published path compared with itself passes exactly.
        let exact: Vec<StoreSample> = REFERENCE_POSITION
            .iter()
            .filter(|(t, _)| *t >= 0.06 - 1e-9)
            .map(|(t, p)| {
                let d = mat_vec(&AXIS_MAP, [p[0] * FT, p[1] * FT, p[2] * FT]);
                StoreSample {
                    time_s: *t,
                    cg: [c[0] + d[0], c[1] + d[1], c[2] + d[2]],
                    orientation: orientation_for(p[3], p[4], p[5]),
                }
            })
            .collect();
        let r = compare_path(&exact, 0.06).unwrap();
        assert!(r.path_error_percent < 1e-9 && r.passes());
        assert!((r.travel_ft - 3.85).abs() < 0.01, "{}", r.travel_ft);
    }

    #[test]
    fn motion_state_parses_and_refusals_name_the_fix() {
        let text = "boundaryField\n{\n    store\n    {\n        type            sixDoFRigidBodyDisplacement;\n        centreOfRotation (4.27 3.29 -0.93);\n        centreOfMass    (4.0 3.0 -0.5);\n        orientation     (1 0 0 0 1 0 0 0 1);\n    }\n}\n";
        let (c, q) = parse_motion(text).unwrap();
        assert_eq!(c, [4.27, 3.29, -0.93]);
        assert_eq!(q[2][2], 1.0);
        let bad = StoreSpec {
            start_time_s: 0.065,
            ..StoreSpec::default()
        };
        assert!(bad.problems().iter().any(|p| p.contains("published times")));
        let bad = StoreSpec {
            end_time_s: 0.5,
            ..StoreSpec::default()
        };
        assert!(bad.problems().iter().any(|p| p.contains("0.33 s")));
        assert!(StoreSpec::default().problems().is_empty());
        let spliced = splice_internal(
            "a\ninternalField   uniform 1;\nb",
            "x\ninternalField   nonuniform List<scalar> \n2\n(\n1\n2\n)\n;\ny",
        )
        .unwrap();
        assert!(spliced.contains("List<scalar>") && spliced.ends_with("\nb"));
    }
}
