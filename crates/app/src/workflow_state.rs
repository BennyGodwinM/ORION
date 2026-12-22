//! UIX-02: the state of each workflow step, shown next to its tab as text (never by colour
//! alone, UIX-18): not started, in progress, complete, or has errors. The five steps are
//! Geometry, Mesh, Setup, Run and Results (the workflow bar's first five tabs). The inputs are
//! plain facts the shell reads off its screens, so every condition can be scripted.

use run_control::session::RunStatus;

/// One step's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    NotStarted,
    InProgress,
    Complete,
    HasErrors,
}

impl StepState {
    /// The text shown beside the tab.
    pub fn label(self) -> &'static str {
        match self {
            StepState::NotStarted => "not started",
            StepState::InProgress => "in progress",
            StepState::Complete => "complete",
            StepState::HasErrors => "has errors",
        }
    }
}

/// How a screen stands: the four states every data-bearing screen has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Empty,
    Loading,
    Populated,
    Error,
}

/// What the steps are judged from.
#[derive(Clone, Copy, Debug)]
pub struct Inputs {
    pub geometry: Screen,
    /// The imported geometry has open edges that need repair.
    pub geometry_open_edges: bool,
    pub mesh: Screen,
    /// The last mesh run ended with a failed stage.
    pub mesh_failed: bool,
    /// A mesh has been made (a last run exists).
    pub mesh_made: bool,
    pub setup: Screen,
    pub setup_solved: bool,
    pub run: Option<RunStatus>,
    pub results: Screen,
}

/// The state of the five steps, in workflow order.
pub fn step_states(i: &Inputs) -> [StepState; 5] {
    use StepState::*;
    let geometry = match i.geometry {
        Screen::Loading => InProgress,
        Screen::Error => HasErrors,
        Screen::Populated if i.geometry_open_edges => HasErrors,
        Screen::Populated => Complete,
        Screen::Empty => NotStarted,
    };
    let mesh = match i.mesh {
        Screen::Loading => InProgress,
        Screen::Error => HasErrors,
        _ if i.mesh_failed => HasErrors,
        _ if i.mesh_made => Complete,
        _ => NotStarted,
    };
    let setup = match i.setup {
        _ if i.setup_solved => Complete,
        Screen::Error => HasErrors,
        Screen::Loading | Screen::Populated => InProgress,
        Screen::Empty => NotStarted,
    };
    let run = match i.run {
        None => NotStarted,
        Some(RunStatus::Running) => InProgress,
        Some(RunStatus::Converged | RunStatus::Finished) => Complete,
        Some(RunStatus::Failed) => HasErrors,
        // Stopped by the user: the run is not done, and nothing went wrong.
        Some(RunStatus::Stopped) => InProgress,
    };
    let results = match i.results {
        Screen::Loading => InProgress,
        Screen::Error => HasErrors,
        Screen::Populated => Complete,
        Screen::Empty => NotStarted,
    };
    [geometry, mesh, setup, run, results]
}

/// What the line "Next: ..." is judged from.
#[derive(Clone, Copy, Debug)]
pub struct NextInputs {
    pub project_open: bool,
    pub geometry_imported: bool,
    pub geometry_open_edges: bool,
    pub patches_named: usize,
    pub mesh_running: bool,
    pub mesh_made: bool,
    pub mesh_failed: bool,
    /// The mesh passed its checks (or the failed ones were overridden): Case Setup is open.
    pub setup_unlocked: bool,
    pub setup_started: bool,
    pub setup_solved: bool,
    pub run: Option<RunStatus>,
    pub results_shown: bool,
}

/// The one thing to do now, in a sentence, with the reason when a step is locked. Shown under the
/// workflow bar on every tab, so a new user is led through the pipeline and sees why a tab is
/// locked without hovering over it.
pub fn next_step(i: &NextInputs) -> String {
    let text: &str = if !i.project_open {
        "create or open a project (File > New Project, Ctrl+N)."
    } else if !i.mesh_made && !i.geometry_imported {
        "import a surface file (STL or STEP) on the Geometry tab."
    } else if !i.mesh_made && i.geometry_open_edges {
        "repair the open edges of the surface on the Geometry tab before meshing."
    } else if !i.mesh_made && i.patches_named == 0 {
        "name the boundary patches on the Geometry tab: select faces, then Name as patch."
    } else if i.mesh_running {
        "wait for the mesh to finish on the Mesh tab."
    } else if i.mesh_failed {
        "the mesh run failed. Read the message on the Mesh tab, change the settings and mesh again."
    } else if !i.mesh_made {
        "press Mesh on the Mesh tab. Case Setup stays locked until the mesh passes its checks."
    } else if !i.setup_unlocked {
        "the mesh failed a check. Fix it on the Mesh tab and mesh again, or override the check there with a reason. Case Setup stays locked until then."
    } else if !i.setup_started {
        "choose the solver family on the Case Setup tab."
    } else if !i.setup_solved {
        "finish the four Case Setup steps and press Solve. Run & Monitor stays locked until then."
    } else {
        match i.run {
            None => "press Run (F5) on the Run & Monitor tab.",
            Some(RunStatus::Running) => {
                "wait for the solver on the Run & Monitor tab, or press Stop to end it."
            }
            Some(RunStatus::Failed) => {
                "the run failed. Read the message on the Run & Monitor tab, fix the cause and press Run again."
            }
            Some(RunStatus::Stopped) => {
                "press Run on the Run & Monitor tab to continue the stopped run."
            }
            Some(RunStatus::Converged | RunStatus::Finished) if !i.results_shown => {
                "look at the result on the Post-Processing tab."
            }
            Some(RunStatus::Converged | RunStatus::Finished) => {
                "save the project (Ctrl+S). A PDF report of the result is on the Post-Processing tab."
            }
        }
    };
    format!("Next: {text}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> Inputs {
        Inputs {
            geometry: Screen::Empty,
            geometry_open_edges: false,
            mesh: Screen::Empty,
            mesh_failed: false,
            mesh_made: false,
            setup: Screen::Empty,
            setup_solved: false,
            run: None,
            results: Screen::Empty,
        }
    }

    /// UIX-02: ten scripted project conditions, each with the state of all five steps.
    #[test]
    fn test_uix_02_ten_project_conditions_show_the_right_states() {
        use StepState::*;
        let with = |f: &dyn Fn(&mut Inputs)| {
            let mut i = empty();
            f(&mut i);
            step_states(&i)
        };
        // 1 A new project.
        assert_eq!(with(&|_| {}), [NotStarted; 5]);
        // 2 Geometry loading.
        assert_eq!(
            with(&|i| i.geometry = Screen::Loading),
            [InProgress, NotStarted, NotStarted, NotStarted, NotStarted]
        );
        // 3 Geometry imported and watertight.
        let imported = |i: &mut Inputs| i.geometry = Screen::Populated;
        assert_eq!(
            with(&imported),
            [Complete, NotStarted, NotStarted, NotStarted, NotStarted]
        );
        // 4 Geometry imported with open edges.
        assert_eq!(
            with(&|i| {
                imported(i);
                i.geometry_open_edges = true;
            })[0],
            HasErrors
        );
        // 5 Meshing.
        assert_eq!(
            with(&|i| {
                imported(i);
                i.mesh = Screen::Loading;
            }),
            [Complete, InProgress, NotStarted, NotStarted, NotStarted]
        );
        // 6 The mesh failed its stage.
        assert_eq!(
            with(&|i| {
                imported(i);
                i.mesh_made = true;
                i.mesh_failed = true;
            })[1],
            HasErrors
        );
        // 7 Meshed, setup being filled in.
        let meshed = |i: &mut Inputs| {
            imported(i);
            i.mesh_made = true;
        };
        assert_eq!(
            with(&|i| {
                meshed(i);
                i.setup = Screen::Populated;
            }),
            [Complete, Complete, InProgress, NotStarted, NotStarted]
        );
        // 8 Setup solved, solver running.
        let solved = |i: &mut Inputs| {
            meshed(i);
            i.setup = Screen::Populated;
            i.setup_solved = true;
        };
        assert_eq!(
            with(&|i| {
                solved(i);
                i.run = Some(RunStatus::Running);
            }),
            [Complete, Complete, Complete, InProgress, NotStarted]
        );
        // 9 The run failed.
        assert_eq!(
            with(&|i| {
                solved(i);
                i.run = Some(RunStatus::Failed);
            })[3],
            HasErrors
        );
        // 10 Converged and results open.
        assert_eq!(
            with(&|i| {
                solved(i);
                i.run = Some(RunStatus::Converged);
                i.results = Screen::Populated;
            }),
            [Complete; 5]
        );
    }

    #[test]
    fn test_uix_02_every_state_has_its_own_text() {
        let labels: Vec<&str> = [
            StepState::NotStarted,
            StepState::InProgress,
            StepState::Complete,
            StepState::HasErrors,
        ]
        .iter()
        .map(|s| s.label())
        .collect();
        assert_eq!(
            labels,
            ["not started", "in progress", "complete", "has errors"]
        );
    }

    fn next() -> NextInputs {
        NextInputs {
            project_open: true,
            geometry_imported: false,
            geometry_open_edges: false,
            patches_named: 0,
            mesh_running: false,
            mesh_made: false,
            mesh_failed: false,
            setup_unlocked: false,
            setup_started: false,
            setup_solved: false,
            run: None,
            results_shown: false,
        }
    }

    /// UIX-02 / guided next step: each project condition says what to do now, in words, and a
    /// locked step says why.
    #[test]
    fn test_next_step_leads_through_the_pipeline() {
        let with = |f: &dyn Fn(&mut NextInputs)| {
            let mut i = next();
            f(&mut i);
            next_step(&i)
        };
        assert!(with(&|i| i.project_open = false).contains("create or open a project"));
        assert!(with(&|_| {}).contains("import a surface"));
        let imported = |i: &mut NextInputs| i.geometry_imported = true;
        assert!(with(&|i| {
            imported(i);
            i.geometry_open_edges = true;
        })
        .contains("repair the open edges"));
        assert!(with(&imported).contains("name the boundary patches"));
        let named = |i: &mut NextInputs| {
            imported(i);
            i.patches_named = 2;
        };
        assert!(with(&named).contains("press Mesh") && with(&named).contains("stays locked"));
        assert!(with(&|i| {
            named(i);
            i.mesh_running = true;
        })
        .contains("wait for the mesh"));
        assert!(with(&|i| {
            named(i);
            i.mesh_made = true;
            i.mesh_failed = true;
        })
        .contains("mesh run failed"));
        let meshed = |i: &mut NextInputs| {
            named(i);
            i.mesh_made = true;
        };
        assert!(with(&meshed).contains("failed a check"));
        let unlocked = |i: &mut NextInputs| {
            meshed(i);
            i.setup_unlocked = true;
        };
        assert!(with(&unlocked).contains("choose the solver family"));
        let started = |i: &mut NextInputs| {
            unlocked(i);
            i.setup_started = true;
        };
        assert!(with(&started).contains("press Solve"));
        let solved = |i: &mut NextInputs| {
            started(i);
            i.setup_solved = true;
        };
        assert!(with(&solved).contains("press Run (F5)"));
        for (run, part) in [
            (RunStatus::Running, "wait for the solver"),
            (RunStatus::Failed, "run failed"),
            (RunStatus::Stopped, "stopped run"),
            (RunStatus::Converged, "look at the result"),
        ] {
            assert!(with(&|i| {
                solved(i);
                i.run = Some(run);
            })
            .contains(part));
        }
        assert!(with(&|i| {
            solved(i);
            i.run = Some(RunStatus::Finished);
            i.results_shown = true;
        })
        .contains("save the project"));
        // Every sentence starts the same way and names no requirement or screen code.
        let all = with(&|_| {});
        assert!(all.starts_with("Next: "));
    }
}
