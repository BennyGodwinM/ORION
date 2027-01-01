//! Epic czhzI0d: whether the existing mesh is still the mesh of the case — and so whether every
//! result built on it can be trusted (TOR-06-7j3FtMm, TOR-06-CGM1u0g, TOR-06-EA4pCRv).
//!
//! When a mesh run succeeds, the mesh-relevant *inputs* of the case it was built from (the
//! geometry, its patches, the domain, the refinement boxes, the material point and the mesh
//! settings — what `case_snapshots::Snapshotter::inputs` calls the case inputs, less Case
//! Setup's values, which the mesh does not depend on) are recorded as the mesh's [`MeshBasis`]:
//! the inputs themselves and their SHA-256 fingerprint.
//!
//! A suppression or roll-back that changes the case marks the mesh [`OutOfDate`], naming the
//! change. The mark is **never cleared on a guess**: it clears only when a state comparison —
//! the inputs of the case as it now is against the basis' inputs, part by part — finds 0
//! differences *and* the fingerprints agree. One differing part keeps it out of date. A fresh
//! mesh run takes a new basis and clears the mark.

use crate::case_snapshots::Difference;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// What the mesh was built from: the mesh-relevant case inputs, and their fingerprint.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshBasis {
    /// SHA-256 (64 lowercase hex digits) of the canonical JSON text of `inputs`.
    pub fingerprint: String,
    /// The mesh-relevant case inputs themselves — kept so the comparison is exact and can name
    /// what differs, not only that something does. The imported surface is held by the content
    /// hash of its stored copy, so this stays small.
    pub inputs: Value,
}

/// How the out-of-date change reached the case.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HowChanged {
    Suppressed,
    RolledBack,
}

/// The mark: the mesh no longer matches the case, because of this change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutOfDate {
    pub change_id: u64,
    /// The change as the Change History table describes it.
    pub description: String,
    /// `None` when the caller did not say (the wording is then "suppressed or rolled back").
    #[serde(default)]
    pub how: Option<HowChanged>,
}

/// The mark's next action, as the screens and the refusal word it.
pub const NEXT_ACTION: ui_text::Text = ui_text::text!("mesh_currency.next_action");

/// The heading every screen shows over the notice.
pub const NOTICE_HEADING: ui_text::Text = ui_text::text!("mesh_currency.notice_heading");

impl OutOfDate {
    pub fn new(change_id: u64, description: impl Into<String>) -> Self {
        Self {
            change_id,
            description: description.into(),
            how: None,
        }
    }

    pub fn with_how(mut self, how: HowChanged) -> Self {
        self.how = Some(how);
        self
    }

    fn what_happened(&self) -> &'static str {
        match self.how {
            Some(HowChanged::Suppressed) => "suppressed",
            Some(HowChanged::RolledBack) => ui_text::tr!("mesh_currency.rolled_back"),
            None => ui_text::tr!("mesh_currency.suppressed_or_rolled_back"),
        }
    }

    /// "change #4 (Domain upstream) was suppressed" — the part every sentence shares.
    pub fn change_sentence(&self) -> String {
        ui_text::tr!(
            "mesh_currency.change_was",
            change_id = self.change_id,
            description = self.description,
            what_happened = self.what_happened()
        )
    }

    /// TOR-06-7j3FtMm: the text S-02, S-04 and S-05 show.
    pub fn notice_text(&self) -> String {
        ui_text::tr!(
            "mesh_currency.the_mesh_is_out_of_date",
            change_sentence = self.change_sentence(),
            NEXT_ACTION = NEXT_ACTION
        )
    }

    /// TOR-06-7j3FtMm: what the credibility record's flag says.
    pub fn flag_detail(&self) -> String {
        ui_text::tr!(
            "mesh_currency.the_mesh_these_results_were_built",
            change_sentence = self.change_sentence(),
            NEXT_ACTION = NEXT_ACTION
        )
    }

    /// TOR-06-CGM1u0g: the problem a refused Run states.
    pub fn refusal_problem(&self) -> String {
        ui_text::tr!(
            "mesh_currency.cannot_run_the_solver_the_mesh",
            change_sentence = self.change_sentence()
        )
    }

    /// TOR-06-CGM1u0g: the next action a refused Run gives.
    pub fn refusal_next_action(&self) -> String {
        ui_text::tr!(
            "mesh_currency.next_then_click_run_again",
            NEXT_ACTION = NEXT_ACTION
        )
    }

    /// The refusal in one sentence, as the headless run prints it.
    pub fn refusal_text(&self) -> String {
        format!("{} {}", self.refusal_problem(), self.refusal_next_action())
    }
}

/// The result of comparing the case with the state the mesh was built from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Currency {
    /// 0 differences: the mesh is the mesh of this case.
    Current,
    /// At least one part of the case differs from what the mesh was built from.
    OutOfDate { differences: Vec<Difference> },
}

impl Currency {
    pub fn is_current(&self) -> bool {
        matches!(self, Currency::Current)
    }
}

/// The part of a full case-inputs value (`Snapshotter::inputs`) the mesh depends on: everything
/// but Case Setup's values.
pub fn relevant_inputs(case_inputs: &Value) -> Value {
    json!({
        "geometry": case_inputs.get("geometry").cloned().unwrap_or(Value::Null),
        "mesh_settings": case_inputs.get("mesh_settings").cloned().unwrap_or(Value::Null),
    })
}

/// The fingerprint of relevant inputs: SHA-256 of their canonical text. `serde_json` writes
/// object keys in sorted order and numbers in their shortest exact form, so equal inputs always
/// give equal text.
fn fingerprint_of(relevant: &Value) -> String {
    project_store::snapshots::sha256_hex(relevant.to_string().as_bytes())
}

impl MeshBasis {
    /// The basis of the case whose full inputs are `case_inputs`.
    pub fn from_case_inputs(case_inputs: &Value) -> Self {
        let inputs = relevant_inputs(case_inputs);
        Self {
            fingerprint: fingerprint_of(&inputs),
            inputs,
        }
    }

    /// The state comparison: every part of the case (`case_inputs`, full) that holds something
    /// other than what the mesh was built from. Empty means 0 differences.
    pub fn differences(&self, case_inputs: &Value) -> Vec<Difference> {
        let mut ops = Vec::new();
        crate::case_snapshots::diff_ops("", &self.inputs, &relevant_inputs(case_inputs), &mut ops);
        ops.into_iter()
            .map(|op| Difference { path: op.path })
            .collect()
    }

    /// Whether the basis is intact: its fingerprint is the fingerprint of its own inputs (a
    /// hand-edited project file cannot make a mesh look current by changing one of the two).
    pub fn is_consistent(&self) -> bool {
        fingerprint_of(&self.inputs) == self.fingerprint
    }
}

/// TOR-06-EA4pCRv: compares the case (`case_inputs`, full) with the state the mesh was built
/// from. `Current` only for 0 differences, agreeing fingerprints and an intact basis.
pub fn evaluate(case_inputs: &Value, basis: &MeshBasis) -> Currency {
    let differences = basis.differences(case_inputs);
    let same_fingerprint =
        MeshBasis::from_case_inputs(case_inputs).fingerprint == basis.fingerprint;
    if differences.is_empty() && same_fingerprint && basis.is_consistent() {
        Currency::Current
    } else {
        Currency::OutOfDate { differences }
    }
}

/// TOR-06-7j3FtMm / TOR-06-EA4pCRv: the mark after a suppression or roll-back (`change`) left the
/// case as `case_inputs`.
///
/// - No basis: the mesh's origin is unknown, so the mark stays as it is.
/// - The case equals the basis (0 differences): the mark clears.
/// - Any difference: the mesh is out of date. An existing mark is kept — it names the first
///   change that made the mesh out of date, and only a re-mesh or a state comparison of 0
///   differences ends it — otherwise `change` becomes the mark.
pub fn mark_after_history_change(
    basis: Option<&MeshBasis>,
    existing: Option<&OutOfDate>,
    case_inputs: &Value,
    change: OutOfDate,
) -> Option<OutOfDate> {
    let Some(basis) = basis else {
        return existing.cloned();
    };
    match evaluate(case_inputs, basis) {
        Currency::Current => None,
        Currency::OutOfDate { .. } => Some(existing.cloned().unwrap_or(change)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(base_cell: f64, upstream: f64, wizard: &str) -> Value {
        json!({
            "geometry": {
                "imported_mesh": { "blob": "ab12", "triangles": 12 },
                "patches": { "patches": [{ "name": "wing", "face_indices": [0, 1, 2] }] },
                "domain": { "upstream_chords": upstream, "downstream_chords": 10.0 },
                "refinement_boxes": [],
                "material_point": [0.5f32, 0.25f32, 0.0f32],
            },
            "mesh_settings": { "base_cell_size": base_cell, "shells": [1, 2, 3] },
            "case_setup": { "wizard": wizard, "chord_m": 1.0 },
        })
    }

    /// TOR-06-EA4pCRv: a state comparison of 0 differences is what clears the mark.
    #[test]
    fn test_tor_06_ea4pcrv_zero_differences_is_current() {
        let built_from = inputs(0.1, 5.0, "a");
        let basis = MeshBasis::from_case_inputs(&built_from);
        assert!(basis.differences(&built_from).is_empty());
        assert_eq!(evaluate(&built_from, &basis), Currency::Current);
        // Case Setup's values are not what the mesh was built from.
        assert_eq!(evaluate(&inputs(0.1, 5.0, "b"), &basis), Currency::Current);
    }

    /// TOR-06-EA4pCRv: even one difference keeps the mesh out of date — and names it.
    #[test]
    fn test_tor_06_ea4pcrv_one_difference_stays_out_of_date() {
        let basis = MeshBasis::from_case_inputs(&inputs(0.1, 5.0, "a"));
        for changed in [
            inputs(0.1000001, 5.0, "a"),
            inputs(0.1, 5.5, "a"),
            {
                let mut v = inputs(0.1, 5.0, "a");
                v["geometry"]["material_point"][2] = json!(0.001);
                v
            },
            {
                let mut v = inputs(0.1, 5.0, "a");
                v["geometry"]["patches"]["patches"][0]["name"] = json!("wing2");
                v
            },
            {
                let mut v = inputs(0.1, 5.0, "a");
                v["geometry"]["imported_mesh"]["blob"] = json!("ab13");
                v
            },
        ] {
            match evaluate(&changed, &basis) {
                Currency::OutOfDate { differences } => assert_eq!(differences.len(), 1),
                Currency::Current => panic!("a differing part must keep the mesh out of date"),
            }
        }
        let Currency::OutOfDate { differences } = evaluate(&inputs(0.1, 5.5, "a"), &basis) else {
            panic!()
        };
        assert_eq!(differences[0].path, "geometry.domain.upstream_chords");
    }

    /// A basis whose fingerprint was edited to match a different case, or whose inputs were
    /// edited, is never trusted to say the mesh is current.
    #[test]
    fn test_a_basis_that_disagrees_with_its_own_fingerprint_is_not_current() {
        let case = inputs(0.1, 5.0, "a");
        let mut basis = MeshBasis::from_case_inputs(&case);
        assert!(basis.is_consistent());
        basis.fingerprint = "0".repeat(64);
        assert!(!basis.is_consistent());
        assert!(!evaluate(&case, &basis).is_current());
    }

    #[test]
    fn test_the_fingerprint_is_deterministic_and_survives_a_json_round_trip() {
        let a = MeshBasis::from_case_inputs(&inputs(0.1, 5.0, "a"));
        let b = MeshBasis::from_case_inputs(&inputs(0.1, 5.0, "other wizard"));
        assert_eq!(a.fingerprint, b.fingerprint);
        assert_eq!(a.fingerprint.len(), 64);
        let text = serde_json::to_string(&a).unwrap();
        let back: MeshBasis = serde_json::from_str(&text).unwrap();
        assert_eq!(back, a);
        assert!(back.is_consistent());
        assert!(evaluate(&inputs(0.1, 5.0, "a"), &back).is_current());
        assert_ne!(
            a.fingerprint,
            MeshBasis::from_case_inputs(&inputs(0.2, 5.0, "a")).fingerprint
        );
    }

    /// TOR-06-EA4pCRv: the mark clears only on 0 differences; any difference keeps it (and the
    /// first change named stays the one named); a state with no basis changes nothing.
    #[test]
    fn test_tor_06_ea4pcrv_mark_clears_only_when_the_comparison_finds_nothing() {
        let basis = MeshBasis::from_case_inputs(&inputs(0.1, 5.0, "a"));
        let first = OutOfDate::new(4, "Domain upstream").with_how(HowChanged::Suppressed);
        let second = OutOfDate::new(6, "Base cell size").with_how(HowChanged::RolledBack);

        // No mark yet and the case now differs: the change is named.
        assert_eq!(
            mark_after_history_change(Some(&basis), None, &inputs(0.1, 5.5, "a"), first.clone()),
            Some(first.clone())
        );
        // A further change that still leaves a difference keeps the mark as it was.
        assert_eq!(
            mark_after_history_change(
                Some(&basis),
                Some(&first),
                &inputs(0.2, 5.0, "a"),
                second.clone()
            ),
            Some(first.clone())
        );
        // Back to the state the mesh was built from: 0 differences, so it clears.
        assert_eq!(
            mark_after_history_change(
                Some(&basis),
                Some(&first),
                &inputs(0.1, 5.0, "a"),
                second.clone()
            ),
            None
        );
        // One part still differs: stays out of date.
        let mut nearly = inputs(0.1, 5.0, "a");
        nearly["geometry"]["domain"]["downstream_chords"] = json!(10.5);
        assert_eq!(
            mark_after_history_change(Some(&basis), Some(&first), &nearly, second.clone()),
            Some(first.clone())
        );
        // No basis recorded: nothing to compare with, the mark is left alone.
        assert_eq!(
            mark_after_history_change(None, Some(&first), &inputs(0.1, 5.0, "a"), second.clone()),
            Some(first)
        );
        assert_eq!(
            mark_after_history_change(None, None, &inputs(0.1, 5.0, "a"), second),
            None
        );
    }

    #[test]
    fn test_tor_06_7j3ftmm_texts_name_the_change_and_the_next_action() {
        let mark = OutOfDate::new(4, "Domain upstream (chords)").with_how(HowChanged::Suppressed);
        let notice = mark.notice_text();
        assert_eq!(
            notice,
            "The mesh is out of date: change #4 (Domain upstream (chords)) was suppressed. \
             Next: click \"Mesh\" on the Mesh Workspace."
        );
        assert!(mark.flag_detail().contains("change #4"));
        let refusal = mark.refusal_text();
        assert!(refusal.contains("change #4"), "{refusal}");
        assert!(
            refusal.contains("click \"Mesh\" on the Mesh Workspace"),
            "{refusal}"
        );
        assert!(OutOfDate::new(5, "x")
            .notice_text()
            .contains("suppressed or rolled back"));
        assert!(mark
            .with_how(HowChanged::RolledBack)
            .notice_text()
            .contains("rolled back"));
    }
}
