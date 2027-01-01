//! Epic czhzI0d: whether the existing mesh is still the mesh of the case, as the application
//! shell carries it (TOR-06-7j3FtMm, TOR-06-CGM1u0g, TOR-06-EA4pCRv). The rule itself is
//! `crate::mesh_currency`; this is what the shell does with it: record the basis when a mesh run
//! starts, set and clear the mark after a suppression or roll-back, refuse Run while it is set,
//! and tell the credibility record and the attached report lines.

use super::{OrionApp, RunScreenState};
use crate::case_snapshots::Snapshotter;
use crate::mesh_currency::{self, HowChanged, MeshBasis, OutOfDate};
use crate::widgets::error_banner::ErrorBanner;
use serde_json::Value;

/// The label of the refused Run's action: it takes the user to the Mesh Workspace.
pub(super) const GO_TO_MESH_LABEL: ui_text::Text = ui_text::text!("gui.currency.go_to_mesh_label");

impl OrionApp {
    /// The case inputs of the case as it is on the screens now (the value a state comparison
    /// compares).
    pub(super) fn current_case_inputs(&self) -> std::io::Result<Value> {
        let (dir, name) = self.project_dir_and_name();
        Snapshotter::open(&dir, &name)?.inputs(&self.current_project_state())
    }

    /// TOR-06-7j3FtMm / TOR-06-EA4pCRv: a suppression or roll-back (change `change_id`,
    /// described as `description`, done the way `how` says) has changed the case. The mesh is
    /// marked out of date if the case no longer equals the state it was built from, and the mark
    /// clears only if a state comparison finds 0 differences from that state.
    pub(super) fn note_case_changed(
        &mut self,
        change_id: u64,
        description: String,
        how: Option<HowChanged>,
    ) {
        // No mesh yet: nothing is out of date.
        if self.mesh.last_outcome.is_none() {
            return;
        }
        let mut change = OutOfDate::new(change_id, description);
        change.how = how;
        let inputs = match self.current_case_inputs() {
            Ok(inputs) => inputs,
            Err(e) => {
                // The comparison could not be made: the mesh is not claimed to be current.
                tracing::warn!("mesh currency: the case inputs could not be read ({e})");
                if self.mesh.out_of_date.is_none() {
                    self.mesh.out_of_date = Some(change);
                }
                return;
            }
        };
        self.mesh.out_of_date = mesh_currency::mark_after_history_change(
            self.mesh.built_from.as_ref(),
            self.mesh.out_of_date.as_ref(),
            &inputs,
            change,
        );
        self.sync_out_of_date_flags();
    }

    /// A mesh run has just started on the case as it is: the basis it will take if it succeeds.
    pub(super) fn record_pending_mesh_basis(&mut self) {
        if self.mesh.state != super::MeshScreenState::Loading {
            self.mesh.pending_basis = None;
            return;
        }
        self.mesh.pending_basis = match self.current_case_inputs() {
            Ok(inputs) => Some(MeshBasis::from_case_inputs(&inputs)),
            Err(e) => {
                tracing::warn!("mesh currency: the case inputs could not be recorded ({e})");
                None
            }
        };
    }

    /// A project saved before bases were recorded: the mesh it holds is taken to be the mesh of
    /// the case as saved, so later suppressions and roll-backs have something to compare with.
    pub(super) fn adopt_mesh_basis_if_missing(&mut self) {
        if self.mesh.last_outcome.is_some()
            && self.mesh.built_from.is_none()
            && self.mesh.out_of_date.is_none()
        {
            match self.current_case_inputs() {
                Ok(inputs) => self.mesh.built_from = Some(MeshBasis::from_case_inputs(&inputs)),
                Err(e) => tracing::warn!("mesh currency: no basis could be taken ({e})"),
            }
        }
    }

    /// TOR-06-CGM1u0g: the refusal Run gives while the mesh is out of date — it names the change
    /// and the next action.
    pub(super) fn out_of_date_refusal(&self) -> Option<ErrorBanner> {
        let mark = self.mesh.out_of_date.as_ref()?;
        Some(ErrorBanner::new(
            mark.refusal_problem(),
            mark.refusal_next_action(),
            GO_TO_MESH_LABEL,
        ))
    }

    /// TOR-06-7j3FtMm: the credibility record, and the record lines already attached to the
    /// Post-Processing report, follow the mark.
    pub(super) fn sync_out_of_date_flags(&mut self) {
        let detail = self.mesh.out_of_date.as_ref().map(OutOfDate::flag_detail);
        if self.history_trust.credibility.out_of_date_mesh != detail {
            self.history_trust
                .credibility
                .set_out_of_date_mesh(detail.clone());
        }
        if let Some(lines) = &mut self.post_processing.attached_credibility {
            numerical_trust::credibility::apply_flag_to_lines(lines, detail.as_deref());
        }
    }

    /// The refused Run's action: the user goes to the Mesh Workspace, where "Mesh" is.
    pub(super) fn leave_refused_run_for_mesh_workspace(&mut self) {
        self.run_monitoring.state = RunScreenState::Empty;
        self.active_tab = 1;
    }

    /// A refusal shown for an out-of-date mesh goes once the mesh is current again (meshed anew,
    /// or the case went back to the state the mesh was built from).
    pub(super) fn drop_stale_out_of_date_refusal(&mut self) {
        let stale = self.mesh.out_of_date.is_none()
            && self.run_monitoring.state == RunScreenState::Error
            && self
                .run_monitoring
                .error
                .as_ref()
                .is_some_and(|b| b.action_label == GO_TO_MESH_LABEL);
        if stale {
            self.run_monitoring.error = None;
            self.run_monitoring.state = RunScreenState::Empty;
        }
    }
}
