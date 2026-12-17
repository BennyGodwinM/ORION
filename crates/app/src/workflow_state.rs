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
}
