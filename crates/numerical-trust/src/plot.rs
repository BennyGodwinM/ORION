//! MSH-40: the data of the convergence plot — each quantity against the representative cell
//! size `h = N^(-1/d)`, one point per mesh, the Richardson-extrapolated value at `h = 0`, and
//! error bars from the GCI (Celik et al. 2008: the fine mesh's band is `GCI_fine21 · |φ1|`,
//! the medium mesh's `GCI_32 · |φ2|`; the coarse mesh has none).

use crate::gci::cell_size;
use crate::study::{ConvergenceStudy, QuantityResult};

/// One mesh's point.
#[derive(Clone, Debug, PartialEq)]
pub struct PlotPoint {
    /// The mesh's name (`mesh-0` is the coarsest).
    pub name: String,
    pub cells: usize,
    /// Representative cell size `N^(-1/d)`.
    pub h: f64,
    pub value: f64,
    /// Half the error bar's height; `None` for the coarse mesh.
    pub error: Option<f64>,
}

/// One quantity's plot.
#[derive(Clone, Debug, PartialEq)]
pub struct QuantityPlot {
    /// Coarse → fine, as the study lists its meshes.
    pub meshes: Vec<PlotPoint>,
    /// The extrapolated point: always at `h = 0`.
    pub extrapolated: (f64, f64),
}

/// The plot of `result`'s quantity in `study`; `None` when a mesh has no cell count or no final
/// value (a study saved before the values were kept, or one that did not complete).
pub fn quantity_plot(study: &ConvergenceStudy, result: &QuantityResult) -> Option<QuantityPlot> {
    if study.cases.len() != 3 {
        return None;
    }
    let mut meshes = Vec::with_capacity(3);
    for (i, case) in study.cases.iter().enumerate() {
        let cells = case.cell_count?;
        let value = result.quantity.value(&case.final_values?);
        // Coarse → fine: index 2 is Celik's mesh 1 (fine), index 1 is mesh 2 (medium).
        let error = match i {
            2 => Some(result.gci.gci_fine21 * value.abs()),
            1 => Some(result.gci.gci_32 * value.abs()),
            _ => None,
        };
        meshes.push(PlotPoint {
            name: case.name.clone(),
            cells,
            h: cell_size(cells, study.dimension),
            value,
            error,
        });
    }
    Some(QuantityPlot {
        meshes,
        extrapolated: (0.0, result.gci.phi_ext),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gci::{compute_gci, GciInput, SAFETY_FACTOR_THREE_GRID};
    use crate::study::{CaseStatus, ForceValues, OutputQuantity, RefinementRatio};
    use crate::verdict::{asymptotic_range_check, verdict};
    use std::path::Path;

    /// A completed 2:1 study whose Cd follows `0.5 + 2 h²` exactly.
    fn study() -> ConvergenceStudy {
        let base = Path::new("base");
        let mut s = ConvergenceStudy::new(
            1,
            base,
            [base.join("m0"), base.join("m1"), base.join("m2")],
            RefinementRatio::Two,
            vec![OutputQuantity::Cd],
            3.0,
        );
        let cd = |n: f64| 0.5 + 2.0 * n.powf(-2.0 / 3.0);
        for (i, cells) in [1_000usize, 8_000, 64_000].into_iter().enumerate() {
            s.cases[i].cell_count = Some(cells);
            s.cases[i].status = CaseStatus::Done;
            s.cases[i].final_values = Some(ForceValues {
                cd: cd(cells as f64),
                cl: 0.1,
                cm: 0.0,
            });
        }
        let gci = compute_gci(
            &GciInput {
                cell_counts: [64_000, 8_000, 1_000],
                values: [cd(64_000.0), cd(8_000.0), cd(1_000.0)],
                dimension: 3,
            },
            SAFETY_FACTOR_THREE_GRID,
        )
        .unwrap();
        s.results = vec![QuantityResult {
            quantity: OutputQuantity::Cd,
            gci,
            verdict: verdict(gci.gci_fine21, 3.0).unwrap(),
            asymptotic: asymptotic_range_check(gci.asymptotic_ratio),
        }];
        s
    }

    /// MSH-40: the plot data equals the computed table (each mesh's cell size and value, the
    /// GCI error bars) and the extrapolated point is at zero cell size.
    #[test]
    fn test_msh_40_plot_data_equals_the_table_and_extrapolates_to_zero_cell_size() {
        let s = study();
        let result = &s.results[0];
        let plot = quantity_plot(&s, result).unwrap();
        assert_eq!(plot.meshes.len(), 3);
        for (point, case) in plot.meshes.iter().zip(&s.cases) {
            let cells = case.cell_count.unwrap();
            assert_eq!(point.cells, cells);
            assert_eq!(point.value, case.final_values.unwrap().cd);
            assert_eq!(point.h, (cells as f64).powf(-1.0 / 3.0));
        }
        // Coarse → fine: h falls.
        assert!(plot.meshes[0].h > plot.meshes[1].h && plot.meshes[1].h > plot.meshes[2].h);
        assert_eq!(plot.extrapolated, (0.0, result.gci.phi_ext));
        // An exact h² series extrapolates to its limit.
        assert!((plot.extrapolated.1 - 0.5).abs() < 1e-9, "{plot:?}");
        assert_eq!(
            plot.meshes[2].error,
            Some(result.gci.gci_fine21 * plot.meshes[2].value)
        );
        assert_eq!(
            plot.meshes[1].error,
            Some(result.gci.gci_32 * plot.meshes[1].value)
        );
        assert_eq!(plot.meshes[0].error, None);
        // The fine mesh's error bar reaches the extrapolated value (Fs = 1.25 > 1).
        let fine = &plot.meshes[2];
        assert!((fine.value - plot.extrapolated.1).abs() <= fine.error.unwrap());
    }

    #[test]
    fn test_msh_40_no_plot_without_final_values() {
        let mut s = study();
        s.cases[1].final_values = None;
        assert_eq!(quantity_plot(&s, &s.results[0].clone()), None);
    }
}
