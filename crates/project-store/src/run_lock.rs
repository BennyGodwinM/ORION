//! A minimal run-locking primitive. TOR-08-HqCeiax requires refusing to re-run or delete "a
//! locked run," but no run/solver-execution model exists anywhere yet — Run Control &
//! Monitoring (Epic YptOlU9) owns that. This is deliberately just the lock semantics: Epic
//! YptOlU9 attaches real solver-run content to this same `Run` type later.
//!
//! PRJ-12: a locked run is not overwritten or deleted by accident.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub id: String,
    pub locked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunLockedError;

impl std::fmt::Display for RunLockedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            ui_text::tr!("project_store.run_lock.this_run_is_locked")
        )
    }
}

impl Run {
    pub fn attempt_rerun(&self) -> Result<(), RunLockedError> {
        if self.locked {
            Err(RunLockedError)
        } else {
            Ok(())
        }
    }

    pub fn attempt_delete(&self) -> Result<(), RunLockedError> {
        if self.locked {
            Err(RunLockedError)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TOR-08-HqCeiax: a locked run refuses both actions, naming the exact reason.
    /// PRJ-12: a locked run refuses a re-run and a delete.
    #[test]
    fn test_locked_run_refuses_rerun_and_delete_with_named_reason() {
        let run = Run {
            id: "run-1".to_string(),
            locked: true,
        };
        assert_eq!(run.attempt_rerun(), Err(RunLockedError));
        assert_eq!(run.attempt_delete(), Err(RunLockedError));
        assert_eq!(
            run.attempt_rerun().unwrap_err().to_string(),
            "this run is locked"
        );
    }

    #[test]
    fn test_unlocked_run_allows_both() {
        let run = Run {
            id: "run-1".to_string(),
            locked: false,
        };
        assert_eq!(run.attempt_rerun(), Ok(()));
        assert_eq!(run.attempt_delete(), Ok(()));
    }
}
