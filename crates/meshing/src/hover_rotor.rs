//! ADV-18: a hovering rotor against published data. The reference is the Caradonna-Tung model
//! rotor (NASA TM 81232, Caradonna and Tung, "Experimental and analytical studies of a model
//! helicopter rotor in hover", NTRS 19820004169): two untwisted, untapered NACA 0012 blades of
//! aspect ratio 6, radius 1.143 m, chord 0.1905 m, half a degree of precone, 8 degrees collective
//! pitch, turning at 1250 rpm (tip Mach number 0.439). The report gives the thrust coefficient
//! `CT = T / (rho pi R^2 (Omega R)^2)` measured at that collective setting at four rotor speeds.
//!
//! The case is a steady multiple-reference-frame run: the blades are written as closed STL
//! surfaces (`blade1`, `blade2`), `snappyHexMesh` meshes a box around them with a rotating
//! cylinder of cells (`MRFProperties`), and `simpleFoam` with `kOmegaSST` and wall functions
//! solves it. One `<blade>_forces` function object per blade lets `orion rotor-performance` and
//! `orion hover-rotor --report` read thrust and torque.

use crate::case_io::write;
use std::f64::consts::PI;
use std::path::Path;

/// The rotor and the numerical settings of its case (SI units, kinematic solver).
#[derive(Clone, Debug, PartialEq)]
pub struct HoverSpec {
    pub radius_m: f64,
    pub chord_m: f64,
    /// Inner end of the blade, as a fraction of the radius.
    pub root_fraction: f64,
    pub blades: u32,
    pub collective_deg: f64,
    pub precone_deg: f64,
    pub rpm: f64,
    pub air_density_kg_m3: f64,
    pub nu_m2_s: f64,
    /// Refinement level of the blade surface (the background cell is `0.2187 R`, halved per
    /// level): 5 gives about 24 cells over the chord.
    pub surface_level: u32,
    /// Prism layers on the blade walls (0 = none, the wall function then sits in the first
    /// cell of the surface mesh).
    pub layers: u32,
    /// Extra refinement levels on the blade's leading and trailing edges over the surface level
    /// (0 = none). The trailing edge is one surface cell thick otherwise, and its base drag is
    /// most of the profile torque (see `docs/hover-rotor.md`).
    pub edge_levels: u32,
    /// Thickness of the first prism layer, m. The default 0.4 mm puts the first cell centre at
    /// y+ near 60 at three quarters of the radius (tip speed 150 m/s, air).
    pub first_layer_m: f64,
    pub iterations: u32,
    /// `linearUpwind` for the momentum equation (second order) instead of `upwind`.
    pub second_order: bool,
    /// Chord at the tip, m. The chord is `chord_m` out to `taper_start` and tapers linearly to
    /// this value at the tip (equal to `chord_m`: no taper).
    pub tip_chord_m: f64,
    /// Where the taper starts, as a fraction of the radius (1 = no taper).
    pub taper_start: f64,
    /// Linear twist, degrees: the pitch at the tip minus the pitch at a quarter of the radius,
    /// the pitch changing in proportion to the radius between them. The collective pitch is the
    /// pitch at three quarters of the radius (0 = untwisted).
    pub twist_deg: f64,
}

impl Default for HoverSpec {
    /// The Caradonna-Tung rotor at 8 degrees collective and 1250 rpm.
    fn default() -> Self {
        HoverSpec {
            radius_m: 1.143,
            chord_m: 0.1905,
            root_fraction: 0.1,
            blades: 2,
            collective_deg: 8.0,
            precone_deg: 0.5,
            rpm: 1250.0,
            air_density_kg_m3: 1.2,
            nu_m2_s: 1.5e-5,
            surface_level: 5,
            layers: 0,
            edge_levels: 0,
            first_layer_m: 4.0e-4,
            iterations: 2500,
            second_order: true,
            tip_chord_m: 0.1905,
            taper_start: 1.0,
            twist_deg: 0.0,
        }
    }
}

impl HoverSpec {
    /// The baseline NACA 0012 rotor of Althoff (NASA TP-2832, 1988): four blades of radius
    /// 0.8255 m (32.5 in), chord 0.097 R out to three quarters of the radius and then tapering 3
    /// to 1 to 0.032 R at the tip, minus 13 degrees of linear twist, at 2000 rpm (tip speed 173 m/s,
    /// tip Mach number 0.512, the report's 567 ft/s). The blade is modelled from 0.2 R, a little
    /// inside the 0.25 R where its full chord starts (the report's figure 3 shows a root fairing
    /// there that is not modelled). The collective is that of CT 0.005 (see
    /// `ALTHOFF_COLLECTIVE_DEG`).
    pub fn althoff_baseline() -> Self {
        let radius = 0.8255;
        HoverSpec {
            radius_m: radius,
            chord_m: 0.097 * radius,
            tip_chord_m: 0.032 * radius,
            taper_start: 0.75,
            twist_deg: -13.0,
            root_fraction: 0.2,
            blades: 4,
            collective_deg: ALTHOFF_COLLECTIVE_DEG,
            precone_deg: 0.0,
            rpm: 2000.0,
            ..HoverSpec::default()
        }
    }

    /// Chord at radius `r` (m).
    pub fn chord_at(&self, r: f64) -> f64 {
        let f = r / self.radius_m;
        if f <= self.taper_start || self.taper_start >= 1.0 {
            self.chord_m
        } else {
            self.chord_m
                + (self.tip_chord_m - self.chord_m) * (f - self.taper_start)
                    / (1.0 - self.taper_start)
        }
    }

    /// Pitch at radius `r` (degrees): the collective plus the twist.
    pub fn pitch_at_deg(&self, r: f64) -> f64 {
        self.collective_deg + self.twist_deg * (r / self.radius_m - 0.75) / 0.75
    }
}

/// The collective pitch used for the Althoff rotor, degrees at three quarters of the radius.
/// A start value for CT near 0.005 from blade-element theory (lift slope 5.7 per radian);
/// the comparison is at the measured CT, whatever the collective.
pub const ALTHOFF_COLLECTIVE_DEG: f64 = 9.0;

/// Althoff (1988), table IV, the baseline rotor at tip speed 567 ft/s (tip Mach number 0.512):
/// `(CT, CQ)` of every measured point. `CQ = Q / (rho pi R^2 (Omega R)^2 R)`.
pub const ALTHOFF_CT_CQ: [(f64, f64); 35] = [
    (0.00072, 0.000128),
    (0.00074, 0.000125),
    (0.00123, 0.000143),
    (0.00123, 0.000147),
    (0.00124, 0.000146),
    (0.00176, 0.000174),
    (0.00178, 0.000169),
    (0.00188, 0.000175),
    (0.00238, 0.000202),
    (0.00242, 0.000205),
    (0.00247, 0.000210),
    (0.00313, 0.000249),
    (0.00320, 0.000254),
    (0.00320, 0.000260),
    (0.00411, 0.000322),
    (0.00412, 0.000321),
    (0.00416, 0.000331),
    (0.00505, 0.000402),
    (0.00510, 0.000411),
    (0.00524, 0.000422),
    (0.00597, 0.000482),
    (0.00604, 0.000496),
    (0.00606, 0.000497),
    (0.00674, 0.000570),
    (0.00677, 0.000582),
    (0.00679, 0.000579),
    (0.00790, 0.000728),
    (0.00807, 0.000746),
    (0.00814, 0.000758),
    (0.00859, 0.000853),
    (0.00876, 0.000870),
    (0.00879, 0.000873),
    (0.00946, 0.001048),
    (0.00976, 0.001073),
    (0.00980, 0.001128),
];

/// The tolerance on the torque coefficient, as a fraction of the measured value: 5 percent. The
/// report gives a measurement precision of 3e-6 in `CQ` (under 1 percent at `CQ` 4e-4) and the
/// points scatter by about 2 percent about a smooth curve; the three tip Mach numbers it tested
/// differ by up to 3 percent at the same `CT`, and the case is incompressible. Fixed before the
/// first run of this rotor.
pub const ALTHOFF_CQ_TOLERANCE: f64 = 0.05;

/// The measured torque coefficient at thrust coefficient `ct`: a least-squares parabola through
/// the points of `ALTHOFF_CT_CQ` within 0.002 of `ct` (at least three points are always found
/// from 0.0007 to 0.0098), evaluated at `ct`.
pub fn althoff_cq(ct: f64) -> f64 {
    // Normal equations for cq = a0 + a1 x + a2 x^2 in x = (c - ct) * 1000 (conditioning).
    let mut m = [[0.0f64; 4]; 3];
    let mut near: Vec<(f64, f64)> = ALTHOFF_CT_CQ
        .iter()
        .copied()
        .filter(|p| (p.0 - ct).abs() <= 0.002)
        .collect();
    if near.len() < 4 {
        near = ALTHOFF_CT_CQ.to_vec();
    }
    for &(c, q) in &near {
        let x = (c - ct) * 1000.0;
        let pw = [1.0, x, x * x];
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += pw[i] * pw[j];
            }
            m[i][3] += pw[i] * q * 1e3;
        }
    }
    for i in 0..3 {
        let piv = (i..3)
            .max_by(|&a, &b| m[a][i].abs().total_cmp(&m[b][i].abs()))
            .unwrap_or(i);
        m.swap(i, piv);
        for r in 0..3 {
            if r != i {
                let f = m[r][i] / m[i][i];
                let pivot_row = m[i];
                for (dst, src) in m[r].iter_mut().zip(pivot_row).skip(i) {
                    *dst -= f * src;
                }
            }
        }
    }
    // At x = 0 the value is the constant term.
    m[0][3] / m[0][0] * 1e-3
}

/// The torque against the published one at the same thrust coefficient.
#[derive(Clone, Debug, PartialEq)]
pub struct TorqueComparison {
    pub ct: f64,
    pub cq: f64,
    pub reference_cq: f64,
    /// `cq / reference - 1`, percent.
    pub error_percent: f64,
    /// `|error| / tolerance`: ADV-18.2 is met when this is at most 1.
    pub error_over_tolerance: f64,
}

/// Compares a torque coefficient with the Althoff curve at the case's own thrust coefficient.
pub fn compare_althoff_cq(ct: f64, cq: f64) -> TorqueComparison {
    let reference = althoff_cq(ct);
    let error = cq / reference - 1.0;
    TorqueComparison {
        ct,
        cq,
        reference_cq: reference,
        error_percent: 100.0 * error,
        error_over_tolerance: error.abs() / ALTHOFF_CQ_TOLERANCE,
    }
}

/// The published thrust coefficients at 8 degrees collective: `(rpm, tip Mach number, CT)`,
/// Caradonna and Tung (1981), figure 4.
pub const CT_AT_8_DEG: [(f64, f64, f64); 4] = [
    (1250.0, 0.439, 0.00459),
    (1750.0, 0.612, 0.00455),
    (2250.0, 0.794, 0.00462),
    (2500.0, 0.877, 0.00473),
];

/// The published reference at the case's own conditions: `CT = 0.00459` at 1250 rpm.
pub const REFERENCE_CT: f64 = 0.00459;

/// The tolerance on the reference, as a fraction of it. The report states no uncertainty, so
/// it is the spread of the four measured values (0.00455 to 0.00473, which differ from the mean
/// by -1.6 and +2.3 percent) taken as a half-width, and rounded up: 2.5 percent. This is the
/// choice that the ADV-18.1 limit ("within the published tolerance") rests on.
pub const REFERENCE_TOLERANCE: f64 = 0.025;

impl HoverSpec {
    pub fn omega_rad_s(&self) -> f64 {
        self.rpm * 2.0 * PI / 60.0
    }

    pub fn tip_speed_m_s(&self) -> f64 {
        self.omega_rad_s() * self.radius_m
    }

    /// Disk area `pi R^2`.
    pub fn disk_area_m2(&self) -> f64 {
        PI * self.radius_m * self.radius_m
    }

    /// `rho pi R^2 (Omega R)^2`, the thrust that gives `CT = 1`, N.
    pub fn thrust_unit_n(&self) -> f64 {
        self.air_density_kg_m3 * self.disk_area_m2() * self.tip_speed_m_s().powi(2)
    }

    /// The edge of the background cells, m.
    pub fn base_cell_m(&self) -> f64 {
        0.2187 * self.radius_m
    }

    /// The blade's surface cell, m.
    pub fn surface_cell_m(&self) -> f64 {
        self.base_cell_m() / f64::from(1u32 << self.surface_level)
    }

    /// Problems with the inputs, each naming the fix.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let pos = |v: f64| v > 0.0 && v.is_finite();
        if ![
            self.radius_m,
            self.chord_m,
            self.rpm,
            self.air_density_kg_m3,
            self.nu_m2_s,
        ]
        .into_iter()
        .all(pos)
        {
            out.push(
                ui_text::tr!("meshing.hover_rotor.radius_chord_rotation_rate_density_and").into(),
            );
            return out;
        }
        if !(0.0..0.5).contains(&self.root_fraction) {
            out.push(ui_text::tr!("meshing.hover_rotor.the_blade_root_must_lie_between").into());
        }
        if !(1..=8).contains(&self.blades) {
            out.push(ui_text::tr!("meshing.hover_rotor.use_1_to_8_blades").into());
        }
        if self.collective_deg.abs() > 30.0 || self.precone_deg.abs() > 10.0 {
            out.push(
                ui_text::tr!("meshing.hover_rotor.keep_the_collective_pitch_within_30").into(),
            );
        }
        if self.chord_m > 0.5 * self.radius_m {
            out.push(ui_text::tr!("meshing.hover_rotor.the_chord_is_more_than_half").into());
        }
        if self.edge_levels > 3 {
            out.push(ui_text::tr!("meshing.hover_rotor.use_0_to_3_extra_edge").into());
        }
        if !(3..=6).contains(&self.surface_level) {
            out.push(
                ui_text::tr!("meshing.hover_rotor.the_blade_surface_refinement_level_must").into(),
            );
        }
        if self.layers > 12 || !pos(self.first_layer_m) || self.first_layer_m > 0.01 {
            out.push(ui_text::tr!("meshing.hover_rotor.use_0_to_12_prism_layers").into());
        }
        if self.iterations < 100 {
            out.push(ui_text::tr!("meshing.hover_rotor.run_at_least_100_iterations").into());
        }
        if self.tip_speed_m_s() > 0.6 * 340.0 {
            out.push(ui_text::tr!(
                "meshing.hover_rotor.the_tip_speed_is_m_s",
                tip_speed_m_s = format!("{:.0}", self.tip_speed_m_s())
            ));
        }
        out
    }
}

/// NACA 0012 half thickness `y/c` at `x/c`, with the closed trailing edge.
fn naca0012(x: f64) -> f64 {
    0.6 * 0.12
        * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3)
            - 0.1036 * x.powi(4))
}

const N_CHORD: usize = 70;
const N_SPAN: usize = 24;

/// The blade's section rings from the root to the tip (each from the leading edge over the top
/// to the trailing edge and back underneath), in case coordinates.
fn blade_rings(spec: &HoverSpec, index: u32) -> Vec<Vec<[f64; 3]>> {
    let x_of = |i: usize| 0.5 * (1.0 - (PI * i as f64 / N_CHORD as f64).cos());
    // Section loop: leading edge to trailing edge over the top, then back underneath.
    let mut loop_pts: Vec<(f64, f64)> = (0..=N_CHORD)
        .map(|i| (x_of(i), naca0012(x_of(i))))
        .collect();
    loop_pts.extend((1..N_CHORD).rev().map(|i| (x_of(i), -naca0012(x_of(i)))));
    let pc = spec.precone_deg.to_radians();
    let psi = 2.0 * PI * f64::from(index) / f64::from(spec.blades);
    let (r0, r1) = (spec.root_fraction * spec.radius_m, spec.radius_m);
    let point = |r: f64, (x, y): (f64, f64)| -> [f64; 3] {
        let th = spec.pitch_at_deg(r).to_radians();
        let chord = spec.chord_at(r);
        let xc = (0.25 - x) * chord;
        let yy = y * chord;
        let tangential = xc * th.cos() - yy * th.sin();
        let z = xc * th.sin() + yy * th.cos();
        let radial = r * pc.cos() - z * pc.sin();
        let z = r * pc.sin() + z * pc.cos();
        [
            radial * psi.cos() - tangential * psi.sin(),
            radial * psi.sin() + tangential * psi.cos(),
            z,
        ]
    };
    let rings: Vec<Vec<[f64; 3]>> = (0..=N_SPAN)
        .map(|i| {
            let r = r0 + (r1 - r0) * i as f64 / N_SPAN as f64;
            loop_pts.iter().map(|&p| point(r, p)).collect()
        })
        .collect();
    rings
}

/// Closed ascii STL of blade `index` (0-based): the blade's quarter-chord line lies on the
/// radial line at azimuth `index * 360 / blades`, it turns about it by the collective pitch
/// (leading edge up for positive thrust along +z) and is coned up by the precone angle about the
/// hub. The rotor turns about +z, leading edges first.
pub fn blade_stl(spec: &HoverSpec, index: u32) -> String {
    let rings = blade_rings(spec, index);
    let m = rings[0].len();
    let mut tris: Vec<[[f64; 3]; 3]> = Vec::new();
    for i in 0..N_SPAN {
        for j in 0..m {
            let (a, b) = (rings[i][j], rings[i][(j + 1) % m]);
            let (d, e) = (rings[i + 1][j], rings[i + 1][(j + 1) % m]);
            tris.push([a, b, e]);
            tris.push([a, e, d]);
        }
    }
    for (i, reversed) in [(0usize, true), (N_SPAN, false)] {
        let mut c = [0.0; 3];
        for p in &rings[i] {
            for k in 0..3 {
                c[k] += p[k] / m as f64;
            }
        }
        for j in 0..m {
            let (a, b) = (rings[i][j], rings[i][(j + 1) % m]);
            tris.push(if reversed { [c, b, a] } else { [c, a, b] });
        }
    }
    let name = format!("blade{}", index + 1);
    // not-ui-text: STL file syntax
    let mut s = format!("solid {name}\n");
    for t in &tris {
        // not-ui-text: STL file syntax
        s.push_str(" facet normal 0 0 0\n  outer loop\n");
        for p in t {
            s.push_str(&format!(
                // not-ui-text: STL file syntax
                "   vertex {:.7e} {:.7e} {:.7e}\n",
                p[0], p[1], p[2]
            ));
        }
        // not-ui-text: STL file syntax
        s.push_str("  endloop\n endfacet\n");
    }
    // not-ui-text: STL file syntax
    s.push_str(&format!("endsolid {name}\n"));
    s
}

/// Wavefront OBJ of the blade's feature lines: the leading edge, the trailing edge and the root
/// and tip section outlines. `surfaceFeatureExtract` finds only the sharp ones from the surface
/// (the trailing edge and the cap corners); the leading edge of a smooth section has no crease,
/// but its suction peak needs the finest cells (see `docs/hover-rotor.md`).
pub fn blade_edges_obj(spec: &HoverSpec, index: u32) -> String {
    let rings = blade_rings(spec, index);
    let mut verts: Vec<[f64; 3]> = Vec::new();
    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut add_line = |pts: Vec<[f64; 3]>, closed: bool| {
        let first = verts.len() + 1;
        let n = pts.len();
        verts.extend(pts);
        let mut idx: Vec<usize> = (first..first + n).collect();
        if closed {
            idx.push(first);
        }
        lines.push(idx);
    };
    add_line(rings.iter().map(|r| r[0]).collect(), false);
    add_line(rings.iter().map(|r| r[N_CHORD]).collect(), false);
    add_line(rings[0].clone(), true);
    add_line(rings[N_SPAN].clone(), true);
    let mut s = String::new();
    for v in &verts {
        s.push_str(&format!("v {:.7e} {:.7e} {:.7e}\n", v[0], v[1], v[2]));
    }
    for l in &lines {
        s.push_str("l ");
        s.push_str(
            &l.iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(" "),
        );
        s.push('\n');
    }
    s
}

/// Writes the case into `dir` (SI units). Run `blockMesh`, `surfaceFeatureExtract`,
/// `snappyHexMesh -overwrite`, `topoSet`, then `simpleFoam` (serial or after `decomposePar`).
pub fn write_case(dir: &Path, spec: &HoverSpec) -> Result<(), Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |r: Result<(), String>| r.map_err(|e| vec![e]);
    let r = spec.radius_m;
    // Domain: 3 radii out to the sides, 2.6 above, 3.5 below, cells of the base size.
    let (half, top, bottom) = (3.06 * r, 2.62 * r, 3.5 * r);
    let h = spec.base_cell_m();
    let cells = |len: f64| (len / h).round().max(4.0) as u32;
    let (nx, nz) = (cells(2.0 * half), cells(top + bottom));
    for k in 0..spec.blades {
        one(crate::case_io::write_raw(
            dir,
            &format!("constant/triSurface/blade{}.stl", k + 1),
            &blade_stl(spec, k),
        ))?;
    }
    one(write(
        dir,
        "system/blockMeshDict",
        "dictionary",
        &format!(
            "scale 1;\nvertices\n(\n    ({} {} {}) ({} {} {}) ({} {} {}) ({} {} {})\n    ({} {} {}) ({} {} {}) ({} {} {}) ({} {} {})\n);\nblocks ( hex (0 1 2 3 4 5 6 7) ({nx} {nx} {nz}) simpleGrading (1 1 1) );\nedges ();\nboundary\n(\n    farfield\n    {{\n        type patch;\n        faces ((0 3 2 1) (4 5 6 7) (0 4 7 3) (1 2 6 5) (0 1 5 4) (3 7 6 2));\n    }}\n);\n",
            -half, -half, -bottom, half, -half, -bottom, half, half, -bottom, -half, half, -bottom,
            -half, -half, top, half, -half, top, half, half, top, -half, half, top
        ),
    ))?;
    let names: Vec<String> = (1..=spec.blades).map(|k| format!("blade{k}")).collect();
    // not-ui-text: OpenFOAM dictionary text
    let stl_list: String = names.iter().map(|n| format!("\"{n}.stl\" ")).collect();
    let mut feat = String::new();
    for (k, n) in names.iter().enumerate() {
        if spec.edge_levels > 0 {
            // Feature lines from a file: they include the leading edge.
            one(crate::case_io::write_raw(
                dir,
                &format!("constant/triSurface/{n}_edges.obj"),
                &blade_edges_obj(spec, k as u32),
            ))?;
            feat.push_str(&format!(
                "{n}.stl\n{{\n    extractionMethod extractFromFile;\n    featureEdgeFile \"constant/triSurface/{n}_edges.obj\";\n    writeObj no;\n}}\n"
            ));
        } else {
            feat.push_str(&format!(
                "{n}.stl\n{{\n    extractionMethod extractFromSurface;\n    includedAngle 150;\n    writeObj no;\n}}\n"
            ));
        }
    }
    let _ = stl_list;
    one(write(
        dir,
        "system/surfaceFeatureExtractDict",
        "dictionary",
        &feat,
    ))?;
    let l = spec.surface_level;
    let fl = l + spec.edge_levels;
    let near = 1.3 * r;
    let mut geometry = String::new();
    let mut features = String::new();
    let mut surfaces = String::new();
    let mut regions = String::new();
    for n in &names {
        geometry.push_str(&format!(
            "    {n}.stl {{ type triSurfaceMesh; name {n}; }}\n"
        ));
        features.push_str(&format!(
            "        {{ file \"{n}.extendedFeatureEdgeMesh\"; level {fl}; }}\n"
        ));
        surfaces.push_str(&format!(
            "        {n} {{ level ({l} {l}); patchInfo {{ type wall; }} }}\n"
        ));
        regions.push_str(&format!(
            "        {n} {{ mode distance; levels (({:.4} {l}) ({:.4} {})); }}\n",
            6.0 * spec.surface_cell_m(),
            16.0 * spec.surface_cell_m(),
            l - 1
        ));
    }
    one(write(
        dir,
        "system/snappyHexMeshDict",
        "dictionary",
        &format!(
            "castellatedMesh true;\nsnap true;\naddLayers {add_layers};\ngeometry\n{{\n{geometry}    nearTube {{ type searchableCylinder; point1 (0 0 {p1}); point2 (0 0 {p2}); radius {near}; }}\n    wakeTube {{ type searchableCylinder; point1 (0 0 {p3}); point2 (0 0 {p2}); radius {near}; }}\n}}\ncastellatedMeshControls\n{{\n    maxLocalCells 4000000;\n    maxGlobalCells 6000000;\n    minRefinementCells 20;\n    maxLoadUnbalance 0.2;\n    nCellsBetweenLevels 3;\n    features\n    (\n{features}    );\n    refinementSurfaces\n    {{\n{surfaces}    }}\n    resolveFeatureAngle 30;\n    refinementRegions\n    {{\n{regions}        nearTube {{ mode inside; levels ((1e15 3)); }}\n        wakeTube {{ mode inside; levels ((1e15 2)); }}\n    }}\n    locationInMesh ({lx} {ly} {lz});\n    allowFreeStandingZoneFaces true;\n}}\nsnapControls\n{{\n    nSmoothPatch 3;\n    tolerance 2.0;\n    nSolveIter 50;\n    nRelaxIter 5;\n    nFeatureSnapIter 10;\n    implicitFeatureSnap false;\n    explicitFeatureSnap true;\n    multiRegionFeatureSnap false;\n}}\naddLayersControls\n{{\n    relativeSizes false;\n    layers\n    {{\n{layer_patches}    }}\n    expansionRatio 1.25;\n    firstLayerThickness {first};\n    minThickness {min_thickness};\n    nGrow 0;\n    featureAngle 130;\n    nRelaxIter 5;\n    nSmoothSurfaceNormals 10;\n    nSmoothNormals 3;\n    nSmoothThickness 10;\n    maxFaceThicknessRatio 0.5;\n    maxThicknessToMedialRatio 0.3;\n    minMedialAxisAngle 90;\n    nBufferCellsNoExtrude 0;\n    nLayerIter 50;\n    nRelaxedIter 20;\n}}\nmeshQualityControls\n{{\n    maxNonOrtho 65;\n    maxBoundarySkewness 20;\n    maxInternalSkewness 4;\n    maxConcave 80;\n    minVol 1e-13;\n    minTetQuality 1e-15;\n    minArea -1;\n    minTwist 0.02;\n    minDeterminant 0.001;\n    minFaceWeight 0.02;\n    minVolRatio 0.01;\n    minTriangleTwist -1;\n    nSmoothScale 4;\n    errorReduction 0.75;\n}}\nmergeTolerance 1e-6;\n",
            add_layers = if spec.layers > 0 { "true" } else { "false" },
            layer_patches = names
                .iter()
                .map(|n| format!("        {n} {{ nSurfaceLayers {}; }}\n", spec.layers))
                .collect::<String>(),
            first = spec.first_layer_m,
            min_thickness = 0.1 * spec.first_layer_m,
            p1 = -0.79 * r,
            p2 = 0.31 * r,
            p3 = -2.62 * r,
            lx = 0.9 * half,
            ly = 0.86 * half,
            lz = 0.74 * top
        ),
    ))?;
    one(write(
        dir,
        "system/topoSetDict",
        "dictionary",
        &format!(
            "actions\n(\n    {{\n        name    rotorCells;\n        type    cellSet;\n        action  new;\n        source  cylinderToCell;\n        sourceInfo {{ p1 (0 0 {p1}); p2 (0 0 {p2}); radius {near}; }}\n    }}\n    {{\n        name    rotor;\n        type    cellZoneSet;\n        action  new;\n        source  setToCellZone;\n        sourceInfo {{ set rotorCells; }}\n    }}\n);\n",
            p1 = -0.26 * r,
            p2 = 0.31 * r
        ),
    ))?;
    one(write(
        dir,
        "constant/MRFProperties",
        "dictionary",
        &format!(
            "MRF1\n{{\n    cellZone    rotor;\n    active      yes;\n    nonRotatingPatches ();\n    origin      (0 0 0);\n    axis        (0 0 1);\n    omega       {:.6};\n}}\n",
            spec.omega_rad_s()
        ),
    ))?;
    let mut forces = String::new();
    for n in &names {
        forces.push_str(&format!(
            "    {n}_forces\n    {{\n        type            forces;\n        libs            (forces);\n        patches         ({n});\n        rho             rhoInf;\n        rhoInf          {rho};\n        CofR            (0 0 0);\n        writeControl    timeStep;\n        writeInterval   1;\n    }}\n",
            rho = spec.air_density_kg_m3
        ));
    }
    let all: String = names.iter().map(|n| format!("{n} ")).collect();
    forces.push_str(&format!(
        "    forces\n    {{\n        type            forces;\n        libs            (forces);\n        patches         ({all});\n        rho             rhoInf;\n        rhoInf          {rho};\n        CofR            (0 0 0);\n        writeControl    timeStep;\n        writeInterval   1;\n    }}\n",
        rho = spec.air_density_kg_m3
    ));
    one(write(
        dir,
        "system/controlDict",
        "dictionary",
        &format!(
            "application     simpleFoam;\nstartFrom       latestTime;\nstartTime       0;\nstopAt          endTime;\nendTime         {};\ndeltaT          1;\nwriteControl    timeStep;\nwriteInterval   100;\npurgeWrite      2;\nwriteFormat     binary;\ntimeFormat      general;\ntimePrecision   6;\nrunTimeModifiable false;\nfunctions\n{{\n{forces}}}\n",
            spec.iterations
        ),
    ))?;
    let u_scheme = if spec.second_order {
        // not-ui-text: OpenFOAM dictionary text
        "bounded Gauss linearUpwind grad(U)"
    } else {
        // not-ui-text: OpenFOAM dictionary text
        "bounded Gauss upwind"
    };
    one(write(
        dir,
        "system/fvSchemes",
        "dictionary",
        &format!(
            "ddtSchemes {{ default steadyState; }}\ngradSchemes\n{{\n    default Gauss linear;\n    grad(U) cellLimited Gauss linear 1;\n}}\ndivSchemes\n{{\n    default none;\n    div(phi,U) {u_scheme};\n    div(phi,k) bounded Gauss upwind;\n    div(phi,omega) bounded Gauss upwind;\n    div((nuEff*dev2(T(grad(U))))) Gauss linear;\n}}\nlaplacianSchemes {{ default Gauss linear corrected; }}\ninterpolationSchemes {{ default linear; }}\nsnGradSchemes {{ default corrected; }}\nwallDist {{ method meshWave; }}\n"
        ),
    ))?;
    one(write(
        dir,
        "system/fvSolution",
        "dictionary",
        "solvers\n{\n    p { solver GAMG; smoother GaussSeidel; tolerance 1e-7; relTol 0.01; }\n    \"(U|k|omega)\" { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-8; relTol 0.1; }\n}\nSIMPLE\n{\n    nNonOrthogonalCorrectors 1;\n    consistent no;\n    residualControl { p 1e-4; U 1e-5; \"(k|omega)\" 1e-5; }\n}\nrelaxationFactors\n{\n    fields { p 0.3; }\n    equations { U 0.7; \".*\" 0.7; }\n}\n",
    ))?;
    one(write(
        dir,
        "system/decomposeParDict",
        "dictionary",
        "numberOfSubdomains 4;\nmethod scotch;\n",
    ))?;
    one(write(
        dir,
        "constant/transportProperties",
        "dictionary",
        &format!("transportModel Newtonian;\nnu {:e};\n", spec.nu_m2_s),
    ))?;
    let turb = "simulationType RAS;\nRAS\n{\n    model kOmegaSST;\n    turbulence on;\n    printCoeffs on;\n}\n";
    one(write(dir, "constant/momentumTransport", "dictionary", turb))?;
    one(write(
        dir,
        "constant/turbulenceProperties",
        "dictionary",
        turb,
    ))?;
    // Turbulence at the far field: 0.1 percent of the tip speed, viscosity ratio 10.
    let ut = spec.tip_speed_m_s();
    let k0 = 1.5 * (0.001 * ut).powi(2);
    let omega0 = k0 / (10.0 * spec.nu_m2_s);
    let field = |name: &str, class: &str, dims: &str, internal: &str, far: &str, wall: &str| {
        one(write(
            dir,
            &format!("0/{name}"),
            class,
            &format!(
                "dimensions      {dims};\ninternalField   uniform {internal};\nboundaryField\n{{\n    farfield {far}\n    \".*\" {wall}\n}}\n"
            ),
        ))
    };
    field(
        "U",
        "volVectorField",
        "[0 1 -1 0 0 0 0]",
        "(0 0 0)",
        "{ type pressureInletOutletVelocity; value uniform (0 0 0); }",
        "{ type noSlip; }",
    )?;
    field(
        "p",
        "volScalarField",
        "[0 2 -2 0 0 0 0]",
        "0",
        "{ type totalPressure; p0 uniform 0; value uniform 0; }",
        "{ type zeroGradient; }",
    )?;
    field(
        "k",
        "volScalarField",
        "[0 2 -2 0 0 0 0]",
        &format!("{k0:e}"),
        &format!("{{ type inletOutlet; inletValue uniform {k0:e}; value uniform {k0:e}; }}"),
        &format!("{{ type kqRWallFunction; value uniform {k0:e}; }}"),
    )?;
    field(
        "omega",
        "volScalarField",
        "[0 0 -1 0 0 0 0]",
        &format!("{omega0:e}"),
        &format!(
            "{{ type inletOutlet; inletValue uniform {omega0:e}; value uniform {omega0:e}; }}"
        ),
        &format!("{{ type omegaWallFunction; value uniform {omega0:e}; }}"),
    )?;
    field(
        "nut",
        "volScalarField",
        "[0 2 -1 0 0 0 0]",
        "0",
        "{ type calculated; value uniform 0; }",
        "{ type nutkWallFunction; value uniform 0; }",
    )?;
    Ok(())
}

/// The case against the published thrust coefficient.
#[derive(Clone, Debug, PartialEq)]
pub struct HoverComparison {
    pub measured_ct: f64,
    pub reference_ct: f64,
    /// `measured / reference - 1`, percent.
    pub error_percent: f64,
    /// `|error| / tolerance`: ADV-18.1 is met when this is at most 1.
    pub error_over_tolerance: f64,
}

/// Compares a thrust coefficient with the published value at the same collective setting.
pub fn compare_ct(measured_ct: f64) -> HoverComparison {
    let error = measured_ct / REFERENCE_CT - 1.0;
    HoverComparison {
        measured_ct,
        reference_ct: REFERENCE_CT,
        error_percent: 100.0 * error,
        error_over_tolerance: error.abs() / REFERENCE_TOLERANCE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adv_18_reference_numbers() {
        let s = HoverSpec::default();
        assert!(
            (s.tip_speed_m_s() - 149.6).abs() < 0.1,
            "{}",
            s.tip_speed_m_s()
        );
        // Tip Mach number 0.439 at sea level (a = 340.3 m/s).
        assert!((s.tip_speed_m_s() / 340.3 - 0.439).abs() < 0.002);
        // CT 0.00459 is about 506 N at 1.2 kg/m3.
        assert!((REFERENCE_CT * s.thrust_unit_n() - 506.0).abs() < 2.0);
        assert!(
            (s.chord_m / s.radius_m - 1.0 / 6.0).abs() < 1e-3,
            "aspect ratio 6"
        );
        let mean = CT_AT_8_DEG.iter().map(|r| r.2).sum::<f64>() / 4.0;
        for r in CT_AT_8_DEG {
            assert!((r.2 / mean - 1.0).abs() < REFERENCE_TOLERANCE, "{r:?}");
        }
        assert!(s.problems().is_empty());
    }

    #[test]
    fn adv_18_althoff_rotor_is_the_published_geometry() {
        let s = HoverSpec::althoff_baseline();
        // Radius 32.5 in, 2000 rpm: tip speed 567 ft/s (172.8 m/s), tip Mach number 0.51.
        assert!((s.radius_m - 0.8255).abs() < 1e-9);
        assert!(
            (s.tip_speed_m_s() / 0.3048 - 567.0).abs() < 2.0,
            "{}",
            s.tip_speed_m_s()
        );
        // Chord 0.097 R out to 0.75 R, 0.032 R at the tip: taper 3 to 1.
        assert!((s.chord_at(0.5 * s.radius_m) / s.radius_m - 0.097).abs() < 1e-9);
        assert!((s.chord_at(0.75 * s.radius_m) / s.radius_m - 0.097).abs() < 1e-9);
        assert!((s.chord_at(s.radius_m) / s.radius_m - 0.032).abs() < 1e-9);
        assert!((s.chord_at(0.875 * s.radius_m) / s.radius_m - 0.0645).abs() < 1e-9);
        // Thrust-weighted solidity 0.0977 is close to the geometric one of four such blades.
        let sigma = 4.0 * (0.5 * (0.097 + 0.097) * 0.5 + 0.5 * (0.097 + 0.032) * 0.25)
            / std::f64::consts::PI;
        assert!(sigma > 0.07 && sigma < 0.1, "{sigma}");
        // Linear twist of -13 degrees from a quarter of the radius to the tip.
        let (a, b) = (
            s.pitch_at_deg(0.25 * s.radius_m),
            s.pitch_at_deg(s.radius_m),
        );
        assert!((b - a + 13.0).abs() < 1e-9);
        assert!((s.pitch_at_deg(0.75 * s.radius_m) - s.collective_deg).abs() < 1e-12);
        assert!(s.problems().is_empty());
    }

    #[test]
    fn adv_18_althoff_torque_curve_follows_the_table() {
        // The fit passes within 3 percent of every measured point above CT 0.0015.
        for &(ct, cq) in ALTHOFF_CT_CQ.iter().filter(|p| p.0 > 0.0015) {
            let f = althoff_cq(ct);
            assert!((f / cq - 1.0).abs() < 0.03, "CT {ct}: fit {f} table {cq}");
        }
        // CT 0.005: CQ about 4.05e-4, figure of merit 0.63 (the report's plot).
        let cq = althoff_cq(0.005);
        assert!((cq - 4.05e-4).abs() < 1.2e-5, "{cq}");
        let fm = 0.005f64.powf(1.5) / 2f64.sqrt() / cq;
        assert!((fm - 0.62).abs() < 0.03, "{fm}");
        let c = compare_althoff_cq(0.005, cq * 1.04);
        assert!(c.error_over_tolerance < 1.0 && (c.error_percent - 4.0).abs() < 1e-6);
        assert!(compare_althoff_cq(0.005, cq * 1.08).error_over_tolerance > 1.0);
        assert!(compare_althoff_cq(0.005, cq * 1.6).error_over_tolerance > 1.0);
    }

    #[test]
    fn adv_18_althoff_blade_taper_and_twist_reach_the_stl() {
        let s = HoverSpec::althoff_baseline();
        let stl = blade_stl(&s, 0);
        let verts: Vec<[f64; 3]> = stl
            .lines()
            .filter_map(|l| l.trim().strip_prefix("vertex "))
            .map(|l| {
                let v: Vec<f64> = l.split_whitespace().map(|x| x.parse().unwrap()).collect();
                [v[0], v[1], v[2]]
            })
            .collect();
        // Blade 1 lies along +x; its tangential extent (y) is the chord times the pitch cosine,
        // so the tip section is much narrower than the 0.75 R section.
        let width = |r0: f64| {
            let sel: Vec<f64> = verts
                .iter()
                .filter(|p| (p[0] - r0).abs() < 0.004)
                .map(|p| p[1])
                .collect();
            sel.iter().cloned().fold(f64::MIN, f64::max)
                - sel.iter().cloned().fold(f64::MAX, f64::min)
        };
        let w_mid = width(0.6 * s.radius_m);
        let w_tip = width(0.99 * s.radius_m);
        assert!(w_mid > 2.0 * w_tip, "mid {w_mid} tip {w_tip}");
        let rmax = verts.iter().map(|p| p[0].hypot(p[1])).fold(0.0, f64::max);
        assert!((rmax - s.radius_m).abs() < 0.01);
    }

    #[test]
    fn adv_18_comparison_is_binary_on_the_tolerance() {
        assert!(compare_ct(0.00459).error_over_tolerance < 1e-12);
        let c = compare_ct(0.00459 * 1.02);
        assert!((c.error_percent - 2.0).abs() < 1e-9);
        assert!(c.error_over_tolerance < 1.0);
        assert!(compare_ct(0.00459 * 0.96).error_over_tolerance > 1.0);
    }

    #[test]
    fn adv_18_invalid_inputs_name_the_fix() {
        let s = HoverSpec {
            rpm: 3000.0,
            ..HoverSpec::default()
        };
        assert!(s.problems()[0].contains("Lower the rotation rate"));
        let s = HoverSpec {
            radius_m: -1.0,
            ..HoverSpec::default()
        };
        assert!(s.problems()[0].contains("Enter SI values"));
    }

    #[test]
    fn adv_18_blade_is_a_closed_pitched_naca_0012_section_stack() {
        let spec = HoverSpec::default();
        let stl = blade_stl(&spec, 0);
        assert!(stl.starts_with("solid blade1"));
        let verts: Vec<[f64; 3]> = stl
            .lines()
            .filter_map(|l| l.trim().strip_prefix("vertex "))
            .map(|l| {
                let v: Vec<f64> = l.split_whitespace().map(|s| s.parse().unwrap()).collect();
                [v[0], v[1], v[2]]
            })
            .collect();
        // Closed: every triangle edge is shared by exactly two triangles.
        assert_eq!(verts.len() % 3, 0);
        let key = |p: [f64; 3]| [p[0], p[1], p[2]].map(|x| (x * 1e7).round() as i64);
        let mut edges = std::collections::HashMap::new();
        for t in verts.chunks(3) {
            for k in 0..3 {
                let (a, b) = (key(t[k]), key(t[(k + 1) % 3]));
                let e = if a < b { (a, b) } else { (b, a) };
                *edges.entry(e).or_insert(0) += 1;
            }
        }
        assert!(
            edges.values().all(|&n| n == 2),
            "the blade surface is not closed"
        );
        // Spans the radius, and the tip chord is the chord within the pitch.
        let rmax = verts.iter().map(|p| p[0].hypot(p[1])).fold(0.0, f64::max);
        let rmin = verts
            .iter()
            .map(|p| p[0].hypot(p[1]))
            .fold(f64::MAX, f64::min);
        assert!((rmax - spec.radius_m).abs() < 0.01, "{rmax}");
        assert!((rmin - 0.1 * spec.radius_m).abs() < 0.01, "{rmin}");
        // The second blade is the first turned by half a revolution.
        let b2 = blade_stl(&spec, 1);
        assert!(b2.starts_with("solid blade2"));
        let first = |s: &str| {
            let l = s.lines().find(|l| l.contains("vertex")).unwrap();
            let v: Vec<f64> = l
                .trim()
                .strip_prefix("vertex ")
                .unwrap()
                .split_whitespace()
                .map(|s| s.parse().unwrap())
                .collect();
            v
        };
        let (a, b) = (first(&stl), first(&b2));
        assert!(
            (a[0] + b[0]).abs() < 1e-9 && (a[1] + b[1]).abs() < 1e-9 && (a[2] - b[2]).abs() < 1e-9
        );
        // Positive collective: the leading edge (the first section point, turning +y) is above
        // the trailing edge.
        let le_z = verts
            .iter()
            .filter(|p| (p[0] - 0.5).abs() < 0.05 && p[1] > 0.0)
            .map(|p| p[2])
            .fold(f64::MIN, f64::max);
        let te_z = verts
            .iter()
            .filter(|p| (p[0] - 0.5).abs() < 0.05 && p[1] < 0.0)
            .map(|p| p[2])
            .fold(f64::MAX, f64::min);
        assert!(le_z > te_z);
    }

    #[test]
    fn adv_18_layers_and_edge_levels_reach_the_snappy_dictionary() {
        let dir = std::env::temp_dir().join(format!("orion-adv18-layers-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = HoverSpec {
            layers: 6,
            edge_levels: 2,
            ..HoverSpec::default()
        };
        write_case(&dir, &spec).expect("case");
        let d = std::fs::read_to_string(dir.join("system/snappyHexMeshDict")).unwrap();
        assert!(d.contains("addLayers true;"));
        assert!(d.contains("blade2 { nSurfaceLayers 6; }"));
        assert!(d.contains("firstLayerThickness 0.0004;"));
        // Feature edges two levels finer than the surface (5 + 2).
        assert!(d.contains("blade1.extendedFeatureEdgeMesh\"; level 7;"));
        assert!(d.contains("level (5 5)"));
        let plain = HoverSpec::default();
        write_case(&dir, &plain).expect("case");
        let d = std::fs::read_to_string(dir.join("system/snappyHexMeshDict")).unwrap();
        assert!(d.contains("addLayers false;"));
        assert!(HoverSpec {
            edge_levels: 4,
            ..HoverSpec::default()
        }
        .problems()
        .iter()
        .any(|p| p.contains("edge refinement levels")));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn adv_18_case_files_are_written() {
        let dir = std::env::temp_dir().join(format!("orion-adv18h-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_case(&dir, &HoverSpec::default()).unwrap();
        for f in [
            "constant/triSurface/blade1.stl",
            "constant/triSurface/blade2.stl",
            "system/blockMeshDict",
            "system/snappyHexMeshDict",
            "system/surfaceFeatureExtractDict",
            "system/topoSetDict",
            "constant/MRFProperties",
            "system/fvSolution",
            "0/U",
            "0/p",
            "0/k",
            "0/omega",
            "0/nut",
        ] {
            assert!(dir.join(f).exists(), "{f}");
        }
        let c = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(c.contains("blade1_forces") && c.contains("blade2_forces"));
        let m = std::fs::read_to_string(dir.join("constant/MRFProperties")).unwrap();
        assert!(m.contains("omega       130.89"), "{m}");
        let s = std::fs::read_to_string(dir.join("system/fvSchemes")).unwrap();
        assert!(s.contains("linearUpwind"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
