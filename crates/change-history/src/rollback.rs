//! Epic czhzI0d: rolling back to any recorded change (and undoing the roll-back), the text that
//! says per change whether it can be suppressed, and the dependencies between changes of every
//! kind (a patch on a geometry import, a mesh setting on a refinement box).
//!
//! Like suppression, a roll-back never rewrites an earlier entry: it appends a `"rollback"`
//! entry, and "is this change rolled back" is derived by replaying the log (TOR-06-9hxOvqI:
//! rolled-back changes stay listed, for audit only).

use super::*;

/// Whether a change can be suppressed, with the reason it cannot (TOR-06-cBTXGNl): the History &
/// Trust screen shows [`Suppressibility::text`] on every row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Suppressibility {
    Can,
    Cannot(String),
}

impl Suppressibility {
    pub fn is_suppressible(&self) -> bool {
        matches!(self, Self::Can)
    }

    /// `"Can be suppressed"`, or `"Cannot be suppressed: <reason>"` — never a blank reason.
    pub fn text(&self) -> String {
        match self {
            Self::Can => ui_text::tr!("change_history.rollback.can_be_suppressed").to_string(),
            Self::Cannot(reason) => ui_text::tr!(
                "change_history.rollback.cannot_be_suppressed",
                reason = reason
            ),
        }
    }
}

/// The result of recording a roll-back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RollbackOutcome {
    /// The ordinal of the new `"rollback"` entry.
    pub entry_id: u64,
    /// The changes it marked "Rolled back" (ordinals, ascending).
    pub rolled_back: Vec<u64>,
}

/// `true` when two dotted state names overlap without being the same name: one is above the
/// other (`geometry.patches.patches.*` covers `geometry.patches.patches.2.name`). Identical names
/// are not a dependency — the later write simply wins.
pub fn touches_overlap(a: &str, b: &str) -> bool {
    if a == b {
        return false;
    }
    let covers = |outer: &str, inner: &str| {
        let outer = outer.strip_suffix(".*").unwrap_or(outer);
        inner
            .strip_prefix(outer)
            .is_some_and(|rest| rest.starts_with('.'))
    };
    covers(a, b) || covers(b, a)
}

/// The box number in a `"Refinement box N"` / `"Refinement box N level"` field.
fn box_number(field: &str) -> Option<u32> {
    field
        .strip_prefix("Refinement box ")?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

/// The patch name in a `"Surface levels 'name'"` field.
fn surface_levels_patch(field: &str) -> Option<&str> {
    field
        .strip_prefix("Surface levels '")
        .and_then(|rest| rest.strip_suffix('\''))
}

impl ChangeLog {
    /// Adds an entry, keeping the roll-back marks current.
    pub(crate) fn push_entry(&mut self, entry: ChangeEntry) {
        self.entries.push(entry);
        self.recompute_rollback_marks();
    }

    pub(crate) fn recompute_rollback_marks(&mut self) {
        let mut marks: Vec<Option<u64>> = vec![None; self.entries.len()];
        for (index, entry) in self.entries.iter().enumerate() {
            let id = index as u64 + 1;
            match entry.kind.as_str() {
                "rollback" => {
                    if let Some(target) = entry.rolls_back_to {
                        for later in (target + 1)..id {
                            let slot = &mut marks[later as usize - 1];
                            if slot.is_none() {
                                *slot = Some(id);
                            }
                        }
                    }
                }
                "rollback_undo" => {
                    if let Some(undone) = entry.undoes_rollback {
                        for slot in marks.iter_mut().filter(|m| **m == Some(undone)) {
                            *slot = None;
                        }
                    }
                }
                _ => {}
            }
        }
        self.rolled_back = marks;
    }

    /// Sets the snapshot of the case right after change `id` — for an action on the log
    /// (suppression, restoration), which has its snapshot once the case it produced is known.
    /// `false` when there is no change `id`.
    pub fn set_snapshot(&mut self, id: u64, snapshot: String) -> bool {
        match id
            .checked_sub(1)
            .and_then(|i| self.entries.get_mut(i as usize))
        {
            Some(entry) => {
                entry.snapshot = Some(snapshot);
                true
            }
            None => false,
        }
    }

    /// The ordinal of the roll-back that currently marks change `id` "Rolled back".
    pub fn rolled_back_by(&self, id: u64) -> Option<u64> {
        id.checked_sub(1)
            .and_then(|i| self.rolled_back.get(i as usize).copied().flatten())
    }

    /// Whether change `id` is marked "Rolled back": listed for audit, never applied.
    pub fn is_rolled_back(&self, id: u64) -> bool {
        self.rolled_back_by(id).is_some()
    }

    /// Whether change `id` is in the case now: it exists, is not an action on the log, and is
    /// neither suppressed nor rolled back.
    pub fn is_live(&self, id: u64) -> bool {
        self.entry(id).is_some_and(|e| !e.is_meta())
            && !self.is_suppressed(id)
            && !self.is_rolled_back(id)
    }

    /// Every live change that needs change `id` directly: a Case Setup edit on a patch it
    /// created, a patch on the geometry it imported, a mesh setting on the box or patch it made.
    pub fn direct_dependents(&self, id: u64) -> Vec<u64> {
        let Some(entry) = self.entry(id) else {
            return Vec::new();
        };
        let mut out = self.dependents_of(id);
        let category = entry.category.as_deref();
        let later = (id + 1)..=self.entries.len() as u64;
        match category {
            Some(category::GEOMETRY) => {
                // Up to the next live geometry change: what follows belongs to that one.
                for other in later {
                    if !self.is_live(other) {
                        continue;
                    }
                    let e = self.entry(other).unwrap();
                    match e.category.as_deref() {
                        Some(category::GEOMETRY) => break,
                        Some(category::PATCH) => out.push(other),
                        Some(category::MESH_SETTING)
                            if e.field.as_deref().and_then(surface_levels_patch).is_some() =>
                        {
                            out.push(other)
                        }
                        _ => {}
                    }
                }
            }
            Some(category::REFINEMENT_BOX) => {
                if let Some(n) = entry.field.as_deref().and_then(box_number) {
                    for other in later {
                        let e = self.entry(other).unwrap();
                        if self.is_live(other)
                            && e.category.as_deref() == Some(category::MESH_SETTING)
                            && e.field.as_deref().and_then(box_number) == Some(n)
                            && e.field.as_deref().is_some_and(|f| f.ends_with(" level"))
                        {
                            out.push(other);
                        }
                    }
                }
            }
            Some(category::PATCH) => {
                if let Some(name) = entry.patch_created.as_deref() {
                    for other in later {
                        let e = self.entry(other).unwrap();
                        if self.is_live(other)
                            && e.field.as_deref().and_then(surface_levels_patch) == Some(name)
                        {
                            out.push(other);
                        }
                    }
                }
            }
            _ => {}
        }
        // Overlapping writes that are not the same write (an element edit under a list a later
        // change replaced whole, or the other way round).
        if !entry.touches.is_empty() {
            for other in later_ids(self, id) {
                let e = self.entry(other).unwrap();
                if self.is_live(other)
                    && e.touches
                        .iter()
                        .any(|t| entry.touches.iter().any(|mine| touches_overlap(mine, t)))
                {
                    out.push(other);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Every live change that depends on change `id`, directly or through another (change #5 on
    /// the geometry #3 imported, and #8 on the patch #5 made): what a suppression of `id` must
    /// name before it goes ahead (TOR-06-kfpL0JN, TOR-06-saEGFwr).
    /// (PHY-37: every dependent is named, so nothing is dropped without a message.)
    pub fn dependents_closure(&self, id: u64) -> Vec<u64> {
        let mut seen: Vec<u64> = Vec::new();
        let mut queue = vec![id];
        while let Some(next) = queue.pop() {
            for dependent in self.direct_dependents(next) {
                if dependent != id && !seen.contains(&dependent) {
                    seen.push(dependent);
                    queue.push(dependent);
                }
            }
        }
        seen.sort_unstable();
        seen
    }

    /// Whether change `id` can be suppressed now, and if not why not (TOR-06-cBTXGNl). `running`
    /// names a mesher or solver job in progress (TOR-06-xudsVCW), which refuses every change to
    /// the case.
    pub fn suppressibility(&self, id: u64, running: Option<&str>) -> Suppressibility {
        use Suppressibility::{Can, Cannot};
        let Some(entry) = self.entry(id) else {
            return Cannot(ui_text::tr!(
                "change_history.rollback.there_is_no_change",
                id = id
            ));
        };
        if entry.is_meta() || entry.kind == RECOVERY_NOTE_KIND {
            return Cannot(
                ui_text::tr!("change_history.rollback.it_records_an_action_on_the").into(),
            );
        }
        if self.is_rolled_back(id) {
            return Cannot(ui_text::tr!(
                "change_history.rollback.it_was_rolled_back_change_and",
                id = self.rolled_back_by(id).unwrap_or(0)
            ));
        }
        if self.is_suppressed(id) {
            return Cannot(
                ui_text::tr!("change_history.rollback.it_is_already_suppressed_restore_it").into(),
            );
        }
        let is_case_setup_edit = entry.is_suppressible();
        let is_project_edit = entry.kind == PROJECT_EDIT_KIND;
        if !is_case_setup_edit && !(is_project_edit && entry.category.is_some()) {
            return Cannot(
                ui_text::tr!("change_history.rollback.it_records_a_decision_not_a").into(),
            );
        }
        if is_project_edit && entry.snapshot.is_none() {
            return Cannot(
                ui_text::tr!("change_history.rollback.it_was_recorded_before_the_project").into(),
            );
        }
        if let Some(job) = running {
            return Cannot(ui_text::tr!(
                "change_history.rollback.is_running_stop_it_then_try",
                job = job
            ));
        }
        let dependents = self.dependents_closure(id);
        if !dependents.is_empty() {
            return Cannot(ui_text::tr!(
                "change_history.rollback.depend_on_it",
                dependents = ordinals_text(&dependents),
                else_value = if dependents.len() == 1 { "s" } else { "" }
            ));
        }
        Can
    }

    /// Whether the case can be rolled back to the state right after change `id`; the reason it
    /// cannot otherwise.
    pub fn can_roll_back_to(&self, id: u64, running: Option<&str>) -> Result<(), String> {
        let Some(entry) = self.entry(id) else {
            return Err(ui_text::tr!(
                "change_history.rollback.there_is_no_change",
                id = id
            ));
        };
        if let Some(job) = running {
            return Err(ui_text::tr!(
                "change_history.rollback.is_running_stop_it_then_try",
                job = job
            ));
        }
        if entry.snapshot.is_none() {
            return Err(ui_text::tr!("change_history.rollback.no_snapshot_of_the_case_was").into());
        }
        if self.latest_snapshot().is_none() {
            return Err(ui_text::tr!("change_history.rollback.no_snapshot_of_the_case_as").into());
        }
        if let Some(by) = self.rolled_back_by(id) {
            return Err(ui_text::tr!(
                "change_history.rollback.it_was_rolled_back_by_change",
                by = by
            ));
        }
        if id == self.entries.len() as u64 {
            return Err(ui_text::tr!("change_history.rollback.the_case_is_already_in_the").into());
        }
        Ok(())
    }

    /// The snapshot of the case as it stands: that of the latest entry that has one. A roll-back
    /// records it as the state it left, which "Undo rollback" goes back to.
    pub fn latest_snapshot(&self) -> Option<String> {
        self.entries.iter().rev().find_map(|e| e.snapshot.clone())
    }

    /// Records the roll-back of the case to the state after change `target`: a `"rollback"` entry
    /// reading "Rolled back to change #N" (TOR-06-nwapp4B). The entry's own snapshot (numbered
    /// like the entry) is written by the caller with the state the case goes to; `before_snapshot`
    /// names the snapshot of the state it left.
    pub fn roll_back(&mut self, target: u64) -> Result<RollbackOutcome, String> {
        self.can_roll_back_to(target, None)?;
        // The new entry's own snapshot (the state the case goes to) is numbered like the entry.
        let snapshot = Some((self.entries.len() as u64 + 1).to_string());
        let before_snapshot = self.latest_snapshot();
        let before = self.rolled_back.clone();
        self.push_entry(ChangeEntry {
            timestamp: now_rfc3339(),
            kind: "rollback".to_string(),
            description: ui_text::tr!(
                "change_history.rollback.rolled_back_to_change",
                target = target
            ),
            rolls_back_to: Some(target),
            snapshot,
            before_snapshot,
            ..Default::default()
        });
        let entry_id = self.entries.len() as u64;
        let rolled_back = self
            .rolled_back
            .iter()
            .enumerate()
            .filter(|(i, now)| now.is_some() && before.get(*i).copied().flatten().is_none())
            .map(|(i, _)| i as u64 + 1)
            .filter(|&id| id != entry_id)
            .collect();
        Ok(RollbackOutcome {
            entry_id,
            rolled_back,
        })
    }

    /// The roll-back "Undo rollback" would undo: the latest `"rollback"` entry, if nothing but
    /// actions on the log has been recorded since it and it has not been undone. A new edit after
    /// a roll-back ends the chance to undo it (the new edit would be lost).
    pub fn undoable_rollback(&self) -> Option<u64> {
        let (index, entry) = self
            .entries
            .iter()
            .enumerate()
            .rfind(|(_, e)| e.kind == "rollback" || e.kind == "rollback_undo")?;
        if entry.kind != "rollback" || entry.before_snapshot.is_none() {
            return None;
        }
        let id = index as u64 + 1;
        self.entries[index + 1..]
            .iter()
            .all(|e| e.is_meta() || e.kind == RECOVERY_NOTE_KIND)
            .then_some(id)
    }

    /// Records "Undo rollback" for roll-back `rollback_id`: a `"rollback_undo"` entry, after
    /// which the changes it marked are no longer marked "Rolled back" (TOR-06-q2GCtyK).
    /// (PHY-38: a roll-back can be undone.)
    pub fn undo_rollback(&mut self, rollback_id: u64) -> Result<u64, String> {
        if self.undoable_rollback() != Some(rollback_id) {
            return Err(
                ui_text::tr!("change_history.rollback.this_roll_back_cannot_be_undone").into(),
            );
        }
        let rollback = self
            .entry(rollback_id)
            .cloned()
            .ok_or(ui_text::tr!("change_history.rollback.no_such_roll_back"))?;
        self.push_entry(ChangeEntry {
            timestamp: now_rfc3339(),
            kind: "rollback_undo".to_string(),
            description: ui_text::tr!(
                "change_history.rollback.undid_the_roll_back_to_change",
                rolls_back_to = rollback.rolls_back_to.unwrap_or(0)
            ),
            undoes_rollback: Some(rollback_id),
            // Its own snapshot, written by the caller from the roll-back's `before_snapshot`.
            snapshot: Some((self.entries.len() as u64 + 1).to_string()),
            before_snapshot: rollback.before_snapshot,
            ..Default::default()
        });
        Ok(self.entries.len() as u64)
    }
}

fn later_ids(log: &ChangeLog, id: u64) -> impl Iterator<Item = u64> {
    (id + 1)..=log.len() as u64
}

/// `"change #5"`, `"changes #5 and #8"`, `"changes #5, #6 and #8"`.
pub fn ordinals_text(ids: &[u64]) -> String {
    match ids {
        [] => String::new(),
        [one] => ui_text::tr!("change_history.rollback.change", one = one),
        [first @ .., last] => ui_text::tr!(
            "change_history.rollback.changes_and",
            value = first
                .iter()
                .map(|i| format!("#{i}"))
                .collect::<Vec<_>>()
                .join(", "),
            last = last
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project_edit(field: &str, cat: &str, snapshot: &str) -> ChangeEntry {
        ChangeEntry {
            timestamp: "2026-01-01T00:00:00Z".into(),
            kind: PROJECT_EDIT_KIND.into(),
            description: format!("{field} edited"),
            field: Some(field.into()),
            old_value: Some("a".into()),
            new_value: Some("b".into()),
            category: Some(cat.into()),
            snapshot: Some(snapshot.into()),
            ..Default::default()
        }
    }

    fn ten() -> ChangeLog {
        let mut log = ChangeLog::new();
        for n in 1..=10 {
            log.record(project_edit(
                &format!("Domain upstream {n}"),
                category::DOMAIN,
                &format!("s{n:02}"),
            ));
        }
        log
    }

    #[test]
    fn test_tor_06_emazp5m_rolling_back_marks_the_later_changes_and_keeps_them_listed() {
        let mut log = ten();
        let outcome = log.roll_back(4).unwrap();
        assert_eq!(outcome.entry_id, 11);
        assert_eq!(outcome.rolled_back, vec![5, 6, 7, 8, 9, 10]);
        assert_eq!(log.len(), 11, "nothing is removed");
        for id in 5..=10 {
            assert_eq!(log.rolled_back_by(id), Some(11));
            assert!(!log.is_live(id));
        }
        assert!(log.is_live(4));
        let entry = log.entry(11).unwrap();
        assert_eq!(entry.description, "Rolled back to change #4");
        assert_eq!(
            entry.snapshot.as_deref(),
            Some("11"),
            "numbered like the entry"
        );
        assert_eq!(
            entry.before_snapshot.as_deref(),
            Some("s10"),
            "the state it left"
        );
    }

    #[test]
    fn test_tor_06_9hxovqi_a_new_edit_after_the_rollback_follows_the_rollback_entry() {
        let mut log = ten();
        log.roll_back(4).unwrap();
        let id = log.record(project_edit("Domain upstream x", category::DOMAIN, "s12"));
        assert_eq!(id, 12);
        assert!(log.is_live(12));
        assert!(log.is_rolled_back(7));
        // A rolled-back change cannot be rolled back to nor suppressed on its own.
        assert!(log.can_roll_back_to(7, None).is_err());
        assert!(!log.suppressibility(7, None).is_suppressible());
        assert!(log.suppressibility(7, None).text().contains("rolled back"));
    }

    #[test]
    fn test_tor_06_q2gctyk_undoing_the_rollback_unmarks_the_changes_and_is_recorded() {
        let mut log = ten();
        log.roll_back(4).unwrap();
        assert_eq!(log.undoable_rollback(), Some(11));
        let undo = log.undo_rollback(11).unwrap();
        assert_eq!(undo, 12);
        assert!((5..=10).all(|id| !log.is_rolled_back(id) && log.is_live(id)));
        let entry = log.entry(12).unwrap();
        assert_eq!(entry.kind, "rollback_undo");
        assert_eq!(entry.snapshot.as_deref(), Some("12"));
        assert_eq!(
            entry.before_snapshot.as_deref(),
            Some("s10"),
            "restores the state it left"
        );
        assert_eq!(log.undoable_rollback(), None, "already undone");
        assert!(log.undo_rollback(11).is_err());
    }

    #[test]
    fn test_a_new_edit_after_a_rollback_ends_the_chance_to_undo_it() {
        let mut log = ten();
        log.roll_back(4).unwrap();
        log.record(project_edit("Domain upstream x", category::DOMAIN, "s12"));
        assert_eq!(log.undoable_rollback(), None);
        assert!(log.undo_rollback(11).is_err());
    }

    #[test]
    fn test_a_rollback_to_a_change_without_a_snapshot_or_to_the_last_change_is_refused() {
        let mut log = ten();
        log.record(ChangeEntry::field_edit("Inlet velocity (m/s)", "1", "2"));
        assert!(log.can_roll_back_to(11, None).is_err());
        assert!(log.can_roll_back_to(10, None).is_ok());
        assert!(log.roll_back(11).is_err());
        assert_eq!(log.len(), 11, "a refused rollback records nothing");
        let reason = log.can_roll_back_to(5, Some("the solver run")).unwrap_err();
        assert!(reason.contains("the solver run is running"), "{reason}");
    }

    #[test]
    fn test_a_suppression_that_was_rolled_back_no_longer_applies() {
        let mut log = ChangeLog::new();
        for n in 1..=3 {
            log.record(ChangeEntry {
                snapshot: Some(format!("s{n}")),
                ..ChangeEntry::field_edit(format!("Field {n}"), "0", "1")
            });
        }
        log.suppress(2).unwrap();
        log.entries[3].snapshot = Some("s4".into());
        assert!(log.is_suppressed(2));
        log.roll_back(3).unwrap();
        assert!(log.is_rolled_back(4), "the suppression is rolled back");
        assert!(!log.is_suppressed(2), "so change #2 is back in the case");
        assert_eq!(
            log.rebuild_full().get("Field 2").map(String::as_str),
            Some("1")
        );
    }

    #[test]
    fn test_tor_06_cbtxgnl_every_row_says_whether_it_can_be_suppressed_and_why_not() {
        let mut log = ChangeLog::new();
        log.record(project_edit("Geometry", category::GEOMETRY, "s1"));
        log.record(ChangeEntry {
            patch_created: Some("wing".into()),
            ..project_edit("Patch 'wing'", category::PATCH, "s2")
        });
        log.record(project_edit(
            "Domain upstream (chords)",
            category::DOMAIN,
            "s3",
        ));
        log.record(ChangeEntry::field_edit("Inlet velocity (m/s)", "1", "2"));
        log.record(ChangeEntry {
            snapshot: None,
            ..project_edit("Material point", category::MATERIAL_POINT, "x")
        });
        log.record(ChangeEntry {
            kind: "mesh_quality_override".into(),
            description: "override".into(),
            ..Default::default()
        });
        for id in 1..=6 {
            let text = log.suppressibility(id, None).text();
            assert!(
                text == "Can be suppressed"
                    || (text.starts_with("Cannot be suppressed: ")
                        && text.len() > "Cannot be suppressed: ".len() + 4),
                "{id}: {text}"
            );
        }
        // The geometry has the patch depending on it.
        assert_eq!(
            log.suppressibility(1, None),
            Suppressibility::Cannot("change #2 depends on it".into())
        );
        assert!(log.suppressibility(3, None).is_suppressible());
        assert!(log.suppressibility(4, None).is_suppressible());
        assert!(log.suppressibility(5, None).text().contains("snapshot"));
        assert!(log.suppressibility(6, None).text().contains("decision"));
        let running = log.suppressibility(3, Some("the solver run")).text();
        assert!(running.contains("the solver run is running"), "{running}");
    }

    #[test]
    fn test_tor_06_kfpl0jn_the_geometry_names_the_patch_and_the_condition_on_it() {
        let mut log = ChangeLog::new();
        log.record(project_edit(
            "Domain upstream (chords)",
            category::DOMAIN,
            "s1",
        ));
        log.record(project_edit(
            "Domain downstream (chords)",
            category::DOMAIN,
            "s2",
        ));
        log.record(project_edit("Geometry", category::GEOMETRY, "s3"));
        log.record(project_edit(
            "Material point",
            category::MATERIAL_POINT,
            "s4",
        ));
        log.record(ChangeEntry {
            patch_created: Some("wing".into()),
            ..project_edit("Patch 'wing'", category::PATCH, "s5")
        });
        log.record(project_edit(
            "Domain upstream (chords)",
            category::DOMAIN,
            "s6",
        ));
        log.record(project_edit(
            "Material point",
            category::MATERIAL_POINT,
            "s7",
        ));
        log.record(ChangeEntry::field_edit_referencing_patch(
            "Boundary condition (wing)",
            "none",
            "noSlip",
            "wing",
        ));
        assert_eq!(log.dependents_closure(3), vec![5, 8]);
        let reason = log.suppressibility(3, None).text();
        assert_eq!(
            reason,
            "Cannot be suppressed: changes #5 and #8 depend on it"
        );
        // The patch's own dependents are the condition only.
        assert_eq!(log.dependents_closure(5), vec![8]);
    }

    #[test]
    fn test_a_later_geometry_import_takes_over_the_patches_after_it() {
        let mut log = ChangeLog::new();
        log.record(project_edit("Geometry", category::GEOMETRY, "s1"));
        log.record(project_edit("Geometry", category::GEOMETRY, "s2"));
        log.record(project_edit("Patch 'a'", category::PATCH, "s3"));
        assert!(log.dependents_closure(1).is_empty());
        assert_eq!(log.dependents_closure(2), vec![3]);
    }

    #[test]
    fn test_tor_06_saegfwr_a_box_names_the_mesh_setting_that_sets_its_level() {
        let mut log = ChangeLog::new();
        for n in 1..=3 {
            log.record(project_edit(
                "Domain upstream (chords)",
                category::DOMAIN,
                &format!("s{n}"),
            ));
        }
        log.record(project_edit(
            "Refinement box 1",
            category::REFINEMENT_BOX,
            "s4",
        ));
        log.record(project_edit(
            "Refinement box 2",
            category::REFINEMENT_BOX,
            "s5",
        ));
        log.record(project_edit(
            "Refinement box 1 level",
            category::MESH_SETTING,
            "s6",
        ));
        assert_eq!(log.dependents_closure(4), vec![6]);
        assert_eq!(
            log.suppressibility(4, None).text(),
            "Cannot be suppressed: change #6 depends on it"
        );
        assert!(log.suppressibility(5, None).is_suppressible());
        assert!(log.suppressibility(6, None).is_suppressible());
    }

    #[test]
    fn test_overlapping_writes_depend_but_identical_ones_do_not() {
        assert!(touches_overlap(
            "geometry.patches.patches.*",
            "geometry.patches.patches.2.name"
        ));
        assert!(touches_overlap(
            "geometry.patches.patches.2.name",
            "geometry.patches.patches.*"
        ));
        assert!(!touches_overlap(
            "geometry.domain.upstream_chords",
            "geometry.domain.upstream_chords"
        ));
        assert!(!touches_overlap(
            "geometry.patches.patches.1.name",
            "geometry.patches.patches.2.name"
        ));
        assert!(!touches_overlap("geometry.domain.a", "geometry.domainx.a"));
        let mut log = ChangeLog::new();
        let edit = |snap: &str, touches: &[&str]| ChangeEntry {
            touches: touches.iter().map(|t| t.to_string()).collect(),
            ..project_edit("Domain upstream (chords)", category::DOMAIN, snap)
        };
        log.record(edit("s1", &["geometry.domain.upstream_chords"]));
        log.record(edit("s2", &["geometry.domain.upstream_chords"]));
        assert!(log.dependents_closure(1).is_empty(), "the later write wins");
        log.record(edit("s3", &["geometry.domain.*"]));
        assert_eq!(log.dependents_closure(1), vec![3]);
    }

    #[test]
    fn test_the_new_fields_are_absent_from_old_lines_and_old_lines_still_parse() {
        let plain = serde_json::to_string(&ChangeEntry::field_edit("f", "a", "b")).unwrap();
        for new in [
            "snapshot",
            "before_snapshot",
            "category",
            "touches",
            "rolls_back_to",
        ] {
            assert!(!plain.contains(new), "{new} in {plain}");
        }
        let old = r#"{"timestamp":"t","kind":"field_edit","description":"d"}"#;
        let parsed: ChangeEntry = serde_json::from_str(old).unwrap();
        assert!(parsed.snapshot.is_none() && parsed.touches.is_empty());
    }

    #[test]
    fn test_ordinals_text() {
        assert_eq!(ordinals_text(&[5]), "change #5");
        assert_eq!(ordinals_text(&[5, 8]), "changes #5 and #8");
        assert_eq!(ordinals_text(&[5, 6, 8]), "changes #5, #6 and #8");
    }
}
