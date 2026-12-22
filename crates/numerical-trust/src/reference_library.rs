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
    pub name: &'static str,
    pub data_source: &'static str,
    pub tolerance: &'static str,
    /// NUM-19: where the tolerance comes from.
    pub tolerance_basis: &'static str,
}

pub const LIBRARY: &[ReferenceCase] = &[
    ReferenceCase {
        id: "roache-gci",
        name: "Roache grid convergence data set",
        data_source: "Celik et al. 2008, J. Fluids Eng. 130(7) 078001, Table 1",
        tolerance: "1% on the GCI and the observed order (MSH-39)",
        tolerance_basis: "Acceptance criterion of MSH-39: the GCI and observed order must reproduce the published table to 1 percent.",
    },
    ReferenceCase {
        id: "flat-plate-forces",
        name: "Flat plate force coefficients",
        data_source: "Analytic flat-plate force coefficients",
        tolerance: "1% on the force coefficients (PHY-20, PST-08)",
        tolerance_basis: "Acceptance criterion of PHY-20 and PST-08: force coefficients agree with the analytic flat-plate values to 1 percent.",
    },
    ReferenceCase {
        id: "flat-plate-yplus",
        name: "Flat plate y-plus",
        data_source: "First-layer height from the y-plus calculator at a stated Reynolds number",
        tolerance: "10% on the solved y-plus (MSH-13)",
        tolerance_basis: "Acceptance criterion of MSH-13: the solved y-plus stays within 10 percent of the calculator target.",
    },
    ReferenceCase {
        id: "pipe-wedge",
        name: "Laminar pipe flow (wedge mesh)",
        data_source: "Analytic laminar pipe-flow velocity profile",
        tolerance: "2% on the velocity profile (MSH-07)",
        tolerance_basis: "Acceptance criterion of MSH-07: the laminar velocity profile agrees with the analytic profile to 2 percent.",
    },
    ReferenceCase {
        id: "flat-plate-mach6",
        name: "Flat plate at Mach 6",
        data_source: "Eckert reference-temperature method",
        tolerance: "15% on the wall heat flux (ADV-04)",
        tolerance_basis: "Acceptance criterion of ADV-04: the wall heat flux is within 15 percent of the reference-temperature method, the accuracy that method itself claims.",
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
