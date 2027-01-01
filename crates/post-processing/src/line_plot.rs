//! PST-05: a variable plotted along a line from a start point to an end point. The line is
//! sampled at evenly spaced points (both ends included); each sample is the variable's value at
//! that point, reconstructed linearly from the cell whose centre is nearest
//! (`derived_fields::reconstruct_scalar_at`, exact for a field that is affine in space). A point
//! outside the mesh's bounding box has no value: it is reported, never extrapolated.

use crate::derived_fields::{reconstruct_scalar_at, reconstruct_vector_at};
use crate::field_reader::ResultFields;
use crate::poly_mesh::PolyMesh;

/// The most samples a line takes (each needs a nearest-cell search).
pub const MAX_SAMPLES: usize = 10_000;

/// What along the line is plotted: a scalar field, or a vector field's component or magnitude.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LineVariable {
    Scalar(String),
    /// A vector field's component, 0 = x, 1 = y, 2 = z.
    Component(String, usize),
    Magnitude(String),
}

impl LineVariable {
    /// The name shown in the variable list and on the plot's axis (`U magnitude`, `Ux`, `p`).
    pub fn label(&self) -> String {
        match self {
            LineVariable::Scalar(n) => n.clone(),
            LineVariable::Component(n, i) => format!("{n}{}", ["x", "y", "z"][(*i).min(2)]),
            // not-ui-text: also used as the CSV column name
            LineVariable::Magnitude(n) => format!("{n} magnitude"),
        }
    }

    /// Every variable the loaded fields give: each scalar field, and each vector field's
    /// magnitude and components, in field-name order.
    pub fn all(fields: &ResultFields, cell_count: usize) -> Vec<LineVariable> {
        let mut out = Vec::new();
        for name in fields.fields.keys() {
            if fields.scalar_slice(name, cell_count).is_some() {
                out.push(LineVariable::Scalar(name.clone()));
            } else if fields.vector_slice(name, cell_count).is_some() {
                out.push(LineVariable::Magnitude(name.clone()));
                for i in 0..3 {
                    out.push(LineVariable::Component(name.clone(), i));
                }
            }
        }
        out
    }
}

/// One sample along the line.
#[derive(Clone, Debug, PartialEq)]
pub struct LineSample {
    /// Distance from the start point, in the mesh's length unit (metres).
    pub distance: f64,
    pub point: [f64; 3],
    /// The value, or why there is none at this point.
    pub value: Result<f64, String>,
}

/// The evenly spaced points from `start` to `end`, both included (`n` at least 2).
pub fn line_points(start: [f64; 3], end: [f64; 3], n: usize) -> Vec<[f64; 3]> {
    let n = n.max(2);
    (0..n)
        .map(|i| {
            let t = i as f64 / (n - 1) as f64;
            [
                start[0] + t * (end[0] - start[0]),
                start[1] + t * (end[1] - start[1]),
                start[2] + t * (end[2] - start[2]),
            ]
        })
        .collect()
}

/// PST-05: samples `variable` at `n` points from `start` to `end`. The error says why there
/// is no plot at all (an unknown variable, too many points, a zero-length line).
pub fn sample_line(
    mesh: &PolyMesh,
    fields: &ResultFields,
    resolved: [bool; 3],
    variable: &LineVariable,
    start: [f64; 3],
    end: [f64; 3],
    n: usize,
) -> Result<Vec<LineSample>, String> {
    if !(2..=MAX_SAMPLES).contains(&n) {
        return Err(ui_text::tr!(
            "post_processing.line_plot.the_number_of_points_must_be",
            MAX_SAMPLES = MAX_SAMPLES
        ));
    }
    let length =
        ((end[0] - start[0]).powi(2) + (end[1] - start[1]).powi(2) + (end[2] - start[2]).powi(2))
            .sqrt();
    if !(length > 0.0 && length.is_finite()) {
        return Err(ui_text::tr!("post_processing.line_plot.the_start_and_end_points_are").into());
    }
    let cells = mesh.cell_centers.len();
    let unknown = || {
        ui_text::tr!(
            "post_processing.line_plot.is_not_in_this_case_s",
            label = variable.label()
        )
    };
    let values = match variable {
        LineVariable::Scalar(name) => {
            Values::Scalar(fields.scalar_values(name, cells).ok_or_else(unknown)?)
        }
        LineVariable::Component(name, _) | LineVariable::Magnitude(name) => {
            Values::Vector(fields.vector_values(name, cells).ok_or_else(unknown)?)
        }
    };
    let bounds = crate::cut_plane::bounds(&mesh.cell_centers).ok_or(ui_text::tr!(
        "post_processing.line_plot.the_mesh_has_no_cells"
    ))?;
    let tolerance = 1e-9 * length;
    Ok(line_points(start, end, n)
        .into_iter()
        .enumerate()
        .map(|(i, point)| {
            let distance = length * i as f64 / (n - 1) as f64;
            // Only points within the box of the cell centres (on the axes the mesh resolves)
            // have a value: beyond it the reconstruction would extrapolate.
            let (min, max) = bounds;
            let inside = (0..3).all(|a| {
                !resolved[a] || (point[a] >= min[a] - tolerance && point[a] <= max[a] + tolerance)
            });
            let value = if inside {
                crate::cut_plane::nearest_cell(point, &mesh.cell_centers)
                    .ok_or_else(|| {
                        ui_text::tr!("post_processing.line_plot.no_cell_near_this_point")
                            .to_string()
                    })
                    .and_then(|cell| values.at(mesh, resolved, cell, point, variable))
            } else {
                Err(
                    ui_text::tr!("post_processing.line_plot.outside_the_mesh_s_cell_centres")
                        .to_string(),
                )
            };
            LineSample {
                distance,
                point,
                value,
            }
        })
        .collect())
}

/// A field's per-cell values, read once per line.
enum Values {
    Scalar(Vec<f64>),
    Vector(Vec<[f64; 3]>),
}

impl Values {
    /// The variable at `point`, reconstructed from `cell`.
    fn at(
        &self,
        mesh: &PolyMesh,
        resolved: [bool; 3],
        cell: usize,
        point: [f64; 3],
        variable: &LineVariable,
    ) -> Result<f64, String> {
        match self {
            Values::Scalar(v) => {
                reconstruct_scalar_at(point, cell, mesh, resolved, v).map_err(|e| e.to_string())
            }
            Values::Vector(v) => {
                let u = reconstruct_vector_at(point, cell, mesh, resolved, v)
                    .map_err(|e| e.to_string())?;
                Ok(match variable {
                    LineVariable::Component(_, i) => u[(*i).min(2)],
                    _ => (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt(),
                })
            }
        }
    }
}

/// The samples as CSV: `distance,x,y,z,<variable>` (an empty value where there is none).
pub fn samples_csv(samples: &[LineSample], variable: &LineVariable) -> String {
    // not-ui-text: CSV header
    let mut out = format!("distance,x,y,z,{}\n", variable.label());
    for s in samples {
        let v = s.value.as_ref().map(|v| v.to_string()).unwrap_or_default();
        out.push_str(&format!(
            "{},{},{},{},{v}\n",
            s.distance, s.point[0], s.point[1], s.point[2]
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field_reader::FieldData;

    /// A 6 x 4 x 3 grid of unit cells with an affine scalar field and an affine vector field.
    fn grid() -> (PolyMesh, ResultFields) {
        let (nx, ny, nz) = (6usize, 4usize, 3usize);
        let index = |i: usize, j: usize, k: usize| (k * ny + j) * nx + i;
        let mut centers = vec![[0.0; 3]; nx * ny * nz];
        let mut neighbours = vec![Vec::new(); nx * ny * nz];
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let me = index(i, j, k);
                    centers[me] = [i as f64 + 0.5, j as f64 + 0.5, k as f64 + 0.5];
                    for (di, dj, dk) in [(1, 0, 0), (0, 1, 0), (0, 0, 1)] {
                        let (a, b, c) = (i + di, j + dj, k + dk);
                        if a < nx && b < ny && c < nz {
                            let other = index(a, b, c);
                            neighbours[me].push(other);
                            neighbours[other].push(me);
                        }
                    }
                }
            }
        }
        let p = |c: [f64; 3]| 2.0 * c[0] - 3.0 * c[1] + 0.5 * c[2] + 1.0;
        let u = |c: [f64; 3]| [c[1], -c[0], 2.0];
        let mut fields = ResultFields::default();
        fields.fields.insert(
            "p".into(),
            FieldData::Scalars(centers.iter().map(|c| p(*c)).collect()),
        );
        fields.fields.insert(
            "U".into(),
            FieldData::Vectors(centers.iter().map(|c| u(*c)).collect()),
        );
        let mesh = PolyMesh {
            cell_centers: centers,
            cell_neighbours: crate::compact_mesh::CellAdjacency::from_lists(&neighbours),
            ..Default::default()
        };
        (mesh, fields)
    }

    /// PST-05 pass criterion: the line plot of a reference profile equals the sampled values at
    /// 100 points. The reference profile is the affine field's exact value along the line.
    #[test]
    fn test_pst_05_line_of_a_reference_profile_at_100_points() {
        let (mesh, fields) = grid();
        let resolved = crate::derived_fields::resolved_axes(&mesh);
        let (start, end) = ([0.5, 0.5, 0.5], [5.5, 3.5, 2.5]);
        let samples = sample_line(
            &mesh,
            &fields,
            resolved,
            &LineVariable::Scalar("p".into()),
            start,
            end,
            100,
        )
        .unwrap();
        assert_eq!(samples.len(), 100);
        let length = (25.0f64 + 9.0 + 4.0).sqrt();
        for (i, s) in samples.iter().enumerate() {
            let t = i as f64 / 99.0;
            let x = [0.5 + 5.0 * t, 0.5 + 3.0 * t, 0.5 + 2.0 * t];
            let exact = 2.0 * x[0] - 3.0 * x[1] + 0.5 * x[2] + 1.0;
            let got = *s.value.as_ref().unwrap();
            assert!((got - exact).abs() < 1e-9, "point {i}: {got} vs {exact}");
            assert!((s.distance - length * t).abs() < 1e-12);
        }
        assert_eq!(samples[0].point, start);
        assert_eq!(samples[99].point, end);
        // The vector field: magnitude and a component.
        let mag = sample_line(
            &mesh,
            &fields,
            resolved,
            &LineVariable::Magnitude("U".into()),
            start,
            end,
            10,
        )
        .unwrap();
        for s in &mag {
            let [x, y, _] = s.point;
            let exact = (y * y + x * x + 4.0).sqrt();
            assert!((s.value.as_ref().unwrap() - exact).abs() < 1e-9);
        }
        let uy = sample_line(
            &mesh,
            &fields,
            resolved,
            &LineVariable::Component("U".into(), 1),
            start,
            end,
            10,
        )
        .unwrap();
        assert!((uy[9].value.as_ref().unwrap() + 5.5).abs() < 1e-9);
    }

    #[test]
    fn points_outside_the_mesh_have_no_value_and_bad_input_is_refused() {
        let (mesh, fields) = grid();
        let resolved = crate::derived_fields::resolved_axes(&mesh);
        let p = LineVariable::Scalar("p".into());
        let s = sample_line(
            &mesh,
            &fields,
            resolved,
            &p,
            [-2.0, 1.0, 1.0],
            [3.0, 1.0, 1.0],
            6,
        )
        .unwrap();
        assert!(s[0].value.is_err() && s[1].value.is_err());
        assert!(s[5].value.is_ok());
        let e = sample_line(&mesh, &fields, resolved, &p, [1.0; 3], [1.0; 3], 10).unwrap_err();
        assert!(e.contains("the same"), "{e}");
        let e = sample_line(&mesh, &fields, resolved, &p, [0.0; 3], [1.0; 3], 1).unwrap_err();
        assert!(e.contains("2 to"), "{e}");
        let t = LineVariable::Scalar("T".into());
        let e = sample_line(&mesh, &fields, resolved, &t, [0.0; 3], [1.0; 3], 5).unwrap_err();
        assert!(e.contains("T is not in this case's results"), "{e}");
    }

    #[test]
    fn variables_and_csv() {
        let (mesh, fields) = grid();
        let all = LineVariable::all(&fields, mesh.cell_centers.len());
        let labels: Vec<String> = all.iter().map(LineVariable::label).collect();
        assert_eq!(labels, ["U magnitude", "Ux", "Uy", "Uz", "p"]);
        let samples = vec![
            LineSample {
                distance: 0.0,
                point: [0.0, 0.0, 0.0],
                value: Err("outside".into()),
            },
            LineSample {
                distance: 1.5,
                point: [1.5, 0.0, 0.0],
                value: Ok(2.25),
            },
        ];
        assert_eq!(
            samples_csv(&samples, &all[1]),
            "distance,x,y,z,Ux\n0,0,0,0,\n1.5,1.5,0,0,2.25\n"
        );
    }
}
