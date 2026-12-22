//! MIL-01: gathers what the V&V report (and the MIL-06 evidence package) say about a run from
//! the project: the run history record, the credibility record and its store, the case folder.
//! Nothing here is invented — a fact the project does not hold stays out of its field and the
//! report says `Not provided.`

use std::path::Path;

use numerical_trust::credibility::{CredibilityRecord, CredibilityStore, ItemStatus};
use numerical_trust::criteria::Measured;
use numerical_trust::vv_report::{Activity, DataSource, VvInputs};
use run_control::export_provenance::{OpenFoamIdentity, ORION_VERSION};
use run_control::history::RunRecord;

/// The date of a file's last write, RFC 3339, if the file exists.
fn modified(path: &Path) -> Option<String> {
    let time = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(change_history::rfc3339_from_system_time(time))
}

/// What the report is made from, for `run` solved in `case_dir`.
#[allow(clippy::too_many_arguments)]
pub fn gather(
    run: &RunRecord,
    case_dir: &Path,
    record: &CredibilityRecord,
    store: &CredibilityStore,
    measured: Option<&Measured>,
    analysis: &[String],
    now: &str,
) -> VvInputs {
    let author = {
        let a = store.author.trim();
        (!a.is_empty()).then(|| a.to_string())
    };
    let mut activities = vec![Activity {
        what: format!("Solver run {} ({})", run.id, run.status.label()),
        date: Some(run.started_at.clone()),
        author: author.clone(),
    }];
    let mut data_sources = Vec::new();
    for item in &record.items {
        // A basis or a study the record cites is an activity; the date is the date the project
        // holds for it, which is none for these (they record no date): the report says so.
        if item.status.is_done() && !item.status.text().is_empty() {
            activities.push(Activity {
                what: format!("{}: {}", item.kind.label(), item.status.text()),
                date: None,
                author: author.clone(),
            });
        }
    }
    let bases = store.bases_for(&run.id);
    for id in [&bases.code_verification, &bases.validation]
        .into_iter()
        .flatten()
    {
        if let Some(r) = numerical_trust::reference_library::find(id) {
            data_sources.push(DataSource {
                name: format!("{} — {}", r.name, r.data_source),
                date: None,
            });
        }
    }
    if let Some(file) = run_control::force_coeffs::find_force_coeffs_file(case_dir) {
        data_sources.push(DataSource {
            name: format!(
                "Force coefficients of the run: {}",
                file.file_name().unwrap_or_default().to_string_lossy()
            ),
            date: modified(&file),
        });
    }
    for (what, rel) in [
        ("Case setup", "system/controlDict"),
        ("Mesh", "constant/polyMesh/owner"),
    ] {
        let path = case_dir.join(rel);
        if path.is_file() {
            data_sources.push(DataSource {
                name: format!("{what}: {rel}"),
                date: modified(&path),
            });
        }
    }

    let mut versions = vec![format!("ORION v{ORION_VERSION}")];
    versions.push(match OpenFoamIdentity::from_case(case_dir) {
        Some(id) => format!("OpenFOAM {} ({})", id.version, id.flavour),
        None => "OpenFOAM: no solver log names a version".to_string(),
    });
    if let Some(solver) = run.summary.solver.as_deref().filter(|s| !s.is_empty()) {
        versions.push(format!("Solver: {solver}"));
    }
    if let Some(inputs) = &run.inputs {
        versions.push(format!(
            "Case inputs: {} files, SHA-256 {}",
            inputs.files, inputs.inputs_sha256
        ));
    }
    versions.extend(
        run_control::report_sections::setup_lines(case_dir)
            .into_iter()
            .filter(|l| l.contains("turbulence"))
            .map(|l| {
                format!(
                    "Model:{}",
                    l.trim_start_matches(' ').trim_start_matches("turbulence")
                )
            }),
    );

    let acceptability = &store.acceptability;
    let intended_use = (!acceptability.intended_use.trim().is_empty())
        .then(|| acceptability.intended_use.trim().to_string());
    let criteria: Vec<String> = acceptability
        .judge(measured)
        .iter()
        .map(|r| r.line())
        .collect();

    let mut results: Vec<String> = record
        .items
        .iter()
        .map(|i| format!("{}: {}", i.kind.label(), i.status.text()))
        .collect();
    results.extend(
        run_control::report_sections::convergence_lines(case_dir, Some(run))
            .into_iter()
            .take(3)
            .map(|l| l.trim().to_string()),
    );
    if let Some(m) = measured {
        results.push(format!(
            "Settled force coefficients: CL {}, CD {}, Cm {}",
            m.cl, m.cd, m.cm
        ));
    }
    results.extend(analysis.iter().cloned());

    let mut limitations = Vec::new();
    let mut assumptions = Vec::new();
    for e in record.assumptions.iter().flatten() {
        if e.added_by_user {
            assumptions.push(e.text.clone());
        } else {
            limitations.push(e.text.clone());
        }
    }
    let mut risks: Vec<String> = record
        .items
        .iter()
        .filter(|i| !matches!(i.status, ItemStatus::Done(_)))
        .map(|i| format!("{}: {}", i.kind.label(), i.status.text()))
        .collect();
    if let Some(flag) = &record.out_of_date_mesh {
        risks.push(numerical_trust::credibility::flag_line(flag));
    }

    VvInputs {
        subject: format!("Run {} (started {})", run.id, run.started_at),
        generated_on: now.to_string(),
        activities,
        versions,
        intended_use,
        criteria,
        activities_done: record
            .items
            .iter()
            .filter(|i| i.status.is_done())
            .map(|i| i.kind.label().to_string())
            .collect(),
        data_sources,
        results,
        limitations,
        risks,
        assumptions,
        compliance: store
            .compliance
            .get(&run.id)
            .map(|l| l.lines())
            .unwrap_or_default(),
    }
}

/// MIL-04: adds the measured data set the project compares against to the report: a data source
/// with its pedigree (dated by the set's own date), and, when the pedigree is incomplete, the
/// missing-pedigree mark as a risk. A full pedigree adds no mark.
pub fn add_measured_data(inputs: &mut VvInputs, table: &crate::measured_data::MeasuredTable) {
    let given: Vec<String> = table
        .pedigree
        .comment_lines()
        .into_iter()
        .map(|l| l.trim_start_matches("# ").to_string())
        .collect();
    inputs.data_sources.push(DataSource {
        name: format!("Measured data {} — {}", table.file_name, given.join("; ")),
        date: table.pedigree.date.clone(),
    });
    if let Some(mark) = table.pedigree.mark() {
        inputs
            .risks
            .push(format!("Measured data {}: {mark}", table.file_name));
    }
}

/// NUM-09 / FAA-04: the settled force coefficients of the run with their numerical uncertainty:
/// the mesh part from the mesh study that covers the run (when there is one) and the iteration
/// part from the coefficient history, combined as `numerical_trust::uncertainty` does.
pub fn analysis_lines(
    case_dir: &Path,
    measured: Option<&Measured>,
    study: Option<&numerical_trust::study::ConvergenceStudy>,
) -> Vec<String> {
    use numerical_trust::uncertainty::{number, NumericalUncertainty};
    let Some(m) = measured else {
        return vec![
            "No force coefficients were written by this run, so there is no result to give an \
             uncertainty for."
                .to_string(),
        ];
    };
    let samples = run_control::force_coeffs::find_force_coeffs_file(case_dir)
        .and_then(|f| run_control::force_coeffs::read_force_coeffs_samples(&f))
        .unwrap_or_default();
    type Pick = fn(&run_control::force_coeffs::ForceCoeffSample) -> f64;
    let rows: [(&str, &str, f64, Pick); 3] = [
        ("CL", "Cl", m.cl, |s| s.cl),
        ("CD", "Cd", m.cd, |s| s.cd),
        ("Cm", "Cm", m.cm, |s| s.cm),
    ];
    rows.iter()
        .map(|(name, label, value, pick)| {
            let history: Vec<f64> = samples.iter().map(pick).collect();
            let mut u = NumericalUncertainty {
                value: *value,
                ..Default::default()
            };
            if let Some(r) =
                study.and_then(|s| s.results.iter().find(|r| r.quantity.label() == *label))
            {
                u = u.with_mesh_gci(r.gci.gci_fine21);
            }
            let u = u.with_history(&history);
            match u.combined() {
                Some(c) => format!(
                    "{name} {}: numerical uncertainty {} ({})",
                    number(*value),
                    number(c),
                    u.explanation()
                ),
                None => format!(
                    "{name} {}: numerical uncertainty unquantified ({})",
                    number(*value),
                    u.explanation()
                ),
            }
        })
        .collect()
}

/// FAA-04: the inputs of the validation and analysis report, made from the same gathered data as
/// the V&V report (`gather`) so the two never disagree.
pub fn faa_inputs(
    vv: &VvInputs,
    validation_basis: Option<String>,
    validation_ranges: Vec<String>,
    analysis: &[String],
) -> numerical_trust::faa_report::FaaInputs {
    let mut limits = vv.limitations.clone();
    limits.extend(vv.assumptions.iter().map(|a| format!("Assumption: {a}")));
    limits.extend(vv.risks.iter().map(|r| format!("Risk: {r}")));
    numerical_trust::faa_report::FaaInputs {
        subject: vv.subject.clone(),
        generated_on: vv.generated_on.clone(),
        compliance: vv.compliance.clone(),
        model: vv.versions.clone(),
        validation_basis,
        criteria: vv.criteria.clone(),
        validation_ranges,
        limits,
        analysis: analysis.to_vec(),
    }
}
