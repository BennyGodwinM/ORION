//! A snapshot-based undo/redo stack: cloning the whole state per edit is simple and obviously
//! correct for a project this size, unlike a diff/patch scheme that would need its own
//! correctness proof. TOR-08-DCa18VD.

/// (BAS-03: multi-level undo and redo of setup edits.)
#[derive(Debug, Default)]
pub struct UndoStack<T> {
    past: Vec<T>,
    future: Vec<T>,
}

impl<T: Clone> UndoStack<T> {
    pub fn new() -> Self {
        Self {
            past: Vec::new(),
            future: Vec::new(),
        }
    }

    /// Records `current` as the state *before* the edit about to happen. Call this before
    /// mutating, with the pre-edit state. Starting a new edit clears the redo stack — redo only
    /// replays edits undone from the current position, not a parallel history.
    pub fn push(&mut self, current: T) {
        self.past.push(current);
        self.future.clear();
    }

    /// Pops the most recent pushed state, moving `current` (the state being undone *from*) onto
    /// the redo stack so `redo` can restore it. Returns `None` when there is nothing to undo.
    pub fn undo(&mut self, current: T) -> Option<T> {
        let previous = self.past.pop()?;
        self.future.push(current);
        Some(previous)
    }

    /// The inverse of `undo`.
    pub fn redo(&mut self, current: T) -> Option<T> {
        let next = self.future.pop()?;
        self.past.push(current);
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TOR-08-DCa18VD: 100 scripted edits, each producing a distinguishable state; undoing all
    /// 100 restores exactly the state recorded before each edit, in order, and redoing all 100
    /// restores exactly the state recorded after each edit.
    /// BAS-03: 100 edits undone and redone in sequence.
    #[test]
    fn test_100_edits_undo_all_then_redo_all_matches_recorded_state_at_each_step() {
        let mut stack = UndoStack::<u32>::new();
        let mut current = 0u32;
        let mut history = vec![current]; // history[i] = state after i edits

        for edit in 1..=100u32 {
            stack.push(current);
            current = edit; // the "edit" — a distinguishable new state
            history.push(current);
        }
        assert_eq!(current, 100);

        // Undo all 100: after undoing i times, current must equal history[100 - i].
        for i in 1..=100u32 {
            current = stack
                .undo(current)
                .expect("should have history left to undo");
            assert_eq!(current, history[(100 - i) as usize]);
        }
        assert!(!stack.can_undo());

        // Redo all 100: after redoing i times, current must equal history[i].
        for i in 1..=100u32 {
            current = stack.redo(current).expect("should have redo history left");
            assert_eq!(current, history[i as usize]);
        }
        assert!(!stack.can_redo());
    }

    #[test]
    fn test_new_edit_after_undo_clears_redo_history() {
        let mut stack = UndoStack::<u32>::new();
        stack.push(0);
        let current = stack.undo(1).unwrap();
        assert_eq!(current, 0);
        assert!(stack.can_redo());

        stack.push(current);
        assert!(!stack.can_redo(), "a new edit must clear the redo stack");
    }
}
