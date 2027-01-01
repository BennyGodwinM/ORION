//! UIX-12: the status bar at the bottom of the window: the solver state, the mesh size, the unit
//! system and the autosave state. Each item is a short text the shell builds from the state it
//! already holds; the functions here are pure, so every state can be scripted and checked.

use case_writer::units::UnitSystem;
use meshing::runner::MeshRunOutcome;
use run_control::session::RunStatus;

/// The four items, in the order they are drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusItems {
    pub solver: String,
    pub mesh: String,
    pub units: String,
    pub autosave: String,
}

impl StatusItems {
    pub fn all(&self) -> [&str; 4] {
        [&self.solver, &self.mesh, &self.units, &self.autosave]
    }
}

/// The solver's state: not started, running, or how the last run ended.
pub fn solver_text(status: Option<RunStatus>, iteration: Option<u64>) -> String {
    match (status, iteration) {
        (None, _) => ui_text::tr!("status_bar.solver_not_started").to_string(),
        (Some(RunStatus::Running), Some(n)) => {
            ui_text::tr!("status_bar.solver_running_iteration", n = n)
        }
        (Some(RunStatus::Running), None) => ui_text::tr!("status_bar.solver_running").to_string(),
        (Some(RunStatus::Converged), _) => ui_text::tr!("status_bar.solver_converged").to_string(),
        (Some(RunStatus::Finished), _) => {
            ui_text::tr!("status_bar.solver_finished_end_time_reached").to_string()
        }
        (Some(RunStatus::Failed), _) => ui_text::tr!("status_bar.solver_failed").to_string(),
        (Some(RunStatus::Stopped), _) => ui_text::tr!("status_bar.solver_stopped").to_string(),
    }
}

/// The cell count `checkMesh` reported in `log_text` (its last `cells: N` line).
pub fn cells_in_log(log_text: &str) -> Option<u64> {
    log_text.lines().rev().find_map(|line| {
        let rest = line.trim().strip_prefix("cells:")?;
        rest.trim().parse::<u64>().ok()
    })
}

/// `12345` as `12,345`.
fn grouped(n: u64) -> String {
    let reversed: Vec<char> = n.to_string().chars().rev().collect();
    let groups: Vec<String> = reversed
        .chunks(3)
        .map(|c| c.iter().rev().collect::<String>())
        .collect();
    groups.into_iter().rev().collect::<Vec<_>>().join(",")
}

/// The mesh's size, or why there is none.
pub fn mesh_text(outcome: Option<&MeshRunOutcome>) -> String {
    match outcome {
        None => ui_text::tr!("status_bar.mesh_not_generated").to_string(),
        Some(o) if o.stage_failed.is_some() => {
            ui_text::tr!("status_bar.mesh_last_attempt_failed").to_string()
        }
        Some(o) => match cells_in_log(&o.log_text) {
            Some(n) => ui_text::tr!("status_bar.mesh_cells", n = grouped(n)),
            None => ui_text::tr!("status_bar.mesh_generated_cell_count_not_reported").to_string(),
        },
    }
}

/// The unit system of the case setup and the project's length unit.
pub fn units_text(system: UnitSystem, length_unit: Option<&str>) -> String {
    match length_unit {
        Some(unit) => ui_text::tr!(
            "status_bar.units_geometry_in",
            label = system.label(),
            unit = unit
        ),
        None => ui_text::tr!("status_bar.units", label = system.label()),
    }
}

/// What the autosave is doing. `interval_secs` is the Settings > General interval.
pub fn autosave_text(
    project_open: bool,
    recovery_pending: bool,
    unsaved: bool,
    recovery_current: bool,
    interval_secs: u64,
) -> String {
    if !project_open {
        ui_text::tr!("status_bar.autosave_no_project_open").to_string()
    } else if recovery_pending {
        ui_text::tr!("status_bar.autosave_paused_until_recover_project_is").to_string()
    } else if !unsaved {
        ui_text::tr!("status_bar.autosave_nothing_to_save").to_string()
    } else if recovery_current {
        ui_text::tr!("status_bar.autosave_recovery_copy_is_current_project").to_string()
    } else {
        ui_text::tr!(
            "status_bar.autosave_unsaved_changes_copy_every_s",
            interval_secs = interval_secs
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use meshing::runner::MeshStage;

    fn outcome(log: &str, failed: Option<MeshStage>) -> MeshRunOutcome {
        MeshRunOutcome {
            stage_failed: failed,
            log_text: log.to_string(),
            ..Default::default()
        }
    }

    /// UIX-12 — each item shows the correct value in 10 scripted states.
    #[test]
    fn test_uix_12_each_item_shows_the_correct_value_in_10_scripted_states() {
        let checked = outcome(
            "Mesh stats\n    cells:          12225\n    faces: 40000\n",
            None,
        );
        let no_count = outcome("nothing useful\n", None);
        let failed = outcome("", Some(MeshStage::SnappyHexMesh));
        // (solver, mesh, units, autosave) in each state, written out in full.
        let states: [(StatusItems, [&str; 4]); 10] = [
            (
                StatusItems {
                    solver: solver_text(None, None),
                    mesh: mesh_text(None),
                    units: units_text(UnitSystem::Si, None),
                    autosave: autosave_text(false, false, false, false, 60),
                },
                [
                    "Solver: not started",
                    "Mesh: not generated",
                    "Units: SI",
                    "Autosave: no project open",
                ],
            ),
            (
                StatusItems {
                    solver: solver_text(Some(RunStatus::Running), Some(250)),
                    mesh: mesh_text(Some(&checked)),
                    units: units_text(UnitSystem::Si, Some("mm")),
                    autosave: autosave_text(true, false, true, false, 30),
                },
                [
                    "Solver: running, iteration 250",
                    "Mesh: 12,225 cells",
                    "Units: SI (geometry in mm)",
                    "Autosave: unsaved changes, copy every 30 s",
                ],
            ),
            (
                StatusItems {
                    solver: solver_text(Some(RunStatus::Running), None),
                    mesh: mesh_text(Some(&no_count)),
                    units: units_text(UnitSystem::Imperial, Some("in")),
                    autosave: autosave_text(true, false, true, true, 60),
                },
                [
                    "Solver: running",
                    "Mesh: generated (cell count not reported)",
                    "Units: Imperial (geometry in in)",
                    "Autosave: recovery copy is current; project not saved",
                ],
            ),
            (
                StatusItems {
                    solver: solver_text(Some(RunStatus::Converged), Some(900)),
                    mesh: mesh_text(Some(&failed)),
                    units: units_text(UnitSystem::Si, Some("m")),
                    autosave: autosave_text(true, false, false, false, 60),
                },
                [
                    "Solver: converged",
                    "Mesh: last attempt failed",
                    "Units: SI (geometry in m)",
                    "Autosave: nothing to save",
                ],
            ),
            (
                StatusItems {
                    solver: solver_text(Some(RunStatus::Finished), None),
                    mesh: mesh_text(Some(&outcome("cells: 1000000\n", None))),
                    units: units_text(UnitSystem::Si, Some("cm")),
                    autosave: autosave_text(true, true, true, false, 60),
                },
                [
                    "Solver: finished (end time reached)",
                    "Mesh: 1,000,000 cells",
                    "Units: SI (geometry in cm)",
                    "Autosave: paused until Recover Project? is answered",
                ],
            ),
            (
                StatusItems {
                    solver: solver_text(Some(RunStatus::Failed), None),
                    mesh: mesh_text(Some(&outcome("cells: 7\n", None))),
                    units: units_text(UnitSystem::Imperial, Some("ft")),
                    autosave: autosave_text(false, false, true, false, 60),
                },
                [
                    "Solver: failed",
                    "Mesh: 7 cells",
                    "Units: Imperial (geometry in ft)",
                    "Autosave: no project open",
                ],
            ),
            (
                StatusItems {
                    solver: solver_text(Some(RunStatus::Stopped), None),
                    mesh: mesh_text(Some(&outcome("cells: 999\ncells: 1234\n", None))),
                    units: units_text(UnitSystem::Si, None),
                    autosave: autosave_text(true, false, true, false, 5),
                },
                [
                    "Solver: stopped",
                    "Mesh: 1,234 cells",
                    "Units: SI",
                    "Autosave: unsaved changes, copy every 5 s",
                ],
            ),
            (
                StatusItems {
                    solver: solver_text(Some(RunStatus::Running), Some(1)),
                    mesh: mesh_text(Some(&outcome("cells: 12\n", None))),
                    units: units_text(UnitSystem::Si, Some("mm")),
                    autosave: autosave_text(true, false, false, true, 60),
                },
                [
                    "Solver: running, iteration 1",
                    "Mesh: 12 cells",
                    "Units: SI (geometry in mm)",
                    "Autosave: nothing to save",
                ],
            ),
            (
                StatusItems {
                    solver: solver_text(None, Some(5)),
                    mesh: mesh_text(Some(&outcome("   cells:   abc\n", None))),
                    units: units_text(UnitSystem::Imperial, None),
                    autosave: autosave_text(true, false, true, false, 60),
                },
                [
                    "Solver: not started",
                    "Mesh: generated (cell count not reported)",
                    "Units: Imperial",
                    "Autosave: unsaved changes, copy every 60 s",
                ],
            ),
            (
                StatusItems {
                    solver: solver_text(Some(RunStatus::Converged), None),
                    mesh: mesh_text(Some(&outcome("cells: 123456789\n", None))),
                    units: units_text(UnitSystem::Si, Some("m")),
                    autosave: autosave_text(true, false, true, true, 15),
                },
                [
                    "Solver: converged",
                    "Mesh: 123,456,789 cells",
                    "Units: SI (geometry in m)",
                    "Autosave: recovery copy is current; project not saved",
                ],
            ),
        ];
        for (i, (items, want)) in states.iter().enumerate() {
            assert_eq!(&items.all(), want, "state {}", i + 1);
        }
    }
}
