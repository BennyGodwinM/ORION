//! Writes the pack: the 16 solver-type examples with ORION's own case writer
//! (`case_writer::dict_writer::write_case`) on a small block mesh, and the 12 application
//! examples with the `orion` command that writes that kind of case.

use crate::{Expected, Manifest, Reduce, MANIFEST};
use case_writer::dict_writer::write_case;
use case_writer::units::LengthUnit;
use case_writer::wizard_state::{MeshPatch, PatchRole, SolverFamily, WizardState};
use meshing::block_mesh::{BlockMesh, BlockPatch, HexBlock};
use std::path::Path;

/// The shapes of the solver-type examples (both 2D, 1 mm deep).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A straight channel, 0.1 m long and 0.02 m high.
    Channel,
    /// A backward-facing step: a 0.05 m inlet channel 0.01 m high, then 0.1 m, 0.02 m high.
    Step,
    /// A forward-facing step: 0.05 m of channel 0.02 m high, then 0.1 m, 0.01 m high.
    ForwardStep,
}

/// How an example's case is written.
pub enum Source {
    Family(SolverFamily, Shape),
    /// `orion <args...> <case>`.
    Command(&'static [&'static str]),
}

pub struct Spec {
    pub id: &'static str,
    pub title: &'static str,
    pub goal: &'static str,
    pub catalogue: &'static str,
    pub source: Source,
    pub run: &'static [&'static str],
    /// Field, reduction, value, tolerance in percent, unit.
    pub expected: (&'static str, Reduce, f64, f64, &'static str),
    /// A note the example's guide shows after the expected result ("" for none).
    pub note: &'static str,
}

const SOLVER: fn(SolverFamily, Shape) -> Source = Source::Family;
use Source::Command as Orion;

include!("specs.rs");

/// One rectangle of the x-y plane: x from, x to, y from, y to, cells along x and y.
type Rect = (f64, f64, f64, f64, u32, u32);

/// A 2D block mesh of rectangles that share whole edges: `inlet` on the smallest x, `outlet` on
/// the largest, `walls` on every other outer edge, `frontAndBack` empty.
fn mesh_of(rects: &[Rect]) -> BlockMesh {
    const DEPTH: f64 = 0.001;
    let mut mesh = BlockMesh::default();
    let mut sides: Vec<([usize; 4], f64, f64)> = Vec::new();
    let mut planes = Vec::new();
    let vertex =
        |mesh: &mut BlockMesh, p: [f64; 3]| match mesh.vertices.iter().position(|v| *v == p) {
            Some(i) => i,
            None => {
                mesh.vertices.push(p);
                mesh.vertices.len() - 1
            }
        };
    for &(x0, x1, y0, y1, nx, ny) in rects {
        let mut v = [0usize; 8];
        for (i, (x, y)) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
            .into_iter()
            .enumerate()
        {
            v[i] = vertex(&mut mesh, [x, y, 0.0]);
            v[i + 4] = vertex(&mut mesh, [x, y, DEPTH]);
        }
        mesh.blocks.push(HexBlock {
            vertices: v,
            cells: [nx, ny, 1],
            grading: [1.0, 1.0, 1.0],
        });
        planes.push([v[0], v[3], v[2], v[1]]);
        planes.push([v[4], v[5], v[6], v[7]]);
        // Each side with the x of its middle and whether it is vertical (y marker unused).
        sides.push(([v[0], v[4], v[7], v[3]], x0, 0.0));
        sides.push(([v[1], v[2], v[6], v[5]], x1, 0.0));
        sides.push(([v[0], v[1], v[5], v[4]], f64::NAN, y0));
        sides.push(([v[3], v[7], v[6], v[2]], f64::NAN, y1));
    }
    let key = |f: &[usize; 4]| {
        let mut k = *f;
        k.sort_unstable();
        k
    };
    let min_x = rects.iter().map(|r| r.0).fold(f64::INFINITY, f64::min);
    let max_x = rects.iter().map(|r| r.1).fold(f64::NEG_INFINITY, f64::max);
    let mut inlet = Vec::new();
    let mut outlet = Vec::new();
    let mut walls = Vec::new();
    for (face, x, _) in &sides {
        if sides.iter().filter(|(f, _, _)| key(f) == key(face)).count() > 1 {
            continue;
        }
        if *x == min_x {
            inlet.push(*face);
        } else if *x == max_x {
            outlet.push(*face);
        } else {
            walls.push(*face);
        }
    }
    for (name, patch_type, faces) in [
        ("inlet", "patch", inlet),
        ("outlet", "patch", outlet),
        ("walls", "wall", walls),
        ("frontAndBack", "empty", planes),
    ] {
        mesh.patches.push(BlockPatch {
            name: name.into(),
            patch_type: patch_type.into(),
            faces,
        });
    }
    mesh
}

pub fn mesh(shape: Shape) -> BlockMesh {
    match shape {
        Shape::Channel => mesh_of(&[(0.0, 0.1, 0.0, 0.02, 60, 20)]),
        Shape::Step => mesh_of(&[
            (-0.05, 0.0, 0.01, 0.02, 30, 10),
            (0.0, 0.1, 0.0, 0.01, 60, 10),
            (0.0, 0.1, 0.01, 0.02, 60, 10),
        ]),
        Shape::ForwardStep => mesh_of(&[
            (-0.05, 0.0, 0.0, 0.01, 30, 10),
            (-0.05, 0.0, 0.01, 0.02, 30, 10),
            (0.0, 0.1, 0.01, 0.02, 60, 10),
        ]),
    }
}

/// The wizard's inputs of a solver-type example.
pub fn state(family: SolverFamily) -> WizardState {
    let patches: Vec<MeshPatch> = [
        ("inlet", "patch"),
        ("outlet", "patch"),
        ("walls", "wall"),
        ("frontAndBack", "empty"),
    ]
    .into_iter()
    .map(|(name, t)| MeshPatch {
        name: name.into(),
        patch_type: Some(t.into()),
    })
    .collect();
    let mut s = WizardState {
        solver_family: Some(family),
        inlet_velocity_text: "10".into(),
        turbulence_intensity_text: "5".into(),
        turbulence_length_scale_text: "0.001".into(),
        kinematic_viscosity_text: "1e-5".into(),
        reference_lengths_in_project_unit: true,
        ..WizardState::default()
    };
    s.seed_patch_roles(&patches);
    for a in s.patch_roles.iter_mut() {
        a.role = match a.patch_name.as_str() {
            "inlet" => Some(PatchRole::Inlet),
            "outlet" => Some(PatchRole::Outlet),
            "walls" => Some(PatchRole::Wall),
            _ => None,
        };
    }
    s.prefill_declared_defaults(None);
    s.turbulence_length_scale_text = "0.001".into();
    s.kinematic_viscosity_text = "1e-5".into();
    let transient = |s: &mut WizardState, end: &str, step: &str, write: &str| {
        s.controls.end_time_text = end.into();
        s.controls.time_step_text = step.into();
        s.controls.write_interval_text = write.into();
    };
    match family {
        SolverFamily::SteadyIncompressibleRans => s.controls.iterations_text = "1000".into(),
        SolverFamily::TransientIncompressibleRans => transient(&mut s, "0.03", "2e-5", "0.03"),
        SolverFamily::TransientCompressibleRans => {
            s.inlet_velocity_text = "50".into();
            transient(&mut s, "0.006", "5e-6", "0.006");
        }
        SolverFamily::TransientIncompressibleLaminar => {
            s.inlet_velocity_text = "0.1".into();
            // icoFoam cannot change its step: about 0.3 cell widths a step.
            transient(&mut s, "2", "0.004", "2");
        }
        SolverFamily::TransientDensityBasedLaminar => {
            s.inlet_velocity_text = "600".into();
            s.controls.max_courant_text = "0.2".into();
            transient(&mut s, "0.0002", "1e-8", "0.0002");
        }
        SolverFamily::TransientBuoyantRans => {
            s.inlet_velocity_text = "0.5".into();
            s.wall_temperature_text = "308.15".into();
            transient(&mut s, "0.5", "1e-4", "0.5");
        }
        SolverFamily::TransientVofLaminar => {
            s.inlet_velocity_text = "0.5".into();
            transient(&mut s, "0.1", "1e-4", "0.1");
        }
        SolverFamily::TransientReactingLaminar => {
            s.inlet_velocity_text = "5".into();
            transient(&mut s, "0.004", "1e-6", "0.004");
        }
        _ => {}
    }
    s
}

/// The `controlDict` the meshing step leaves, which the case writer then completes.
const CONTROL_DICT: &str = "FoamFile\n{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    \
object controlDict;\n}\napplication     simpleFoam;\nstartFrom       startTime;\nstartTime       0;\n\
stopAt          endTime;\nendTime         1;\ndeltaT          1;\nwriteControl    timeStep;\n\
writeInterval   1;\nwriteFormat     ascii;\nwritePrecision  8;\n";

/// Writes a solver-type example's case into the empty folder `case`.
pub fn write_family_case(case: &Path, family: SolverFamily, shape: Shape) -> Result<(), String> {
    let io = |e: std::io::Error| format!("could not write the case ({})", e.kind());
    std::fs::create_dir_all(case.join("system")).map_err(io)?;
    std::fs::write(case.join("system/controlDict"), CONTROL_DICT).map_err(io)?;
    std::fs::write(case.join("system/blockMeshDict"), mesh(shape).dict_text()).map_err(io)?;
    write_case(case, &state(family), Some(LengthUnit::Metre)).map_err(|errors| {
        let text: Vec<String> = errors.into_iter().map(|e| e.message).collect();
        text.join("; ")
    })
}

pub fn manifest(spec: &Spec) -> Manifest {
    let (field, reduce, value, tolerance_percent, unit) = spec.expected;
    Manifest {
        id: spec.id.into(),
        title: format!("{} (OpenFOAM v2406)", spec.title),
        goal: spec.goal.into(),
        catalogue: spec.catalogue.into(),
        note: spec.note.split_whitespace().collect::<Vec<_>>().join(" "),
        app_versions: ">=0.1.0, <1.0.0".into(),
        openfoam: vec!["v2406".into()],
        options: Vec::new(),
        run: spec
            .run
            .iter()
            .map(|c| c.split_whitespace().map(String::from).collect())
            .collect(),
        expected: Expected {
            field: field.into(),
            reduce,
            value,
            tolerance_percent,
            unit: unit.into(),
        },
    }
}

/// Writes one example into `pack/<id>`, replacing what is there. `orion` is the program that
/// writes the application examples.
pub fn write_example(pack: &Path, spec: &Spec, orion: &Path) -> Result<(), String> {
    let io = |e: std::io::Error| format!("{}: could not write ({})", spec.id, e.kind());
    let dir = pack.join(spec.id);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(io)?;
    let case = dir.join(format!("{}.case", spec.id));
    match &spec.source {
        Source::Family(family, shape) => {
            write_family_case(&case, *family, *shape).map_err(|e| format!("{}: {e}", spec.id))?;
        }
        Source::Command(args) => {
            let out = std::process::Command::new(orion)
                .args(*args)
                .arg(&case)
                .output()
                .map_err(|e| format!("{}: could not start orion ({})", spec.id, e.kind()))?;
            if !out.status.success() {
                return Err(format!(
                    "{}: orion {} failed: {}",
                    spec.id,
                    args[0],
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
        }
    }
    let project = format!(
        "{{\n  \"name\": \"{}\",\n  \"units\": \"Meters\"\n}}\n",
        spec.id
    );
    std::fs::write(dir.join(format!("{}.orion.json", spec.id)), project).map_err(io)?;
    let text = toml::to_string(&manifest(spec)).map_err(|e| format!("{}: {e}", spec.id))?;
    std::fs::write(dir.join(MANIFEST), text).map_err(io)
}

/// The step-by-step guides chapter (UIX-22), built from the manifests.
pub fn guides(manifests: &[Manifest]) -> String {
    let mut out = String::from(
        "---\ntitle: \"Example guides\"\n---\n\n# Example guides {#ch:example-guides}\n\n\
         The example pack is a separate download from this guide. The installer offers it as the \
         optional component **Example cases** and puts it in the `examples` folder of the \
         installation. Each example is a small case with one goal. Copy the example's folder to a \
         place of your own before you run it.\n\n\
         The quickest way in is **File > Open Example…**, also in the **Project** menu and on the \
         Geometry step. It lists the installed examples by solver. It copies the one you pick to \
         **Documents > ORION > Examples** and opens the copy on **Run & Monitor**. There, **Run** \
         makes the mesh and solves.\n\n\
         To follow a guide by hand instead, open the example's case in ORION with **File > Import OpenFOAM Case…**. \
         Then run the listed commands in order, in the case folder, in your OpenFOAM terminal (WSL2). No \
         file needs editing.\n",
    );
    for (entry, _) in crate::CATALOGUE {
        out.push_str(&format!("\n## {entry}\n"));
        for m in manifests.iter().filter(|m| m.catalogue == entry) {
            let e = &m.expected;
            let how = match e.reduce {
                Reduce::Max => "largest value",
                Reduce::Min => "smallest value",
                Reduce::Mean => "average over the cells",
                Reduce::MaxMagnitude => "largest magnitude",
            };
            out.push_str(&format!(
                "\n### {}\n\n**Goal.** {}\n\n1. In ORION, choose **File > Import OpenFOAM Case…** and pick the folder \
                 `{}/{}.case`.\n",
                m.title, m.goal, m.id, m.id
            ));
            for (i, command) in m.run.iter().enumerate() {
                out.push_str(&format!(
                    "{}. In `{}.case`, run `{}`.\n",
                    i + 2,
                    m.id,
                    command.join(" ")
                ));
            }
            out.push_str(&format!(
                "{}. Look at the field `{}` at the last time.\n\n**Expected result.** The {how} of \
                 `{}` is {} {}, within {} percent.\n",
                m.run.len() + 2,
                e.field,
                e.field,
                e.value,
                e.unit,
                e.tolerance_percent
            ));
            if !m.note.is_empty() {
                out.push_str(&format!("\n**Note.** {}\n", m.note));
            }
        }
    }
    out
}
