//! ADV-37: a 90 degree pipe bend with straight pipes before and after it, meshed with `blockMesh`
//! as an O-grid (a square core and four blocks to the wall) swept along the pipe. The case
//! files are the pipe template's (`pipe::write_pipe_case`); only `system/blockMeshDict` is the
//! bend's.
//!
//! The bend turns from +x to +y in the xy plane; the centre line is
//! `(-L1, 0, 0) -> (0, 0, 0) -> (Rb, Rb, 0) -> (Rb, Rb + L2, 0)`.

use crate::pipe::{PipeSpec, Regime};
use std::path::Path;

/// The bend template inputs.
#[derive(Clone, Debug, PartialEq)]
pub struct BendSpec {
    /// The pipe: its diameter, fluid and flow. Its `length_m` is the centre-line length of the
    /// whole bend case (see [`BendSpec::total_length_m`]).
    pub pipe: PipeSpec,
    /// Centre-line radius of the bend, m.
    pub bend_radius_m: f64,
    pub inlet_length_m: f64,
    pub outlet_length_m: f64,
}

impl BendSpec {
    /// Centre-line length of the bend, m.
    pub fn arc_length_m(&self) -> f64 {
        std::f64::consts::FRAC_PI_2 * self.bend_radius_m
    }

    /// Centre-line length of the whole case, m: what an equivalent straight pipe would have.
    pub fn total_length_m(&self) -> f64 {
        self.inlet_length_m + self.arc_length_m() + self.outlet_length_m
    }

    /// The straight pipe of the same length, diameter, fluid and flow.
    pub fn straight_equivalent(&self) -> PipeSpec {
        PipeSpec {
            length_m: self.total_length_m(),
            ..self.pipe.clone()
        }
    }

    pub fn problems(&self) -> Vec<String> {
        let mut out = self.straight_equivalent().problems();
        if self.pipe.developed_inlet {
            out.push(
                ui_text::tr!("case_writer.pipe_bend.the_bend_template_has_no_developed").into(),
            );
        }
        if self.pipe.regime() == Regime::Laminar {
            out.push(
                ui_text::tr!("case_writer.pipe_bend.the_bend_template_needs_turbulent_flow").into(),
            );
        }
        if self.bend_radius_m.is_nan() || self.bend_radius_m < self.pipe.diameter_m {
            out.push(ui_text::tr!("case_writer.pipe_bend.the_bend_radius_must_be_at").into());
        }
        for (name, v) in [
            (
                ui_text::tr!("case_writer.pipe_bend.the_inlet_length"),
                self.inlet_length_m,
            ),
            (
                ui_text::tr!("case_writer.pipe_bend.the_outlet_length"),
                self.outlet_length_m,
            ),
        ] {
            if !v.is_finite() || v <= 0.0 {
                out.push(ui_text::tr!(
                    "case_writer.pipe_bend.must_be_above_0_m_enter",
                    name = name
                ));
            }
        }
        out
    }
}

type P = [f64; 3];

/// The 8 points of a pipe section at centre `o`, in-plane direction `n` (towards the bend centre)
/// and the z axis: 4 corners of the core square, then 4 points on the wall, each at 45, 135, 225
/// and 315 degrees.
fn section(o: P, n: P, r: f64, a: f64) -> [P; 8] {
    let at = |s: f64, w: f64| [o[0] + s * n[0], o[1] + s * n[1], w];
    let c = r * std::f64::consts::FRAC_1_SQRT_2;
    [
        at(a, a),
        at(-a, a),
        at(-a, -a),
        at(a, -a),
        at(c, c),
        at(-c, c),
        at(-c, -c),
        at(c, -c),
    ]
}

/// The wall point of a section at angle `deg` (0 is towards the bend centre).
fn wall_point(o: P, n: P, r: f64, deg: f64) -> P {
    let t = deg.to_radians();
    [
        o[0] + r * t.cos() * n[0],
        o[1] + r * t.cos() * n[1],
        r * t.sin(),
    ]
}

fn fmt(p: P) -> String {
    format!("({:.9e} {:.9e} {:.9e})", p[0], p[1], p[2])
}

/// `system/blockMeshDict` of the bend.
pub fn block_mesh_dict(spec: &BendSpec) -> String {
    let d = spec.pipe.diameter_m;
    let r = d / 2.0;
    let a = 0.35 * d / 2.0;
    let rb = spec.bend_radius_m;
    // Section frames: origin and in-plane direction n (towards the bend centre, which lies at
    // (0, Rb, 0)).
    let frames: [(P, P); 4] = [
        ([-spec.inlet_length_m, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([rb, rb, 0.0], [-1.0, 0.0, 0.0]),
        ([rb, rb + spec.outlet_length_m, 0.0], [-1.0, 0.0, 0.0]),
    ];
    let sections: Vec<[P; 8]> = frames.iter().map(|(o, n)| section(*o, *n, r, a)).collect();
    let mut text = String::from("scale 1;\n\nvertices\n(\n");
    for s in &sections {
        for p in s {
            text.push_str(&format!("    {}\n", fmt(*p)));
        }
    }
    text.push_str(");\n\nedges\n(\n");
    // Wall arcs of every section, through the point half-way between two corners.
    for (m, (o, n)) in frames.iter().enumerate() {
        for k in 0..4 {
            // Corner k is at 45 + 90 k degrees; the arc to corner k + 1 passes 90 + 90 k degrees.
            let mid = wall_point(*o, *n, r, 90.0 + 90.0 * k as f64);
            text.push_str(&format!(
                // not-ui-text: blockMeshDict text
                "    arc {} {} {}\n",
                m * 8 + 4 + k,
                m * 8 + 4 + (k + 1) % 4,
                fmt(mid)
            ));
        }
    }
    // The 8 longitudinal edges of the bend arc through the half-way turn (45 degrees).
    let half = std::f64::consts::FRAC_PI_4;
    let o45 = [rb * half.sin(), rb * (1.0 - half.cos()), 0.0];
    let n45 = [-half.sin(), half.cos(), 0.0];
    let mid_section = section(o45, n45, r, a);
    for (q, point) in mid_section.iter().enumerate() {
        // not-ui-text: blockMeshDict text
        text.push_str(&format!("    arc {} {} {}\n", 8 + q, 16 + q, fmt(*point)));
    }
    text.push_str(");\n\nblocks\n(\n");
    let n1 = 8; // cells along a side of the core
    let n2 = 10; // cells from the core to the wall
    let wall_grading = 0.2; // last cell over first: smaller cells at the wall
    let axial = |len: f64| ((len / (d / 5.0)).ceil() as usize).max(4);
    let counts = [
        axial(spec.inlet_length_m),
        axial(spec.arc_length_m()).max(12),
        axial(spec.outlet_length_m),
    ];
    for (seg, &nz) in counts.iter().enumerate() {
        let (b, t) = (seg * 8, (seg + 1) * 8);
        // The core: corners 0 1 2 3 counter-clockwise.
        text.push_str(&format!(
            // not-ui-text: blockMeshDict text
            "    hex ({} {} {} {} {} {} {} {}) ({n1} {n1} {nz}) simpleGrading (1 1 1)\n",
            b,
            b + 1,
            b + 2,
            b + 3,
            t,
            t + 1,
            t + 2,
            t + 3
        ));
        // The four blocks from the core to the wall, clockwise so the volumes are positive.
        for k in 0..4 {
            let (k0, k1) = (k, (k + 1) % 4);
            text.push_str(&format!(
                // not-ui-text: blockMeshDict text
                "    hex ({} {} {} {} {} {} {} {}) ({n1} {n2} {nz}) simpleGrading (1 {wall_grading} 1)\n",
                b + k1,
                b + k0,
                b + 4 + k0,
                b + 4 + k1,
                t + k1,
                t + k0,
                t + 4 + k0,
                t + 4 + k1
            ));
        }
    }
    text.push_str(");\n\nboundary\n(\n    inlet { type patch; faces (");
    let mut inlet = Vec::new();
    let mut outlet = Vec::new();
    let mut wall = Vec::new();
    let block_vertices = |seg: usize, which: usize| -> [usize; 8] {
        let (b, t) = (seg * 8, (seg + 1) * 8);
        if which == 0 {
            [b, b + 1, b + 2, b + 3, t, t + 1, t + 2, t + 3]
        } else {
            let k = which - 1;
            let (k0, k1) = (k, (k + 1) % 4);
            [
                b + k1,
                b + k0,
                b + 4 + k0,
                b + 4 + k1,
                t + k1,
                t + k0,
                t + 4 + k0,
                t + 4 + k1,
            ]
        }
    };
    for which in 0..5 {
        let v = block_vertices(0, which);
        inlet.push(format!("({} {} {} {})", v[0], v[3], v[2], v[1]));
        let v = block_vertices(2, which);
        outlet.push(format!("({} {} {} {})", v[4], v[5], v[6], v[7]));
    }
    for seg in 0..3 {
        for which in 1..5 {
            let v = block_vertices(seg, which);
            wall.push(format!("({} {} {} {})", v[3], v[7], v[6], v[2]));
        }
    }
    text.push_str(&inlet.join(" "));
    text.push_str("); }\n    outlet { type patch; faces (");
    text.push_str(&outlet.join(" "));
    text.push_str("); }\n    wall { type wall; faces (");
    text.push_str(&wall.join(" "));
    text.push_str("); }\n);\n");
    text
}

/// Writes the bend case: the pipe template's files for the equivalent straight pipe, then the
/// bend's `blockMeshDict` in place of the wedge one. Run `blockMesh` and `simpleFoam` in it.
pub fn write_bend_case(
    case_dir: &Path,
    spec: &BendSpec,
) -> Result<crate::pipe::PipeSummary, Vec<String>> {
    let problems = spec.problems();
    if !problems.is_empty() {
        return Err(problems);
    }
    // The bend's O-grid is made for wall functions (its own grading), so its turbulent files
    // are the k-epsilon ones.
    let summary = crate::pipe::write_pipe_case_with(
        case_dir,
        &spec.straight_equivalent(),
        crate::pipe::WallTreatment::WallFunctions,
    )?;
    let header = "FoamFile\n{\n    version     2.0;\n    format      ascii;\n    class       dictionary;\n    object      blockMeshDict;\n}\n\n";
    std::fs::write(
        case_dir.join("system/blockMeshDict"),
        format!("{header}{}", block_mesh_dict(spec)),
    )
    .map_err(|e| {
        vec![ui_text::tr!(
            "case_writer.pipe_bend.could_not_write_system_blockmeshdict",
            kind = e.kind()
        )]
    })?;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipe::{Fluid, PipeDrive};

    pub fn spec() -> BendSpec {
        let fluid = Fluid::water_20c();
        let d = 0.05;
        let u = 2.0;
        BendSpec {
            pipe: PipeSpec {
                diameter_m: d,
                length_m: 1.0,
                roughness_m: 0.0,
                developed_inlet: false,
                fluid,
                drive: PipeDrive::FlowRate(u * std::f64::consts::PI * d * d / 4.0),
            },
            bend_radius_m: 0.075,
            inlet_length_m: 0.5,
            outlet_length_m: 0.5,
        }
    }

    /// ADV-37: the dictionary lists 15 blocks, 4 section arcs per section and 8 bend arcs, and
    /// every block has a positive volume (checked from the vertex coordinates).
    #[test]
    fn test_adv_37_bend_dictionary_has_positive_blocks() {
        let s = spec();
        let text = block_mesh_dict(&s);
        assert_eq!(text.matches("hex (").count(), 15);
        assert_eq!(text.matches("    arc ").count(), 16 + 8);
        // Parse vertices and hex lists back and check the signed volume of each block.
        let verts: Vec<P> = text
            .lines()
            .skip_while(|l| !l.starts_with("vertices"))
            .skip(2)
            .take_while(|l| !l.starts_with(')'))
            .map(|l| {
                let n: Vec<f64> = l
                    .trim()
                    .trim_matches(|c| c == '(' || c == ')')
                    .split_whitespace()
                    .map(|t| t.parse().unwrap())
                    .collect();
                [n[0], n[1], n[2]]
            })
            .collect();
        assert_eq!(verts.len(), 32);
        for line in text.lines().filter(|l| l.trim_start().starts_with("hex (")) {
            let inner = &line[line.find('(').unwrap() + 1..line.find(')').unwrap()];
            let v: Vec<usize> = inner
                .split_whitespace()
                .map(|t| t.parse().unwrap())
                .collect();
            let sub = |a: P, b: P| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
            let (e1, e3, e4) = (
                sub(verts[v[1]], verts[v[0]]),
                sub(verts[v[3]], verts[v[0]]),
                sub(verts[v[4]], verts[v[0]]),
            );
            let cross = [
                e1[1] * e3[2] - e1[2] * e3[1],
                e1[2] * e3[0] - e1[0] * e3[2],
                e1[0] * e3[1] - e1[1] * e3[0],
            ];
            let vol = cross[0] * e4[0] + cross[1] * e4[1] + cross[2] * e4[2];
            assert!(vol > 0.0, "block {line} has volume {vol}");
        }
    }

    /// ADV-37: the bend needs turbulent flow and a radius of at least 1 diameter.
    #[test]
    fn test_adv_37_bend_problems_name_the_fix() {
        let mut s = spec();
        s.bend_radius_m = 0.01;
        assert!(s
            .problems()
            .iter()
            .any(|p| p.contains("bend radius must be at least")));
        let mut s = spec();
        s.pipe.drive = PipeDrive::FlowRate(1e-6);
        assert!(s.problems().iter().any(|p| p.contains("turbulent flow")));
        assert!(
            (spec().total_length_m() - (1.0 + 0.075 * std::f64::consts::FRAC_PI_2)).abs() < 1e-12
        );
    }
}
