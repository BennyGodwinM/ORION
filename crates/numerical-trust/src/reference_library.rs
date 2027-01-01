//! The built-in validation reference library a credibility record cites as its
//! code-verification or validation basis. TOR-07-vX3k9qZ.
//!
//! Every entry is a reference case from the catalogue in `docs/implementation-plan.md` §7.1
//! whose acceptance tolerance is stated in `docs/requirements-specification.md` — the
//! requirement ID is part of the stated tolerance so a reviewer can trace it. A catalogue case
//! the specification gives no data source or tolerance for is left out, never given an
//! invented one.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReferenceCase {
    pub id: &'static str,
    pub name: ui_text::Text,
    pub data_source: ui_text::Text,
    pub tolerance: ui_text::Text,
    /// NUM-19: where the tolerance comes from.
    pub tolerance_basis: ui_text::Text,
}

pub const LIBRARY: &[ReferenceCase] = &[
    ReferenceCase {
        id: "roache-gci",
        name: ui_text::text!("numerical_trust.reference_library.roache_grid_convergence_data_set"),
        data_source: ui_text::text!("numerical_trust.reference_library.celik_et_al_2008_j_fluids"),
        tolerance: ui_text::text!("numerical_trust.reference_library.n_1_on_the_gci_and_the"),
        tolerance_basis: ui_text::text!(
            "numerical_trust.reference_library.acceptance_criterion_the_gci_and_observed"
        ),
    },
    ReferenceCase {
        id: "flat-plate-forces",
        name: ui_text::text!("numerical_trust.reference_library.flat_plate_force_coefficients"),
        data_source: ui_text::text!(
            "numerical_trust.reference_library.analytic_flat_plate_force_coefficients"
        ),
        tolerance: ui_text::text!(
            "numerical_trust.reference_library.n_1_on_the_force_coefficients"
        ),
        tolerance_basis: ui_text::text!(
            "numerical_trust.reference_library.acceptance_criterion_force_coefficients"
        ),
    },
    ReferenceCase {
        id: "flat-plate-yplus",
        name: ui_text::text!("numerical_trust.reference_library.flat_plate_y_plus"),
        data_source: ui_text::text!(
            "numerical_trust.reference_library.first_layer_height_from_the_y"
        ),
        tolerance: ui_text::text!("numerical_trust.reference_library.n_10_on_the_solved_y_plus"),
        tolerance_basis: ui_text::text!(
            "numerical_trust.reference_library.acceptance_criterion_the_solved_y_plus"
        ),
    },
    ReferenceCase {
        id: "pipe-wedge",
        name: ui_text::text!("numerical_trust.reference_library.laminar_pipe_flow_wedge_mesh"),
        data_source: ui_text::text!(
            "numerical_trust.reference_library.analytic_laminar_pipe_flow_velocity"
        ),
        tolerance: ui_text::text!("numerical_trust.reference_library.n_2_on_the_velocity_profile"),
        tolerance_basis: ui_text::text!(
            "numerical_trust.reference_library.acceptance_criterion_the_laminar_velocity"
        ),
    },
    ReferenceCase {
        id: "flat-plate-mach6",
        name: ui_text::text!("numerical_trust.reference_library.flat_plate_at_mach_6"),
        data_source: ui_text::text!(
            "numerical_trust.reference_library.eckert_reference_temperature_method"
        ),
        tolerance: ui_text::text!("numerical_trust.reference_library.n_15_on_the_wall_heat_flux"),
        tolerance_basis: ui_text::text!(
            "numerical_trust.reference_library.acceptance_criterion_the_wall_heat_flux"
        ),
    },
];

pub fn find(id: &str) -> Option<&'static ReferenceCase> {
    LIBRARY.iter().find(|r| r.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TOR-07-vX3k9qZ: every reference case the record can cite names its data source and its
    /// stated tolerance, and ids are unique.
    #[test]
    fn test_tor_07_vx3k9qz_every_library_entry_names_source_and_tolerance() {
        assert!(!LIBRARY.is_empty());
        for r in LIBRARY {
            assert!(
                !r.data_source.trim().is_empty(),
                "{} has no data source",
                r.id
            );
            assert!(
                r.tolerance.contains('%'),
                "{} has no stated tolerance",
                r.id
            );
            assert!(
                !r.tolerance_basis.trim().is_empty(),
                "{} has no basis for its tolerance",
                r.id
            );
            assert_eq!(find(r.id), Some(r));
        }
        let mut ids: Vec<_> = LIBRARY.iter().map(|r| r.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), LIBRARY.len());
        assert_eq!(find("no-such-case"), None);
    }

    /// NUM-19: the library script. Every case of the credibility library, and every one of the
    /// reference case definitions behind `orion check-references` (all phases), names a data
    /// source, a tolerance and the basis of that tolerance; none is missing.
    #[test]
    fn test_num_19_no_library_case_lacks_a_source_a_tolerance_or_a_basis() {
        for r in LIBRARY {
            assert!(!r.data_source.trim().is_empty(), "{}: source", r.id);
            assert!(!r.tolerance.trim().is_empty(), "{}: tolerance", r.id);
            assert!(!r.tolerance_basis.trim().is_empty(), "{}: basis", r.id);
        }
        let definitions = crate::reference_definitions::embedded().expect("definitions parse");
        assert!(definitions.len() >= 21, "every catalogue case is defined");
        let report = crate::reference_definitions::check_phase(&definitions, None);
        assert!(
            report.is_complete(),
            "a reference case misses its source, tolerance or basis: {report:?}"
        );
        for d in &definitions {
            assert!(!d.open_data_source.trim().is_empty(), "{}: source", d.id);
            assert!(!d.tolerance_basis.trim().is_empty(), "{}: basis", d.id);
        }
    }
}
