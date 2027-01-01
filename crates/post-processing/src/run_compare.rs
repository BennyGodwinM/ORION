//! PST-11: compares two runs on the same mesh as a difference field: for every cell field both
//! runs wrote, second minus first, cell by cell (a vector component by component), with its
//! largest magnitude and RMS over the cells. Two identical runs give zero in every cell.
//!
//! The runs must share the mesh: the same cell count, faces and owners, and points equal within
//! 1e-9 of the mesh extent (a mesh written again at the same precision). A field only one run
//! wrote is named, not differenced.

use crate::field_reader::{FieldData, FieldValue, ResultFields};
use crate::vtk_export::ExportMesh;
use std::collections::BTreeMap;

/// One field's difference.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldDifference {
    pub name: String,
    pub unit: String,
    /// Second minus first, per cell.
    pub values: Vec<FieldValue>,
    /// The largest |difference| (a vector's magnitude) over the cells.
    pub max_abs: f64,
    /// The root-mean-square of the difference (a vector's magnitude) over the cells.
    pub rms: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RunComparison {
    pub cell_count: usize,
    pub fields: Vec<FieldDifference>,
    /// Fields only the first or only the second run wrote.
    pub only_in_first: Vec<String>,
    pub only_in_second: Vec<String>,
}

impl RunComparison {
    /// The differences as result fields named `<field>_diff` (for a VTK export).
    pub fn as_result_fields(&self) -> ResultFields {
        let mut fields = BTreeMap::new();
        let mut units = BTreeMap::new();
        for d in &self.fields {
            let name = format!("{}_diff", d.name);
            fields.insert(
                name.clone(),
                FieldData::from_values(d.values.iter().copied()),
            );
            units.insert(name, d.unit.clone());
        }
        ResultFields {
            fields,
            units,
            skipped: BTreeMap::new(),
        }
    }
}

/// Checks that `a` and `b` are the same mesh.
pub fn same_mesh(a: &ExportMesh, b: &ExportMesh) -> Result<(), String> {
    let differ = |why: &str| {
        Err(ui_text::tr!(
            "post_processing.run_compare.the_two_runs_are_on_different",
            why = why
        ))
    };
    if a.cell_count() != b.cell_count() {
        return differ(&ui_text::tr!(
            "post_processing.run_compare.cells_against",
            cell_count = a.cell_count(),
            cell_count2 = b.cell_count()
        ));
    }
    if a.faces != b.faces || a.owner != b.owner || a.neighbour != b.neighbour {
        return differ(ui_text::tr!(
            "post_processing.run_compare.their_faces_differ"
        ));
    }
    if a.points.len() != b.points.len() {
        return differ(ui_text::tr!(
            "post_processing.run_compare.their_point_counts_differ"
        ));
    }
    let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &a.points {
        for i in 0..3 {
            min[i] = min[i].min(p[i]);
            max[i] = max[i].max(p[i]);
        }
    }
    let extent = (0..3).map(|i| max[i] - min[i]).fold(0.0_f64, f64::max);
    let tol = 1e-9 * extent.max(f64::MIN_POSITIVE);
    if a.points
        .iter()
        .zip(&b.points)
        .any(|(p, q)| (0..3).any(|i| (p[i] - q[i]).abs() > tol))
    {
        return differ(ui_text::tr!(
            "post_processing.run_compare.their_points_have_moved"
        ));
    }
    Ok(())
}

fn magnitude(v: &FieldValue) -> f64 {
    match v {
        FieldValue::Scalar(x) => x.abs(),
        FieldValue::Vector(v) => (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(),
    }
}

/// The difference `second - first` of every field both wrote, over `cell_count` cells.
pub fn compare_fields(
    first: &ResultFields,
    second: &ResultFields,
    cell_count: usize,
) -> Result<RunComparison, String> {
    let mut fields = Vec::new();
    let mut only_in_first = Vec::new();
    for (name, a) in &first.fields {
        let Some(b) = second.fields.get(name) else {
            only_in_first.push(name.clone());
            continue;
        };
        let mut values = Vec::with_capacity(cell_count);
        for cell in 0..cell_count {
            let (Some(x), Some(y)) = (a.value_at(cell), b.value_at(cell)) else {
                return Err(ui_text::tr!(
                    "post_processing.run_compare.the_field_has_too_few_values",
                    name = name
                ));
            };
            values.push(match (x, y) {
                (FieldValue::Scalar(x), FieldValue::Scalar(y)) => FieldValue::Scalar(y - x),
                (FieldValue::Vector(x), FieldValue::Vector(y)) => {
                    FieldValue::Vector([y[0] - x[0], y[1] - x[1], y[2] - x[2]])
                }
                _ => {
                    return Err(ui_text::tr!(
                        "post_processing.run_compare.the_field_is_a_scalar_in",
                        name = name
                    ))
                }
            });
        }
        let mags: Vec<f64> = values.iter().map(magnitude).collect();
        let max_abs = mags.iter().fold(0.0_f64, |m, v| m.max(*v));
        let rms = if cell_count > 0 {
            (mags.iter().map(|v| v * v).sum::<f64>() / cell_count as f64).sqrt()
        } else {
            0.0
        };
        fields.push(FieldDifference {
            name: name.clone(),
            unit: first.unit(name).to_string(),
            values,
            max_abs,
            rms,
        });
    }
    let only_in_second = second
        .fields
        .keys()
        .filter(|n| !first.fields.contains_key(*n))
        .cloned()
        .collect();
    Ok(RunComparison {
        cell_count,
        fields,
        only_in_first,
        only_in_second,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slice::tests::box_mesh;

    fn fields(p: Vec<f64>, u: Vec<[f64; 3]>, extra: bool) -> ResultFields {
        let mut f = BTreeMap::new();
        f.insert("p".to_string(), FieldData::Scalars(p));
        f.insert("U".to_string(), FieldData::Vectors(u));
        if extra {
            f.insert("k".to_string(), FieldData::Uniform(FieldValue::Scalar(1.0)));
        }
        let mut units = BTreeMap::new();
        units.insert("p".to_string(), "Pa".to_string());
        ResultFields {
            fields: f,
            units,
            skipped: BTreeMap::new(),
        }
    }

    /// PST-11: the difference field of two identical runs is zero in all cells.
    #[test]
    fn test_pst_11_identical_runs_differ_by_zero_in_every_cell() {
        let p: Vec<f64> = (0..8).map(|i| 100.0 + i as f64 * 0.37).collect();
        let u: Vec<[f64; 3]> = (0..8).map(|i| [i as f64, -2.0, 0.5]).collect();
        let a = fields(p.clone(), u.clone(), false);
        let c = compare_fields(&a, &a.clone(), 8).unwrap();
        assert_eq!(c.fields.len(), 2);
        for d in &c.fields {
            assert_eq!(d.values.len(), 8);
            assert!(d.values.iter().all(|v| magnitude(v) == 0.0), "{d:?}");
            assert_eq!((d.max_abs, d.rms), (0.0, 0.0));
        }
        let mesh = box_mesh(4, 2, [2.0, 1.0, 0.5]);
        assert!(same_mesh(&mesh, &mesh.clone()).is_ok());
    }

    #[test]
    fn a_changed_run_gives_its_difference_and_names_unshared_fields() {
        let p: Vec<f64> = vec![1.0; 4];
        let u = vec![[0.0; 3]; 4];
        let a = fields(p.clone(), u.clone(), true);
        let mut p2 = p.clone();
        p2[2] = 4.0;
        let mut u2 = u.clone();
        u2[1] = [3.0, 4.0, 0.0];
        let b = fields(p2, u2, false);
        let c = compare_fields(&a, &b, 4).unwrap();
        let p_diff = c.fields.iter().find(|d| d.name == "p").unwrap();
        assert_eq!(p_diff.values[2], FieldValue::Scalar(3.0));
        assert_eq!(p_diff.max_abs, 3.0);
        assert!((p_diff.rms - 1.5).abs() < 1e-12);
        assert_eq!(p_diff.unit, "Pa");
        let u_diff = c.fields.iter().find(|d| d.name == "U").unwrap();
        assert_eq!(u_diff.max_abs, 5.0);
        assert_eq!(c.only_in_first, vec!["k".to_string()]);
        assert!(c.only_in_second.is_empty());
        let rf = c.as_result_fields();
        assert!(rf.fields.contains_key("p_diff") && rf.fields.contains_key("U_diff"));
        assert_eq!(rf.unit("p_diff"), "Pa");
    }

    #[test]
    fn different_meshes_are_refused_with_the_reason() {
        let a = box_mesh(4, 2, [2.0, 1.0, 0.5]);
        let b = box_mesh(2, 2, [2.0, 1.0, 0.5]);
        assert!(same_mesh(&a, &b).unwrap_err().contains("8 cells against 4"));
        let mut moved = a.clone();
        moved.points[0][0] += 0.01;
        assert!(same_mesh(&a, &moved)
            .unwrap_err()
            .contains("points have moved"));
    }
}
