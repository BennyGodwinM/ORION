//! The simulation credibility record (NUM-15): the mesh checks, the convergence report (mesh and
//! iterative), the uncertainty, and the validation comparison (basis and measured-data
//! comparison), plus the code-verification basis — every item always listed, a missing one
//! marked "Not Done" rather than left out. TOR-07-96GojK7 / TOR-07-vX3k9qZ / TOR-07-6iiNBJ9.

use crate::reference_library::{self, ReferenceCase};
use crate::study::MeshStudy;
use run_control::history::{RunRecord, RunStatusRecord};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

/// The exact text a missing item shows (TOR-07-96GojK7).
pub const NOT_DONE: ui_text::Text = ui_text::text!("numerical_trust.credibility.not_done");

/// TOR-06-7j3FtMm: the flag a record carries, in its card and in its report lines, when the mesh
/// the results were built on is out of date (a rollback or suppression changed what it was built
/// from). The line reads `<FLAG>: <what changed and the next action>`.
pub const OUT_OF_DATE_MESH_FLAG: ui_text::Text =
    ui_text::text!("numerical_trust.credibility.out_of_date_mesh_flag");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    /// NUM-15: the mesh's checkMesh quality checks.
    MeshChecks,
    MeshConvergence,
    IterativeConvergence,
    /// NUM-15 / NUM-09: the numerical uncertainty of the run's coefficients.
    Uncertainty,
    CodeVerificationBasis,
    ValidationBasis,
    /// NUM-15 / NUM-12: the comparison of the result with measured data.
    ValidationComparison,
}

impl ItemKind {
    pub const ALL: [ItemKind; 7] = [
        ItemKind::MeshChecks,
        ItemKind::MeshConvergence,
        ItemKind::IterativeConvergence,
        ItemKind::Uncertainty,
        ItemKind::CodeVerificationBasis,
        ItemKind::ValidationBasis,
        ItemKind::ValidationComparison,
    ];

    /// The S-06 wireframe's row labels.
    pub fn label(self) -> &'static str {
        match self {
            ItemKind::MeshChecks => ui_text::tr!("numerical_trust.credibility.mesh_checks"),
            ItemKind::Uncertainty => ui_text::tr!("numerical_trust.credibility.uncertainty"),
            ItemKind::ValidationComparison => {
                ui_text::tr!("numerical_trust.credibility.validation_comparison")
            }
            ItemKind::MeshConvergence => {
                ui_text::tr!("numerical_trust.credibility.mesh_convergence_gci")
            }
            ItemKind::IterativeConvergence => {
                ui_text::tr!("numerical_trust.credibility.iterative_convergence")
            }
            ItemKind::CodeVerificationBasis => {
                ui_text::tr!("numerical_trust.credibility.code_verification_basis")
            }
            ItemKind::ValidationBasis => {
                ui_text::tr!("numerical_trust.credibility.validation_basis")
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemStatus {
    Done(String),
    NotDone,
    /// Not Done, with the reason shown after it (issue #40: why no study counts for the run) —
    /// the whole text, starting with `NOT_DONE`.
    NotDoneBecause(String),
}

impl ItemStatus {
    /// Not Done, followed by `reason`.
    pub fn not_done_because(reason: &str) -> Self {
        ItemStatus::NotDoneBecause(format!("{NOT_DONE} — {reason}"))
    }

    pub fn text(&self) -> &str {
        match self {
            ItemStatus::Done(detail) | ItemStatus::NotDoneBecause(detail) => detail,
            ItemStatus::NotDone => NOT_DONE.get(),
        }
    }

    pub fn is_done(&self) -> bool {
        matches!(self, ItemStatus::Done(_))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CredibilityItem {
    pub kind: ItemKind,
    pub status: ItemStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CredibilityRecord {
    pub run_id: String,
    /// Always every item of `ItemKind::ALL`, in that order.
    pub items: Vec<CredibilityItem>,
    /// TOR-06-7j3FtMm: set when the results were built on an out-of-date mesh — the sentence
    /// naming the change (see `OUT_OF_DATE_MESH_FLAG`); `None` while the mesh is current.
    pub out_of_date_mesh: Option<String>,
    /// MIL-05: the assumptions and limitations register, once the application has set it
    /// (`with_assumptions`); `None` leaves it out of the report lines.
    pub assumptions: Option<Vec<crate::assumptions::Assumption>>,
    /// MIL-02: the intended use and each acceptability criterion's pass or fail, as report
    /// lines (`Acceptability::report_lines`); `None` leaves them out.
    pub acceptability: Option<Vec<String>>,
    /// FAA-01: the compliance claim lines (`ComplianceLink::lines`), when the run is linked to
    /// one; `None` and an empty list both show no claim.
    pub compliance: Option<Vec<String>>,
}

impl CredibilityRecord {
    pub fn item(&self, kind: ItemKind) -> &CredibilityItem {
        self.items
            .iter()
            .find(|i| i.kind == kind)
            .expect("a credibility record always lists every item")
    }

    /// TOR-06-7j3FtMm: this record with the out-of-date-mesh flag set (or cleared).
    pub fn with_out_of_date_mesh(mut self, detail: Option<String>) -> Self {
        self.out_of_date_mesh = detail;
        self
    }

    /// MIL-05: this record with its assumptions and limitations register.
    pub fn with_assumptions(mut self, entries: Vec<crate::assumptions::Assumption>) -> Self {
        self.assumptions = Some(entries);
        self
    }

    /// TOR-07-6iiNBJ9: the record as plain-text report lines (heading, then one line per item).
    /// TOR-06-7j3FtMm: a record built on an out-of-date mesh has the flag line right after the
    /// heading.
    pub fn report_lines(&self) -> Vec<String> {
        let mut lines = vec![ui_text::tr!(
            "numerical_trust.credibility.credibility_record_run",
            run_id = self.run_id
        )];
        if let Some(detail) = &self.out_of_date_mesh {
            lines.push(flag_line(detail));
        }
        for item in &self.items {
            lines.push(format!("{}: {}", item.kind.label(), item.status.text()));
        }
        if let Some(acceptability) = &self.acceptability {
            lines.extend(acceptability.iter().cloned());
        }
        if let Some(entries) = &self.assumptions {
            lines.extend(crate::assumptions::report_lines(entries));
        }
        if let Some(compliance) = &self.compliance {
            lines.extend(compliance.iter().cloned());
        }
        lines
    }
}

/// The report line for a record built on an out-of-date mesh.
pub fn flag_line(detail: &str) -> String {
    format!("{OUT_OF_DATE_MESH_FLAG}: {detail}")
}

/// Sets, replaces or removes the out-of-date-mesh flag line in report lines already attached to
/// a report (TOR-06-7j3FtMm: a record attached before the mesh went out of date must say so, and
/// one attached before a re-mesh must stop saying so). The line goes right after the heading.
pub fn apply_flag_to_lines(lines: &mut Vec<String>, detail: Option<&str>) {
    let prefix = format!("{OUT_OF_DATE_MESH_FLAG}: ");
    lines.retain(|l| !l.starts_with(&prefix));
    if let Some(detail) = detail {
        lines.insert(1.min(lines.len()), flag_line(detail));
    }
}

/// The library references the user has recorded for one run.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunBases {
    pub code_verification: Option<String>,
    pub validation: Option<String>,
}

/// Every run's recorded bases, in `<project>.credibility.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CredibilityStore {
    pub runs: BTreeMap<String, RunBases>,
    /// MIL-05: the assumptions and limitations the user added to the project's register (the
    /// ones that follow from the setup are worked out, not stored).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub user_assumptions: Vec<String>,
    /// MIL-02: the study's intended use and acceptability criteria.
    #[serde(
        default,
        skip_serializing_if = "crate::criteria::Acceptability::is_empty"
    )]
    pub acceptability: crate::criteria::Acceptability,
    /// MIL-01: who the V&V report names as the author of its activities (no accounts exist, so
    /// the user types it; empty reads as not provided).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    /// FAA-01: each run's compliance claim, by run id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub compliance: BTreeMap<String, crate::compliance::ComplianceLink>,
}

impl CredibilityStore {
    pub fn path(project_dir: &Path, project_name: &str) -> PathBuf {
        project_dir.join(format!("{project_name}.credibility.json"))
    }

    /// A missing file means no basis has been recorded yet; an unreadable one is an error.
    pub fn load(project_dir: &Path, project_name: &str) -> io::Result<Self> {
        let path = Self::path(project_dir, project_name);
        if !path.exists() {
            return Ok(Self::default());
        }
        project_store::atomic_write::load_json(&path)
    }

    pub fn save(&self, project_dir: &Path, project_name: &str) -> io::Result<()> {
        project_store::atomic_write::save_json(&Self::path(project_dir, project_name), self)
    }

    pub fn bases_for(&self, run_id: &str) -> RunBases {
        self.runs.get(run_id).cloned().unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownReference(pub String);

impl std::fmt::Display for UnknownReference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            ui_text::tr!(
                "numerical_trust.credibility.the_credibility_record_cites_reference",
                value = self.0
            )
        )
    }
}

/// TOR-07-vX3k9qZ / NUM-19: a cited reference shows its name, its data source, its stated
/// tolerance and the basis of that tolerance.
pub fn reference_text(r: &ReferenceCase) -> String {
    ui_text::tr!(
        "numerical_trust.credibility.library_data_source_tolerance_basis_of",
        r = r.name,
        data_source = r.data_source,
        tolerance = r.tolerance,
        tolerance_basis = r.tolerance_basis
    )
}

fn basis_status(id: &Option<String>) -> Result<ItemStatus, UnknownReference> {
    match id {
        None => Ok(ItemStatus::NotDone),
        Some(id) => reference_library::find(id)
            .map(|r| ItemStatus::Done(reference_text(r)))
            .ok_or_else(|| UnknownReference(id.clone())),
    }
}

fn other_run_status(other: &str) -> ItemStatus {
    ItemStatus::not_done_because(&ui_text::tr!(
        "numerical_trust.credibility.the_latest_convergence_study_of_this",
        other = other
    ))
}

/// Issue #40: the mesh-convergence item's text when no study counts for the run.
pub const NO_STUDY_REASON: ui_text::Text =
    ui_text::text!("numerical_trust.credibility.no_study_reason");
pub const LEGACY_STUDY_REASON: ui_text::Text =
    ui_text::text!("numerical_trust.credibility.legacy_study_reason");

/// NUM-15: the evidence the application holds for a run beyond the run history and the study
/// store: the three items below are `Done` only when the text is given.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunEvidence {
    /// The mesh's checkMesh checks, when a mesh was checked.
    pub mesh_checks: Option<Vec<meshing::quality_parser::QualityCheck>>,
    /// The run's numerical-uncertainty lines (`NumericalUncertainty` one per coefficient).
    pub uncertainty: Vec<String>,
    /// A measured-data set the result was compared with: (file name, rows).
    pub measured_comparison: Option<(String, usize)>,
}

/// NUM-15: the mesh-checks item: Done with the pass count (and the failing checks by name), Not
/// Done when no mesh was checked.
pub fn mesh_checks_status(checks: Option<&[meshing::quality_parser::QualityCheck]>) -> ItemStatus {
    let gating: Vec<_> = match checks {
        Some(c) => c.iter().filter(|c| c.advisory.is_none()).collect(),
        None => Vec::new(),
    };
    if gating.is_empty() {
        return ItemStatus::not_done_because(ui_text::tr!(
            "numerical_trust.credibility.no_checkmesh_result_for_this_mesh"
        ));
    }
    let passed = gating.iter().filter(|c| c.passed).count();
    let failed: Vec<&str> = gating
        .iter()
        .filter(|c| !c.passed)
        .map(|c| c.name.as_str())
        .collect();
    if failed.is_empty() {
        ItemStatus::Done(ui_text::tr!(
            "numerical_trust.credibility.done_of_checks_passed",
            passed = passed,
            gating = gating.len()
        ))
    } else {
        ItemStatus::Done(ui_text::tr!(
            "numerical_trust.credibility.done_of_checks_passed_failed",
            passed = passed,
            gating = gating.len(),
            failed = failed.join(", ")
        ))
    }
}

/// NUM-15: the uncertainty item: Done when at least one coefficient has a combined numerical
/// uncertainty (a line `... numerical uncertainty <value> (...)`), Not Done otherwise.
pub fn uncertainty_status(lines: &[String]) -> ItemStatus {
    let quantified: Vec<&String> = lines
        .iter()
        .filter(|l| l.contains("numerical uncertainty") && !l.contains("unquantified"))
        .collect();
    if quantified.is_empty() {
        return ItemStatus::not_done_because(ui_text::tr!(
            "numerical_trust.credibility.no_coefficient_of_this_run_has"
        ));
    }
    ItemStatus::Done(ui_text::tr!(
        "numerical_trust.credibility.done_of_coefficients_quantified",
        quantified = quantified.len(),
        value = lines.len()
    ))
}

/// NUM-15: the validation-comparison item: Done when a measured-data set was compared.
pub fn comparison_status(measured: Option<&(String, usize)>) -> ItemStatus {
    match measured {
        Some((file, rows)) => ItemStatus::Done(ui_text::tr!(
            "numerical_trust.credibility.done_compared_with_measured_data_rows",
            file = file,
            rows = rows
        )),
        None => ItemStatus::not_done_because(ui_text::tr!(
            "numerical_trust.credibility.no_measured_data_was_loaded_for"
        )),
    }
}

/// TOR-07-96GojK7: builds the record for `run` with no evidence beyond the study and the bases
/// (`build_record_with` takes the rest). Mesh convergence comes from `mesh`
/// (`StudyStore::mesh_study_for_run`): Done only for a completed study that covers this very
/// run; otherwise Not Done, saying why — no study, a study of another run, or a study saved
/// before studies recorded their run (issue #40). Iterative convergence comes from the run's
/// own status (only a run that met its convergence criteria counts); the two bases from the
/// references recorded for the run.
pub fn build_record(
    run: &RunRecord,
    mesh: MeshStudy<'_>,
    bases: &RunBases,
) -> Result<CredibilityRecord, UnknownReference> {
    build_record_with(run, mesh, bases, &RunEvidence::default())
}

/// NUM-15: the full record for `run`: every item of `ItemKind::ALL`, each Done only when its
/// evidence exists and Not Done (with the reason) otherwise.
pub fn build_record_with(
    run: &RunRecord,
    mesh: MeshStudy<'_>,
    bases: &RunBases,
    evidence: &RunEvidence,
) -> Result<CredibilityRecord, UnknownReference> {
    let mesh = match mesh {
        MeshStudy::Covers(s) if s.is_complete() && s.run_id.as_deref() == Some(&run.id) => {
            let first = &s.results[0];
            ItemStatus::Done(ui_text::tr!(
                "numerical_trust.credibility.done_verdict_tolerance",
                gci_fine21 = format!("{:.1}", first.gci.gci_fine21 * 100.0),
                label = first.quantity.label(),
                tr = if first.verdict.pass {
                    ui_text::tr!("numerical_trust.credibility.pass")
                } else {
                    ui_text::tr!("numerical_trust.credibility.fail")
                },
                tolerance_percent = s.tolerance_percent
            ))
        }
        MeshStudy::Covers(s) => match &s.run_id {
            Some(other) if s.is_complete() => other_run_status(other),
            Some(_) => ItemStatus::not_done_because(NO_STUDY_REASON.get()),
            None => ItemStatus::not_done_because(LEGACY_STUDY_REASON.get()),
        },
        MeshStudy::NoStudy => ItemStatus::not_done_because(NO_STUDY_REASON.get()),
        MeshStudy::OtherRun(other) => other_run_status(other),
        MeshStudy::Unbound => ItemStatus::not_done_because(LEGACY_STUDY_REASON.get()),
    };
    let iterative = if run.status == RunStatusRecord::Converged {
        ItemStatus::Done(ui_text::tr!("numerical_trust.credibility.done").to_string())
    } else {
        ItemStatus::NotDone
    };
    let statuses = [
        mesh_checks_status(evidence.mesh_checks.as_deref()),
        mesh,
        iterative,
        uncertainty_status(&evidence.uncertainty),
        basis_status(&bases.code_verification)?,
        basis_status(&bases.validation)?,
        comparison_status(evidence.measured_comparison.as_ref()),
    ];
    Ok(CredibilityRecord {
        run_id: run.id.clone(),
        items: ItemKind::ALL
            .into_iter()
            .zip(statuses)
            .map(|(kind, status)| CredibilityItem { kind, status })
            .collect(),
        out_of_date_mesh: None,
        assumptions: None,
        acceptability: None,
        compliance: None,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::gci::{compute_gci, GciInput, SAFETY_FACTOR_THREE_GRID};
    use crate::study::{ConvergenceStudy, OutputQuantity, QuantityResult, RefinementRatio};
    use crate::verdict::{asymptotic_range_check, verdict};
    use run_control::history::RunSource;

    pub fn converged_run(id: &str) -> RunRecord {
        RunRecord {
            inputs: None,
            id: id.to_string(),
            started_at: "2026-11-18T10:00:00Z".to_string(),
            status: RunStatusRecord::Converged,
            source: RunSource::Interactive,
            log_path: None,
            locked: false,
            case_dir: None,
            final_iteration: None,
            solver_process: None,
            summary: Default::default(),
        }
    }

    /// A completed study on the Celik 2008 published data (GCI 2.18 %, tolerance 3 %).
    pub fn completed_study(base: &Path) -> ConvergenceStudy {
        let mut s = ConvergenceStudy::new(
            1,
            base,
            [base.join("0"), base.join("1"), base.join("2")],
            RefinementRatio::Sqrt2,
            vec![OutputQuantity::Cd],
            3.0,
        );
        let gci = compute_gci(
            &GciInput {
                cell_counts: [18_000, 8_000, 4_500],
                values: [6.063, 5.972, 5.863],
                dimension: 2,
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
        // Issue #40: the study covers run-7, the run the record tests open.
        s.covering(Some("run-7".to_string()))
    }

    /// Issue #40: a completed study counts as mesh convergence only for the run it covers. Any
    /// other record shows Mesh convergence as Not Done and says why: no study of the case, the
    /// case's latest study covers another run, or that study was saved before studies recorded
    /// their run — whether the reason comes from the store lookup or a study passed directly.
    #[test]
    fn test_issue_40_mesh_convergence_done_only_for_the_covered_run() {
        let base = Path::new("case");
        let study = completed_study(base);
        let bases = RunBases::default();
        let mesh_text = |run: &str, mesh: MeshStudy<'_>| {
            build_record(&converged_run(run), mesh, &bases)
                .unwrap()
                .item(ItemKind::MeshConvergence)
                .status
                .clone()
        };
        assert!(mesh_text("run-7", MeshStudy::Covers(&study)).is_done());
        let other_reason =
            "Not Done — the latest convergence study of this case covers run run-7, not this run";
        assert_eq!(
            mesh_text("run-3", MeshStudy::Covers(&study)).text(),
            other_reason
        );
        let legacy = study.clone().covering(None);
        let legacy_reason = format!("Not Done — {LEGACY_STUDY_REASON}");
        assert_eq!(
            mesh_text("run-7", MeshStudy::Covers(&legacy)).text(),
            legacy_reason
        );

        // Through the store, as S-06 asks.
        let mut store = crate::study::StudyStore::default();
        let lookup = |store: &crate::study::StudyStore, run: &str| {
            let status = mesh_text(run, store.mesh_study_for_run(base, run));
            (status.is_done(), status.text().to_string())
        };
        assert_eq!(
            lookup(&store, "run-7"),
            (false, format!("Not Done — {NO_STUDY_REASON}"))
        );
        store.upsert(legacy.clone());
        assert_eq!(lookup(&store, "run-7"), (false, legacy_reason.clone()));
        let mut bound = study.clone();
        bound.id = 2;
        store.upsert(bound);
        assert!(lookup(&store, "run-7").0);
        assert_eq!(lookup(&store, "run-3"), (false, other_reason.to_string()));
        // A study of another case is no study of this one.
        assert_eq!(
            build_record(
                &converged_run("run-7"),
                store.mesh_study_for_run(Path::new("elsewhere"), "run-7"),
                &bases
            )
            .unwrap()
            .item(ItemKind::MeshConvergence)
            .status
            .text(),
            format!("Not Done — {NO_STUDY_REASON}")
        );
    }

    /// TOR-07-96GojK7: Given a run with mesh convergence and iterative convergence complete,
    /// but no validation basis recorded, When the record is opened, Then it lists mesh
    /// convergence, iterative convergence, code verification basis, and validation basis, And
    /// validation basis is "Not Done".
    #[test]
    fn test_tor_07_96gojk7_missing_validation_basis_marked_not_done() {
        let study = completed_study(Path::new("case"));
        let bases = RunBases {
            code_verification: Some("roache-gci".to_string()),
            validation: None,
        };
        let record =
            build_record(&converged_run("run-7"), MeshStudy::Covers(&study), &bases).unwrap();
        let labels: Vec<_> = record.items.iter().map(|i| i.kind.label()).collect();
        assert_eq!(
            labels,
            [
                "Mesh checks",
                "Mesh convergence (GCI)",
                "Iterative convergence",
                "Uncertainty",
                "Code verification basis",
                "Validation basis",
                "Validation comparison"
            ]
        );
        assert!(record.item(ItemKind::MeshConvergence).status.is_done());
        assert!(record
            .item(ItemKind::MeshConvergence)
            .status
            .text()
            .starts_with("Done — 2.2% (Cd)"));
        assert_eq!(
            record.item(ItemKind::IterativeConvergence).status,
            ItemStatus::Done("Done".to_string())
        );
        assert_eq!(
            record.item(ItemKind::ValidationBasis).status.text(),
            "Not Done"
        );
    }

    #[test]
    fn test_record_with_nothing_done_still_lists_every_item() {
        let mut run = converged_run("run-1");
        run.status = RunStatusRecord::Finished;
        let record = build_record(&run, MeshStudy::NoStudy, &RunBases::default()).unwrap();
        assert_eq!(record.items.len(), ItemKind::ALL.len());
        assert!(record
            .items
            .iter()
            .all(|i| !i.status.is_done() && i.status.text().starts_with(NOT_DONE.get())));
    }

    /// TOR-07-vX3k9qZ: Given a record whose code-verification basis cites a library reference
    /// case, When it is displayed, Then the cited case shows its data source and its stated
    /// tolerance.
    #[test]
    fn test_tor_07_vx3k9qz_cited_reference_shows_data_source_and_tolerance() {
        let bases = RunBases {
            code_verification: Some("roache-gci".to_string()),
            validation: Some("flat-plate-forces".to_string()),
        };
        let record = build_record(&converged_run("run-7"), MeshStudy::NoStudy, &bases).unwrap();
        let code = record
            .item(ItemKind::CodeVerificationBasis)
            .status
            .text()
            .to_string();
        assert!(code.contains("data source: Celik et al. 2008"), "{code}");
        assert!(code.contains("tolerance: 1% on the GCI"), "{code}");
        let validation = record
            .item(ItemKind::ValidationBasis)
            .status
            .text()
            .to_string();
        assert!(validation.contains("data source: Analytic flat-plate force coefficients"));
        assert!(validation.contains("tolerance: 1% on the force coefficients"));
    }

    #[test]
    fn test_unknown_reference_is_a_named_error() {
        let bases = RunBases {
            code_verification: Some("made-up".to_string()),
            validation: None,
        };
        assert_eq!(
            build_record(&converged_run("r"), MeshStudy::NoStudy, &bases),
            Err(UnknownReference("made-up".to_string()))
        );
    }

    /// TOR-07-6iiNBJ9: the report lines carry every item.
    #[test]
    fn test_tor_07_6iinbj9_report_lines_carry_every_item() {
        let record = build_record(
            &converged_run("run-7"),
            MeshStudy::NoStudy,
            &RunBases::default(),
        )
        .unwrap();
        let lines = record.report_lines();
        assert_eq!(lines[0], "Credibility record — run run-7");
        assert_eq!(lines.len(), 1 + ItemKind::ALL.len());
        assert_eq!(lines[6], "Validation basis: Not Done");
    }

    /// TOR-06-7j3FtMm: a record built on an out-of-date mesh says so in its report lines, right
    /// after the heading; a current one has no such line; the flag can be added to and removed
    /// from lines already attached to a report.
    #[test]
    fn test_tor_06_7j3ftmm_record_flags_an_out_of_date_mesh_in_its_report_lines() {
        let record = build_record(
            &converged_run("run-7"),
            MeshStudy::NoStudy,
            &RunBases::default(),
        )
        .unwrap();
        assert_eq!(record.out_of_date_mesh, None);
        assert!(!record
            .report_lines()
            .iter()
            .any(|l| l.contains(OUT_OF_DATE_MESH_FLAG.get())));

        let detail = "change #4 (Domain upstream) was suppressed";
        let flagged = record
            .clone()
            .with_out_of_date_mesh(Some(detail.to_string()));
        let lines = flagged.report_lines();
        assert_eq!(lines.len(), 2 + ItemKind::ALL.len());
        assert_eq!(lines[1], format!("{OUT_OF_DATE_MESH_FLAG}: {detail}"));

        let mut attached = record.report_lines();
        apply_flag_to_lines(&mut attached, Some(detail));
        assert_eq!(attached, lines);
        apply_flag_to_lines(&mut attached, Some("change #5 (x) was rolled back"));
        assert_eq!(
            attached
                .iter()
                .filter(|l| l.starts_with(OUT_OF_DATE_MESH_FLAG.get()))
                .count(),
            1
        );
        apply_flag_to_lines(&mut attached, None);
        assert_eq!(attached, record.report_lines());
    }

    /// NUM-15: every item shows Not Done (with a reason where one is known) until its evidence
    /// exists, and Done with the evidence's own text once it does.
    #[test]
    fn test_num_15_each_new_item_is_not_done_until_its_evidence_exists() {
        use meshing::quality_parser::QualityCheck;
        let run = converged_run("run-7");
        let empty = build_record(&run, MeshStudy::NoStudy, &RunBases::default()).unwrap();
        for kind in [
            ItemKind::MeshChecks,
            ItemKind::Uncertainty,
            ItemKind::ValidationComparison,
        ] {
            assert!(
                empty.item(kind).status.text().starts_with(NOT_DONE.get()),
                "{kind:?}"
            );
        }
        let check = |name: &str, passed: bool| QualityCheck {
            name: name.to_string(),
            passed,
            ..Default::default()
        };
        let advisory = QualityCheck {
            advisory: Some(true),
            ..check("Concave cells", true)
        };
        let evidence = RunEvidence {
            mesh_checks: Some(vec![
                check("Skewness", true),
                check("Non-orthogonality", false),
                advisory,
            ]),
            uncertainty: vec![
                "CD 0.03: numerical uncertainty 0.001 (mesh)".to_string(),
                "CL 0.1: numerical uncertainty unquantified (none)".to_string(),
            ],
            measured_comparison: Some(("tunnel.csv".to_string(), 100)),
        };
        let record =
            build_record_with(&run, MeshStudy::NoStudy, &RunBases::default(), &evidence).unwrap();
        assert_eq!(
            record.item(ItemKind::MeshChecks).status.text(),
            "Done — 1 of 2 checks passed; failed: Non-orthogonality"
        );
        assert_eq!(
            record.item(ItemKind::Uncertainty).status.text(),
            "Done — 1 of 2 coefficients quantified"
        );
        assert_eq!(
            record.item(ItemKind::ValidationComparison).status.text(),
            "Done — compared with measured data tunnel.csv (100 rows)"
        );
        // The mesh has no checks: Not Done says so and names the next action.
        assert!(mesh_checks_status(Some(&[]))
            .text()
            .contains("run the mesh"));
    }

    #[test]
    fn test_credibility_store_round_trip() {
        let dir = crate::study::tests::unique_dir("cred-store");
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            CredibilityStore::load(&dir, "p").unwrap(),
            CredibilityStore::default()
        );
        let mut store = CredibilityStore::default();
        store.runs.insert(
            "run-1".to_string(),
            RunBases {
                code_verification: Some("roache-gci".to_string()),
                validation: None,
            },
        );
        store.save(&dir, "p").unwrap();
        assert_eq!(CredibilityStore::load(&dir, "p").unwrap(), store);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
