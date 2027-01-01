//! PRJ-11: search and filter the projects in a folder, their study cases and their runs by name,
//! tag, date or solver, with the notes (PRJ-10) searched too.
//!
//! `index` reads each project's files once (project file times, notes, run history, the study
//! cases' records, the solver each case's `controlDict` names); `search` filters that list in
//! memory, so a search over 100 cases takes well under the 200 ms the requirement allows.

use project_store::annotations::{Annotations, Note, Target};
use std::path::Path;

/// What an item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Project,
    Case,
    Run,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Project => "project",
            Kind::Case => "case",
            Kind::Run => "run",
        }
    }

    /// `project`, `case` or `run`.
    pub fn parse(text: &str) -> Option<Kind> {
        [Kind::Project, Kind::Case, Kind::Run]
            .into_iter()
            .find(|k| k.label() == text.trim().to_ascii_lowercase())
    }
}

/// One searchable thing.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub kind: Kind,
    /// The project it belongs to (the project itself for a project).
    pub project: String,
    /// The project name, the case folder (`case-004`) or the run id.
    pub id: String,
    /// What it is called on screen: the case's settings (`alpha = 4`), the run's status.
    pub label: String,
    pub tags: Vec<String>,
    pub notes: String,
    /// `YYYY-MM-DD` (and time) of the project file's last save, the case's record or the run's
    /// start.
    pub date: String,
    /// The solver its `controlDict` names, when it has one.
    pub solver: Option<String>,
}

/// What to find; every part given must match.
#[derive(Clone, Debug, Default)]
pub struct Query {
    /// Words (all must appear, ignoring case) in the name, label, id, tags or notes.
    pub text: String,
    /// Tags the item must carry (all of them, ignoring case).
    pub tags: Vec<String>,
    /// The solver, ignoring case.
    pub solver: Option<String>,
    /// First day, `YYYY-MM-DD`, inclusive.
    pub since: Option<String>,
    /// Last day, `YYYY-MM-DD`, inclusive.
    pub until: Option<String>,
    pub kind: Option<Kind>,
}

/// What is wrong with a date given to a query; `None` when it is a `YYYY-MM-DD` day.
pub fn date_problem(date: &str) -> Option<String> {
    let b = date.as_bytes();
    let ok = b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
    (!ok).then(|| ui_text::tr!("project_search.is_not_a_date_write_it", date = date))
}

fn solver_of(case_dir: &Path) -> Option<String> {
    post_processing::case_loader::read_solver_application(case_dir).ok()
}

fn note_fields(note: Note) -> (Vec<String>, String) {
    (note.tags, note.text)
}

fn file_date(path: &Path) -> String {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .map(change_history::rfc3339_from_system_time)
        .unwrap_or_default()
}

/// Every project in `dir`, each followed by its study cases and its runs.
pub fn index(dir: &Path) -> Vec<Item> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            project_store::project_file::project_name_from_file_name(&file).map(str::to_string)
        })
        .collect();
    names.sort();
    names.dedup();
    let mut items = Vec::new();
    for name in names {
        let notes = Annotations::load(dir, &name).unwrap_or_default();
        let case_dir = crate::project::case_dir(dir, &name);
        let project_solver = solver_of(&case_dir);
        let (tags, text) = note_fields(notes.note(&Target::Project));
        items.push(Item {
            kind: Kind::Project,
            project: name.clone(),
            id: name.clone(),
            label: String::new(),
            tags,
            notes: text,
            date: file_date(&project_store::project_file::project_file_path(dir, &name)),
            solver: project_solver.clone(),
        });
        let study = crate::study_run::study_dir(dir, &name);
        let mut folders: Vec<String> = std::fs::read_dir(&study)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("case-"))
            .collect();
        folders.sort();
        for folder in folders {
            let record = study.join(&folder).join(crate::study_run::CASE_RECORD);
            let label = std::fs::read(&record)
                .ok()
                .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                .and_then(|v| v.get("label").and_then(|l| l.as_str().map(str::to_string)))
                .unwrap_or_default();
            let (tags, text) = note_fields(notes.note(&Target::Case(folder.clone())));
            items.push(Item {
                kind: Kind::Case,
                project: name.clone(),
                id: folder.clone(),
                label,
                tags,
                notes: text,
                date: file_date(&record),
                solver: solver_of(&study.join(&folder)).or_else(|| project_solver.clone()),
            });
        }
        if let Ok(history) = run_control::history::RunHistory::load(
            &run_control::history::history_file_for_project(dir, &name),
        ) {
            for r in history.records {
                let (tags, text) = note_fields(notes.note(&Target::Run(r.id.clone())));
                items.push(Item {
                    kind: Kind::Run,
                    project: name.clone(),
                    id: r.id,
                    label: format!("{:?}", r.status),
                    tags,
                    notes: text,
                    date: r.started_at,
                    solver: project_solver.clone(),
                });
            }
        }
    }
    items
}

/// The items that match every part of `query`, in index order.
pub fn search<'a>(items: &'a [Item], query: &Query) -> Vec<&'a Item> {
    let words: Vec<String> = query
        .text
        .split_whitespace()
        .map(str::to_lowercase)
        .collect();
    items
        .iter()
        .filter(|it| {
            if query.kind.is_some_and(|k| k != it.kind) {
                return false;
            }
            if let Some(s) = &query.solver {
                if !it
                    .solver
                    .as_deref()
                    .is_some_and(|x| x.eq_ignore_ascii_case(s.trim()))
                {
                    return false;
                }
            }
            let day = it.date.get(..10).unwrap_or("");
            if query.since.as_deref().is_some_and(|s| day < s) {
                return false;
            }
            if query
                .until
                .as_deref()
                .is_some_and(|u| day > u || day.is_empty())
            {
                return false;
            }
            if !query.tags.iter().all(|t| {
                it.tags
                    .iter()
                    .any(|have| have.eq_ignore_ascii_case(t.trim()))
            }) {
                return false;
            }
            if words.is_empty() {
                return true;
            }
            let hay = format!(
                "{} {} {} {} {}",
                it.project,
                it.id,
                it.label,
                it.tags.join(" "),
                it.notes
            )
            .to_lowercase();
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .collect()
}

/// The result as text: one line per item (`kind  project  id  date  solver  tags  label`), then
/// how many matched.
pub fn results_text(found: &[&Item]) -> String {
    let mut out = String::new();
    for it in found {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            it.kind.label(),
            it.project,
            it.id,
            it.date.get(..10).unwrap_or(""),
            it.solver.as_deref().unwrap_or("-"),
            it.tags.join(","),
            if it.label.is_empty() {
                it.notes.lines().next().unwrap_or("")
            } else {
                &it.label
            }
        ));
    }
    out.push_str(&ui_text::tr!(
        "project_search.match",
        found = found.len(),
        else_value = if found.len() == 1 { "" } else { "es" }
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(label: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("orion-search-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A project file, its case's `controlDict` and its study of `cases` cases, in the formats
    /// the application writes.
    fn make_project(d: &Path, name: &str, solver: &str, cases: usize) {
        std::fs::write(
            project_store::project_file::project_file_path(d, name),
            "{}",
        )
        .unwrap();
        let case = crate::project::case_dir(d, name);
        std::fs::create_dir_all(case.join("system")).unwrap();
        std::fs::write(
            case.join("system/controlDict"),
            format!("application {solver};\n"),
        )
        .unwrap();
        let study = crate::study_run::study_dir(d, name);
        for n in 1..=cases {
            let c = study.join(format!("case-{n:03}"));
            std::fs::create_dir_all(&c).unwrap();
            std::fs::write(
                c.join(crate::study_run::CASE_RECORD),
                format!(
                    "{{\"case\": {n}, \"folder\": \"case-{n:03}\", \"label\": \"alpha = {n}\", \
                     \"parameters\": {{\"alpha\": {n}}}}}"
                ),
            )
            .unwrap();
        }
    }

    #[test]
    fn test_prj_11_search_by_name_tag_solver_and_date_and_notes_are_searched() {
        let d = dir("filters");
        make_project(&d, "Wing Study", "simpleFoam", 3);
        make_project(&d, "Pipe Flow", "pimpleFoam", 0);
        let mut a = Annotations::default();
        a.set_text(&Target::Project, "Stall near the flap hinge")
            .unwrap();
        a.add_tag(&Target::Project, "review").unwrap();
        a.add_tag(&Target::Case("case-002".into()), "stall")
            .unwrap();
        a.save(&d, "Wing Study").unwrap();
        let items = index(&d);
        assert_eq!(items.len(), 2 + 3);
        let find = |q: Query| -> Vec<String> {
            search(&items, &q)
                .iter()
                .map(|i| format!("{}:{}", i.kind.label(), i.id))
                .collect()
        };
        assert_eq!(
            find(Query {
                text: "pipe".into(),
                ..Default::default()
            }),
            ["project:Pipe Flow"]
        );
        // The note is found by a word in it.
        assert_eq!(
            find(Query {
                text: "hinge".into(),
                ..Default::default()
            }),
            ["project:Wing Study"]
        );
        assert_eq!(
            find(Query {
                tags: vec!["STALL".into()],
                ..Default::default()
            }),
            ["case:case-002"]
        );
        assert_eq!(
            find(Query {
                solver: Some("pimplefoam".into()),
                ..Default::default()
            }),
            ["project:Pipe Flow"]
        );
        assert_eq!(
            find(Query {
                kind: Some(Kind::Case),
                text: "alpha = 3".into(),
                ..Default::default()
            }),
            ["case:case-003"]
        );
        let today = &items[0].date[..10];
        assert_eq!(
            find(Query {
                since: Some(today.into()),
                kind: Some(Kind::Project),
                ..Default::default()
            })
            .len(),
            2
        );
        assert!(find(Query {
            until: Some("2000-01-01".into()),
            ..Default::default()
        })
        .is_empty());
        assert!(date_problem("2026-13").unwrap().contains("YYYY-MM-DD"));
        assert!(date_problem("2026-12-22").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// PRJ-11: a search of 100 cases, index built from the files included, takes under 200 ms.
    #[test]
    fn test_prj_11_a_search_of_100_cases_takes_under_200_ms() {
        let d = dir("speed");
        make_project(&d, "Big Study", "simpleFoam", 100);
        let mut a = Annotations::default();
        for n in (1..=100).step_by(7) {
            a.add_tag(&Target::Case(format!("case-{n:03}")), "keep")
                .unwrap();
        }
        a.save(&d, "Big Study").unwrap();
        let start = std::time::Instant::now();
        let items = index(&d);
        let found = search(
            &items,
            &Query {
                tags: vec!["keep".into()],
                solver: Some("simpleFoam".into()),
                ..Default::default()
            },
        );
        let elapsed = start.elapsed();
        assert_eq!(items.len(), 101);
        assert_eq!(found.len(), 15, "cases 1, 8, 15 ... 99");
        assert!(elapsed.as_millis() < 200, "{elapsed:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn test_prj_11_results_text_lists_each_match_then_the_count() {
        let d = dir("text");
        make_project(&d, "Wing Study", "simpleFoam", 1);
        let items = index(&d);
        let all = search(&items, &Query::default());
        let text = results_text(&all);
        assert!(text.contains("case\tWing Study\tcase-001\t"), "{text}");
        assert!(text.ends_with("2 matches\n"), "{text}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
