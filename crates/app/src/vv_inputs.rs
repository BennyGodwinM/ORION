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
