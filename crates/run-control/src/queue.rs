//! RUN-10: the user's run queue. Cases are queued, given a priority, reordered and cancelled;
//! one worker thread runs them one at a time, each to completion, in the queue's order:
//! highest priority first, then the order the list shows. A cancelled case never starts; a
//! case cancelled while it runs is stopped (its OpenFOAM process too). Each case runs like a
//! headless sweep case (`sweep::run_one_case`: meshed first if it has no mesh yet, then solved).

use crate::sweep::{CaseOutcome, PreSolve, SweepControl};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use wsl2_bridge::{Backend, OpenFoamInstallation};

/// A queued case's priority: High runs before Normal, Normal before Low.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Low,
    #[default]
    Normal,
    High,
}

impl Priority {
    pub const ALL: [Priority; 3] = [Priority::High, Priority::Normal, Priority::Low];

    pub fn label(self) -> &'static str {
        match self {
            Priority::High => ui_text::tr!("run_control.queue.high"),
            Priority::Normal => ui_text::tr!("run_control.queue.normal"),
            Priority::Low => ui_text::tr!("run_control.queue.low"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueueState {
    Queued,
    Running,
    Converged,
    /// Ran to its end time without converging.
    Finished,
    /// Failed (or was stopped), with why.
    Failed(String),
    /// Cancelled before it started: it never ran.
    Cancelled,
}

impl QueueState {
    pub fn label(&self) -> String {
        match self {
            QueueState::Queued => ui_text::tr!("run_control.queue.queued").into(),
            QueueState::Running => ui_text::tr!("run_control.queue.running").into(),
            QueueState::Converged => ui_text::tr!("run_control.queue.converged").into(),
            QueueState::Finished => ui_text::tr!("run_control.queue.finished_not_converged").into(),
            QueueState::Failed(why) => ui_text::tr!("run_control.queue.failed", why = why),
            QueueState::Cancelled => ui_text::tr!("run_control.queue.cancelled_not_run").into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueEntry {
    pub id: u64,
    pub dir: PathBuf,
    /// The case folder's name (shown; never the whole path).
    pub name: String,
    pub priority: Priority,
    pub state: QueueState,
    /// PHY-39: the exact inputs the case's solver started from, once it has started (only when
    /// the queue runs with an inputs store).
    pub inputs: Option<crate::run_inputs::RunInputs>,
    /// F22 (full-app test): how the case's run ended, once it has (the app records it in the
    /// project's Run History).
    pub outcome: Option<CaseOutcome>,
}

#[derive(Default)]
struct Inner {
    /// In the order shown: every queued entry is in run order (priority, then position).
    entries: Vec<QueueEntry>,
    next_id: u64,
    /// The stop flag of each running case (PHY-31: several run at once).
    running_stops: Vec<(u64, Arc<AtomicBool>)>,
    /// How many worker threads are still taking cases from the queue.
    workers: usize,
    /// The order cases actually started in (ids), for the record and the tests.
    started: Vec<u64>,
}

impl Inner {
    /// Keeps the queued entries in run order: a stable sort by priority, highest first, of the
    /// queued entries only (entries that started or ended stay where they are).
    fn reorder(&mut self) {
        let slots: Vec<usize> = (0..self.entries.len())
            .filter(|&i| self.entries[i].state == QueueState::Queued)
            .collect();
        let mut queued: Vec<QueueEntry> = slots.iter().map(|&i| self.entries[i].clone()).collect();
        queued.sort_by_key(|e| std::cmp::Reverse(e.priority));
        for (slot, entry) in slots.into_iter().zip(queued) {
            self.entries[slot] = entry;
        }
    }

    fn position(&self, id: u64) -> Option<usize> {
        self.entries.iter().position(|e| e.id == id)
    }
}

/// PHY-31: how many cases may run at once within a core limit when each case uses
/// `cores_per_case` cores: the limit divided by the cores per case, at least 1 (a case wider
/// than the limit still runs, alone).
pub fn cases_at_once(core_limit: u32, cores_per_case: u32) -> usize {
    (core_limit / cores_per_case.max(1)).max(1) as usize
}

/// How the queue's worker makes a backend for each case.
pub type MakeBackend = Arc<dyn Fn() -> Box<dyn Backend + Send> + Send + Sync>;

/// The run queue. Cheap to clone: clones share one queue.
#[derive(Clone, Default)]
pub struct RunQueue {
    inner: Arc<Mutex<Inner>>,
}

impl RunQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues a case folder with Normal priority; returns its id.
    pub fn add(&self, dir: PathBuf) -> u64 {
        self.add_with_priority(dir, Priority::Normal)
    }

    pub fn add_with_priority(&self, dir: PathBuf, priority: Priority) -> u64 {
        self.add_entry(dir, priority, None)
    }

    /// Queues a case folder with Normal priority under `name` (a study case's label, PHY-31)
    /// instead of the folder's own name.
    pub fn add_with_name(&self, dir: PathBuf, name: String) -> u64 {
        self.add_entry(dir, Priority::Normal, Some(name))
    }

    fn add_entry(&self, dir: PathBuf, priority: Priority, label: Option<String>) -> u64 {
        let mut inner = self.inner.lock().unwrap();
        inner.next_id += 1;
        let id = inner.next_id;
        // The folder's own name, split on either separator (a Windows path on any host).
        let name = label.unwrap_or_else(|| {
            dir.to_string_lossy() // path-ok: split down to the folder's own name
                .rsplit(['\\', '/'])
                .find(|part| !part.is_empty())
                .unwrap_or("case")
                .to_string()
        });
        inner.entries.push(QueueEntry {
            id,
            dir,
            name,
            priority,
            state: QueueState::Queued,
            inputs: None,
            outcome: None,
        });
        inner.reorder();
        id
    }

    /// Every entry, in the order shown (queued ones in the order they will run).
    pub fn entries(&self) -> Vec<QueueEntry> {
        self.inner.lock().unwrap().entries.clone()
    }

    /// The ids of the cases that started, in the order they started.
    pub fn started_order(&self) -> Vec<u64> {
        self.inner.lock().unwrap().started.clone()
    }

    /// Sets a queued case's priority (and moves it to its place). A case that started keeps its.
    pub fn set_priority(&self, id: u64, priority: Priority) -> bool {
        let mut inner = self.inner.lock().unwrap();
        let Some(i) = inner.position(id) else {
            return false;
        };
        if inner.entries[i].state != QueueState::Queued {
            return false;
        }
        inner.entries[i].priority = priority;
        inner.reorder();
        true
    }

    /// Moves a queued case one place earlier (`up`) or later among the queued cases. Passing a
    /// case of another priority takes that case's priority, so the shown order stays the run
    /// order.
    pub fn move_entry(&self, id: u64, up: bool) -> bool {
        let mut inner = self.inner.lock().unwrap();
        let Some(i) = inner.position(id) else {
            return false;
        };
        if inner.entries[i].state != QueueState::Queued {
            return false;
        }
        let neighbour = if up {
            (0..i)
                .rev()
                .find(|&j| inner.entries[j].state == QueueState::Queued)
        } else {
            (i + 1..inner.entries.len()).find(|&j| inner.entries[j].state == QueueState::Queued)
        };
        let Some(j) = neighbour else {
            return false;
        };
        inner.entries[i].priority = inner.entries[j].priority;
        inner.entries.swap(i, j);
        true
    }

    /// Cancels a case: a queued one never starts; a running one is stopped. Returns whether
    /// anything was cancelled.
    pub fn cancel(&self, id: u64) -> bool {
        let mut inner = self.inner.lock().unwrap();
        let Some(i) = inner.position(id) else {
            return false;
        };
        match inner.entries[i].state {
            QueueState::Queued => {
                inner.entries[i].state = QueueState::Cancelled;
                true
            }
            QueueState::Running => {
                if let Some((_, stop)) = inner
                    .running_stops
                    .iter()
                    .find(|(running, _)| *running == id)
                {
                    stop.store(true, Ordering::SeqCst);
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    /// Removes the entries that are done (converged, finished, failed or cancelled).
    pub fn clear_finished(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner
            .entries
            .retain(|e| matches!(e.state, QueueState::Queued | QueueState::Running));
    }

    /// Whether a worker is running a case (or about to).
    pub fn is_running(&self) -> bool {
        self.inner.lock().unwrap().workers > 0
    }

    /// Takes the next case to run (marks it Running), or `None` when nothing is queued.
    fn take_next(&self) -> Option<(u64, PathBuf, Arc<AtomicBool>)> {
        let mut inner = self.inner.lock().unwrap();
        let Some(i) = inner
            .entries
            .iter()
            .position(|e| e.state == QueueState::Queued)
        else {
            inner.workers = inner.workers.saturating_sub(1);
            return None;
        };
        inner.entries[i].state = QueueState::Running;
        let id = inner.entries[i].id;
        let stop = Arc::new(AtomicBool::new(false));
        inner.running_stops.push((id, Arc::clone(&stop)));
        inner.started.push(id);
        Some((id, inner.entries[i].dir.clone(), stop))
    }

    fn finish(&self, id: u64, outcome: &CaseOutcome, stopped_by_user: bool) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(i) = inner.position(id) {
            inner.entries[i].inputs = outcome.inputs.clone();
            inner.entries[i].outcome = Some(outcome.clone());
            inner.entries[i].state = if stopped_by_user {
                QueueState::Failed(
                    ui_text::tr!("run_control.queue.cancelled_while_running_and_stopped").into(),
                )
            } else if outcome.converged {
                QueueState::Converged
            } else if outcome.failed {
                QueueState::Failed(
                    outcome.failure.clone().unwrap_or_else(|| {
                        ui_text::tr!("run_control.queue.the_solver_failed").into()
                    }),
                )
            } else {
                QueueState::Finished
            };
        }
        inner.running_stops.retain(|(running, _)| *running != id);
    }

    /// Starts running the queue on one worker thread, if it is not already running: the cases
    /// run one at a time, in order, until none is queued (`start_parallel` with one). `on_change` is called (from the worker)
    /// whenever an entry changes state, e.g. to repaint the window. `settings` gives every case
    /// its inputs store (PHY-39), divergence guard (RUN-13), wall-time limit (RUN-11) and cores;
    /// its `cancel` flag is not used (each case has its own Cancel).
    pub fn start(
        &self,
        installation: OpenFoamInstallation,
        make_backend: MakeBackend,
        pre_solve: PreSolve,
        on_change: Arc<dyn Fn() + Send + Sync>,
        settings: SweepControl,
    ) -> bool {
        self.start_parallel(
            installation,
            make_backend,
            pre_solve,
            on_change,
            settings,
            1,
        )
    }

    /// PHY-31: like `start`, with `max_cases` worker threads, so at most `max_cases` cases run
    /// at once (at least 1). Each case takes the next queued one when it ends, a failing case
    /// never stops the others, and the queue is idle again once no worker has a case left.
    pub fn start_parallel(
        &self,
        installation: OpenFoamInstallation,
        make_backend: MakeBackend,
        pre_solve: PreSolve,
        on_change: Arc<dyn Fn() + Send + Sync>,
        settings: SweepControl,
        max_cases: usize,
    ) -> bool {
        let max_cases = max_cases.max(1);
        {
            let mut inner = self.inner.lock().unwrap();
            if inner.workers > 0 {
                return false;
            }
            inner.workers = max_cases;
        }
        for _ in 0..max_cases {
            let queue = self.clone();
            let installation = installation.clone();
            let make_backend = Arc::clone(&make_backend);
            let pre_solve = Arc::clone(&pre_solve);
            let on_change = Arc::clone(&on_change);
            let settings = settings.clone();
            std::thread::spawn(move || {
                while let Some((id, dir, stop)) = queue.take_next() {
                    on_change();
                    let control = SweepControl {
                        cancel: Arc::clone(&stop),
                        case_timeout: None,
                        cores: settings.cores.max(1),
                        ..settings.clone()
                    };
                    let backend = make_backend();
                    let outcome = crate::sweep::run_one_case(
                        id as usize,
                        dir,
                        &installation,
                        backend,
                        &pre_solve,
                        &control,
                    );
                    queue.finish(id, &outcome, stop.load(Ordering::SeqCst));
                    on_change();
                }
                on_change();
            });
        }
        true
    }

    /// Blocks until the worker has nothing left to run (tests and shutdown).
    pub fn wait_idle(&self, timeout: std::time::Duration) -> bool {
        let deadline = std::time::Instant::now() + timeout;
        while self.is_running() {
            if std::time::Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stub_backend::StubBackend;
    use wsl2_bridge::OpenFoamVersion;

    fn installation() -> OpenFoamInstallation {
        OpenFoamInstallation::new("Ubuntu", "/opt/openfoam2406", OpenFoamVersion::V2406)
    }

    fn no_mesh() -> PreSolve {
        Arc::new(|_, _, _, _| Ok(None))
    }

    fn queue_of(n: usize) -> (RunQueue, Vec<u64>) {
        let queue = RunQueue::new();
        let ids = (0..n)
            .map(|i| queue.add(PathBuf::from(format!("C:\\cases\\case-{i}"))))
            .collect();
        (queue, ids)
    }

    /// `n` runnable case folders under the temp folder, named case-0 ... (PHY-31 runs them).
    fn runnable_cases(label: &str, n: usize) -> (RunQueue, Vec<u64>) {
        let root = std::env::temp_dir().join(format!("orion-queue-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let queue = RunQueue::new();
        let ids = (0..n)
            .map(|i| {
                let dir = root.join(format!("case-{i}"));
                stub_backend::fixtures::write_runnable_case_files(&dir).unwrap();
                queue.add(dir)
            })
            .collect();
        (queue, ids)
    }

    fn names(queue: &RunQueue) -> Vec<String> {
        queue.entries().into_iter().map(|e| e.name).collect()
    }

    /// RUN-10 pass criterion: eight queued cases run in the set order (priorities set and the
    /// order changed by the user), and a cancelled case does not start.
    #[test]
    fn test_run10_eight_cases_run_in_set_order_cancelled_never_starts() {
        let (queue, ids) = queue_of(8);
        // The user's order: case-5 first (High), case-7 last (Low), case-2 moved up twice,
        // case-3 cancelled.
        assert!(queue.set_priority(ids[5], Priority::High));
        assert!(queue.set_priority(ids[7], Priority::Low));
        assert!(queue.move_entry(ids[2], true));
        assert!(queue.move_entry(ids[2], true));
        assert!(queue.cancel(ids[3]));
        let expected: Vec<u64> = [5, 2, 0, 1, 4, 6, 7].iter().map(|&i| ids[i]).collect();
        let shown: Vec<u64> = queue
            .entries()
            .into_iter()
            .filter(|e| e.state == QueueState::Queued)
            .map(|e| e.id)
            .collect();
        assert_eq!(shown, expected, "{:?}", names(&queue));

        let made = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = Arc::clone(&made);
        queue.start(
            installation(),
            Arc::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
                Box::new(StubBackend::new().with_exit_code(0)) as Box<dyn Backend + Send>
            }),
            no_mesh(),
            Arc::new(|| {}),
            SweepControl::default(),
        );
        assert!(queue.wait_idle(std::time::Duration::from_secs(30)));
        assert_eq!(queue.started_order(), expected);
        assert_eq!(
            made.load(Ordering::SeqCst),
            7,
            "the cancelled case made no backend"
        );
        let entries = queue.entries();
        let cancelled = entries.iter().find(|e| e.id == ids[3]).unwrap();
        assert_eq!(cancelled.state, QueueState::Cancelled);
        assert!(entries
            .iter()
            .filter(|e| e.id != ids[3])
            .all(|e| !matches!(e.state, QueueState::Queued | QueueState::Running)));
    }

    #[test]
    fn test_priority_and_moves_keep_shown_order_the_run_order() {
        let (queue, ids) = queue_of(3);
        queue.set_priority(ids[2], Priority::High);
        assert_eq!(names(&queue), ["case-2", "case-0", "case-1"]);
        // Moving case-0 above the High case takes its priority.
        assert!(queue.move_entry(ids[0], true));
        assert_eq!(names(&queue), ["case-0", "case-2", "case-1"]);
        assert_eq!(queue.entries()[0].priority, Priority::High);
        // Nothing above the first, nothing below the last.
        assert!(!queue.move_entry(ids[0], true));
        assert!(!queue.move_entry(ids[1], false));
    }

    #[test]
    fn test_cancelling_a_running_case_stops_it() {
        let queue = RunQueue::new();
        let id = queue.add(PathBuf::from("C:\\cases\\long"));
        queue.start(
            installation(),
            Arc::new(|| {
                Box::new(StubBackend::new().with_keeps_running()) as Box<dyn Backend + Send>
            }),
            Arc::new(|_, _, _, stop: &AtomicBool| {
                // Stands in for a long meshing step that honours the stop flag.
                while !stop.load(Ordering::SeqCst) {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Ok(None)
            }),
            Arc::new(|| {}),
            SweepControl::default(),
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while queue.entries()[0].state != QueueState::Running {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(queue.cancel(id));
        assert!(queue.wait_idle(std::time::Duration::from_secs(10)));
        assert!(matches!(queue.entries()[0].state, QueueState::Failed(_)));
    }

    /// PHY-31 pass criterion: with 8 cases and a limit of 2 at once, no more than 2 run at one
    /// time (and 2 do run together), a case that fails on purpose does not stop the others, and
    /// every case that did not fail finishes.
    #[test]
    fn test_phy_31_eight_cases_two_at_once_one_failing_case_does_not_stop_the_rest() {
        let (queue, ids) = runnable_cases("phy31", 8);
        let now = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let most = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (now_in, most_in) = (Arc::clone(&now), Arc::clone(&most));
        let pre_solve: PreSolve = Arc::new(move |dir, _, _, _| {
            let at_once = now_in.fetch_add(1, Ordering::SeqCst) + 1;
            most_in.fetch_max(at_once, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(40));
            now_in.fetch_sub(1, Ordering::SeqCst);
            if dir.ends_with("case-3") {
                return Err("meshing failed on purpose".to_string());
            }
            Ok(None)
        });
        assert!(queue.start_parallel(
            installation(),
            Arc::new(|| Box::new(StubBackend::new().with_exit_code(0)) as Box<dyn Backend + Send>),
            pre_solve,
            Arc::new(|| {}),
            SweepControl::default(),
            2,
        ));
        // A second start while the workers run is refused.
        assert!(!queue.start(
            installation(),
            Arc::new(|| Box::new(StubBackend::new().with_exit_code(0)) as Box<dyn Backend + Send>),
            no_mesh(),
            Arc::new(|| {}),
            SweepControl::default(),
        ));
        assert!(queue.wait_idle(std::time::Duration::from_secs(30)));
        assert_eq!(
            most.load(Ordering::SeqCst),
            2,
            "two ran together, never more"
        );
        assert_eq!(queue.started_order().len(), 8);
        let entries = queue.entries();
        for (i, id) in ids.iter().enumerate() {
            let state = &entries.iter().find(|e| e.id == *id).unwrap().state;
            if i == 3 {
                assert!(matches!(state, QueueState::Failed(_)), "{state:?}");
            } else {
                assert!(
                    matches!(state, QueueState::Finished | QueueState::Converged),
                    "case {i}: {state:?}"
                );
            }
        }
    }

    #[test]
    fn test_phy_31_cases_at_once_is_the_core_limit_over_the_cores_per_case() {
        assert_eq!(cases_at_once(8, 2), 4);
        assert_eq!(cases_at_once(7, 2), 3);
        assert_eq!(cases_at_once(8, 1), 8);
        assert_eq!(cases_at_once(8, 0), 8);
        // A case wider than the limit still runs, alone.
        assert_eq!(cases_at_once(2, 4), 1);
        assert_eq!(cases_at_once(0, 1), 1);
    }

    /// Cancelling one running case stops only that case while another keeps running.
    #[test]
    fn test_phy_31_cancelling_one_running_case_leaves_the_other_running() {
        let (queue, ids) = runnable_cases("phy31-cancel", 2);
        let (a, b) = (ids[0], ids[1]);
        let release_b = Arc::new(AtomicBool::new(false));
        let gate = Arc::clone(&release_b);
        queue.start_parallel(
            installation(),
            Arc::new(|| Box::new(StubBackend::new().with_exit_code(0)) as Box<dyn Backend + Send>),
            Arc::new(move |dir, _, _, stop: &AtomicBool| {
                let is_b = dir.ends_with("case-1");
                while !(stop.load(Ordering::SeqCst) || (is_b && gate.load(Ordering::SeqCst))) {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Ok(None)
            }),
            Arc::new(|| {}),
            SweepControl::default(),
            2,
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !queue
            .entries()
            .iter()
            .all(|e| e.state == QueueState::Running)
        {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(queue.cancel(a));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !matches!(
            queue.entries().iter().find(|e| e.id == a).unwrap().state,
            QueueState::Failed(_)
        ) {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(
            queue.entries().iter().find(|e| e.id == b).unwrap().state,
            QueueState::Running
        );
        release_b.store(true, Ordering::SeqCst);
        assert!(queue.wait_idle(std::time::Duration::from_secs(10)));
    }
}
