//! Detects whether another copy of ORION is already running, so a second launch can
//! focus the first window instead of starting a second instance (TOR-01-mT5p854).

use single_instance::SingleInstance;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

pub struct InstanceGuard {
    _lock: SingleInstance,
    /// The lock name this guard was taken under — what its listener acknowledges (`focus_ack`).
    lock_name: String,
    pub is_first: bool,
    /// Bound only when `is_first` — the port a second launch signals to ask this instance to
    /// focus and restore its window.
    listener: Option<TcpListener>,
}

/// Named per-app (not per-test) so a real second launch of the installed app is detected;
/// tests pass an explicit name so they don't collide with a developer's own running instance.
pub const DEFAULT_LOCK_NAME: &str = "orion-single-instance";

/// Issue #146: the lock name for a launch with its own app-data folder (`--app-data`): one per
/// folder, so a system check's launches never collide with the user's copy or with each other.
pub fn lock_name_for(app_data: &std::path::Path) -> Result<String, String> {
    // However the folder is spelled (relative, `.\x`, other letter case, a link), it is the same
    // folder and so the same lock: two live copies must never share one `app-state.json`. The
    // folder was made before this is called, so failing to resolve it is a real problem and is
    // reported, never hashed as given (a second spelling would then get a second lock).
    let resolved = std::fs::canonicalize(app_data).map_err(|e| {
        let name = app_data.file_name().map_or_else(
            || ui_text::tr!("single_instance.the_folder").to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        ui_text::tr!(
            "single_instance.error_the_app_data_folder_could",
            name = name,
            e = e
        )
    })?;
    let app_data = resolved.as_path();
    // FNV-1a over the folder's text: stable, and the name only has to differ between folders.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    // path-ok: hashed to a lock name, never shown
    for byte in app_data.to_string_lossy().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    Ok(format!("{DEFAULT_LOCK_NAME}-{hash:016x}"))
}

/// Where the first instance records the loopback port its listener got. The port is assigned by
/// the OS (any fixed or hashed port can already be taken — e.g. by another program's ephemeral
/// connection — and then the second launch's signal would never arrive), so a second launch
/// reads it from here. One file per lock name, so tests and the real app never collide.
pub fn port_file(lock_name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("{lock_name}.port"))
}

/// Binds the first instance's listener on an OS-assigned loopback port and records the port.
fn bind_listener(lock_name: &str) -> std::io::Result<TcpListener> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    std::fs::write(port_file(lock_name), port.to_string())?;
    Ok(listener)
}

pub fn acquire(lock_name: &str) -> InstanceGuard {
    acquire_with(lock_name, true)
}

/// INT-24: `acquire`, with the loopback listener only when `listen` is true. In locked mode
/// (Network access = No network) no socket is opened at all, so a second launch cannot hand
/// over to this window.
pub fn acquire_with(lock_name: &str, listen: bool) -> InstanceGuard {
    let lock = SingleInstance::new(lock_name).expect("failed to create single-instance lock");
    let is_first = lock.is_single();
    let listener = if is_first && listen {
        match bind_listener(lock_name) {
            Ok(listener) => Some(listener),
            Err(e) => {
                tracing::warn!(
                    "A second launch will not be able to focus this window: the focus listener \
                     could not start ({e})."
                );
                None
            }
        }
    } else {
        None
    };
    InstanceGuard {
        _lock: lock,
        lock_name: lock_name.to_string(),
        is_first,
        listener,
    }
}

/// TOR-01-mT5p854: called by a second launch (`is_first == false`) before it does anything
/// else — sends a one-line focus request (this lock's name; the listener answers with this
/// lock's acknowledgement line, issue #155) to the already-running first instance's listener, at
/// the port that instance recorded. Returns whether the signal was delivered: `false` when no
/// running instance is listening (it is still starting, or it was killed and its lock has not
/// been released yet).
pub fn signal_focus(lock_name: &str) -> bool {
    signal_focus_with(lock_name, Timings::PRODUCT)
}

/// `signal_focus` with the exchange's waits given (the product's own are `Timings::PRODUCT`).
fn signal_focus_with(lock_name: &str, timings: Timings) -> bool {
    let port = std::fs::read_to_string(port_file(lock_name))
        .ok()
        .and_then(|text| text.trim().parse::<u16>().ok());
    let Some(port) = port else {
        return false;
    };
    // A refused loopback connection takes about 2 s to fail on Windows (it retries), which
    // would use up the whole wait of `acquire_or_focus` in one try: a running instance answers
    // well within this.
    let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&address, timings.connect) else {
        return false;
    };
    // Issue #155: the recorded port may by now belong to someone else (a killed instance's port
    // is free for the OS to hand out again), so connecting proves nothing. Only this lock's
    // listener sends this lock's acknowledgement; anything else — silence, another answer,
    // another ORION instance's — is "no running instance", and the launch carries on with
    // the stale-lock path of issue #53.
    let _ = stream.set_write_timeout(Some(timings.ack));
    if stream.write_all(&focus_request(lock_name)).is_err() {
        return false;
    }
    matches!(read_line_limited(&stream, None, timings.ack), Ok(line) if line == focus_ack(lock_name))
}

/// The waits of the focus exchange. The product's are short (`PRODUCT`); a test that is about
/// how those waits relate — a silent client is dropped at the first-byte wait, a slow one at the
/// total line wait, a genuine launch is not held up by either — scales them all up
/// (`Timings::scaled`), so a loaded machine's delays are small against them and the test asserts
/// the relation, not a raw number of milliseconds (issue #175).
#[derive(Clone, Copy, Debug)]
struct Timings {
    /// How long a launch waits to connect.
    connect: std::time::Duration,
    /// How long either side waits, in total, for the other's line.
    ack: std::time::Duration,
    /// How long the listener waits for a connection's first byte.
    first_byte: std::time::Duration,
}

impl Timings {
    const PRODUCT: Timings = Timings {
        connect: std::time::Duration::from_millis(250),
        ack: ACK_WAIT,
        first_byte: FIRST_BYTE_WAIT,
    };

    #[cfg(test)]
    fn scaled(self, by: u32) -> Timings {
        Timings {
            connect: self.connect * by,
            ack: self.ack * by,
            first_byte: self.first_byte * by,
        }
    }
}

/// How many connections the listener reads at once (a genuine launch needs one).
const MAX_CONNECTIONS: usize = 8;

/// How long either side waits, in total, for the other's line of the focus exchange.
const ACK_WAIT: std::time::Duration = std::time::Duration::from_millis(500);

/// Issue #155: what a second launch sends: this lock's name, on one line.
fn focus_request(lock_name: &str) -> Vec<u8> {
    // not-ui-text: focus protocol between two ORION processes
    format!("orion focus {lock_name}\n").into_bytes()
}

/// Issue #155: what only this lock's listener answers a valid request with.
fn focus_ack(lock_name: &str) -> Vec<u8> {
    // not-ui-text: focus protocol between two ORION processes
    format!("orion focused {lock_name}\n").into_bytes()
}

/// The longest line of the focus exchange: a lock name's request or acknowledgement fits in it.
const MAX_LINE: usize = 256;

/// How long the listener waits for a connection's first byte. A genuine second launch writes
/// its request the moment it connects, so a connection with nothing sent after this is not one;
/// short, so that a client holding connections open cannot keep the listener's slots.
const FIRST_BYTE_WAIT: std::time::Duration = std::time::Duration::from_millis(150);

/// Why a line did not arrive (named in the log).
#[derive(Debug, PartialEq, Eq)]
enum LineProblem {
    /// Nothing was sent within the first-byte wait.
    NoFirstByte,
    /// The line did not end within `ACK_WAIT` in total.
    TimedOut,
    /// More than `MAX_LINE` bytes without a newline.
    TooLong,
    /// The other side closed or the read failed first.
    Closed,
}

/// One line (with its newline) from `stream`. All of it must arrive within `ACK_WAIT` of this
/// call — one total deadline (issue #163: a per-read timeout let a client that sent a byte every
/// few hundred ms hold the reader for minutes) — and, with `first_byte_wait`, its first byte
/// within that shorter wait. Longer than `MAX_LINE`, or a connection that ends first, is an error.
fn read_line_limited(
    stream: &TcpStream,
    first_byte_wait: Option<std::time::Duration>,
    total_wait: std::time::Duration,
) -> Result<Vec<u8>, LineProblem> {
    let deadline = std::time::Instant::now() + total_wait;
    let mut line = Vec::new();
    let mut reader = stream;
    let mut byte = [0u8; 1];
    while line.len() < MAX_LINE {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        let (wait, on_timeout) = match first_byte_wait {
            Some(first) if line.is_empty() => (first.min(remaining), LineProblem::NoFirstByte),
            _ => (remaining, LineProblem::TimedOut),
        };
        if wait.is_zero() {
            return Err(on_timeout);
        }
        stream
            .set_read_timeout(Some(wait))
            .map_err(|_| LineProblem::Closed)?;
        match reader.read(&mut byte) {
            Ok(1) => {
                line.push(byte[0]);
                if byte[0] == b'\n' {
                    return Ok(line);
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return Err(on_timeout)
            }
            _ => return Err(LineProblem::Closed),
        }
    }
    Err(LineProblem::TooLong)
}

/// One kind of focus-listener problem: when it was last logged, and how many repeats were
/// suppressed since (#178 review: a suppressed flood is still counted, never hidden).
struct LogLimit {
    last: std::sync::atomic::AtomicU64,
    suppressed: std::sync::atomic::AtomicU64,
}

impl LogLimit {
    const fn new() -> Self {
        Self {
            last: std::sync::atomic::AtomicU64::new(0),
            suppressed: std::sync::atomic::AtomicU64::new(0),
        }
    }
}

/// Logs `message` as a warning at most once every `LOG_INTERVAL` for one kind of problem, so a
/// flood of bad connections cannot flood the log. Repeats inside the interval are counted, and
/// the next line logged says how many were suppressed. Returns the line logged, if any.
fn warn_limited(limit: &LogLimit, message: &str) -> Option<String> {
    use std::sync::atomic::Ordering;
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let now = START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64
        + 1;
    let previous = limit.last.load(Ordering::Relaxed);
    if (previous == 0 || now.saturating_sub(previous) >= LOG_INTERVAL.as_millis() as u64)
        && limit
            .last
            .compare_exchange(previous, now, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
    {
        let suppressed = limit.suppressed.swap(0, Ordering::Relaxed);
        let line = if suppressed == 0 {
            message.to_string()
        } else {
            ui_text::tr!(
                "single_instance.more_like_this_in_the_last",
                message = message,
                suppressed = suppressed
            )
        };
        tracing::warn!("{line}");
        Some(line)
    } else {
        limit.suppressed.fetch_add(1, Ordering::Relaxed);
        None
    }
}

/// The least time between two log lines of one kind from the focus listener.
const LOG_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);

static LOG_OVER_CAP: LogLimit = LogLimit::new();
static LOG_BAD_CONNECTION: LogLimit = LogLimit::new();
static LOG_INVALID_LINE: LogLimit = LogLimit::new();
static LOG_ACCEPT: LogLimit = LogLimit::new();
static LOG_SPAWN: LogLimit = LogLimit::new();
static LOG_POISON: LogLimit = LogLimit::new();

/// Frees one of the listener's connection slots when dropped — also when the handler panics or
/// its thread could not be started.
struct SlotGuard(std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl Drop for SlotGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// What a launch should do, decided by `acquire_or_focus`.
pub enum Launch {
    /// No other instance holds the lock: this launch shows the window.
    First(InstanceGuard),
    /// A running instance took the focus signal: this launch exits.
    Focused,
    /// Another instance holds the lock but never answered within the wait.
    Unresponsive,
    /// INT-24: another instance holds the lock and locked mode forbids the socket a hand-over
    /// needs: this launch exits and says to switch to the running window.
    RunningLocked,
}

/// How long a second launch waits for a running instance to answer (or for a killed one to
/// release its lock) before it reports it — within TOR-01-mT5p854's 2 seconds.
pub const FOCUS_WAIT: std::time::Duration = std::time::Duration::from_millis(1500);

/// TOR-01-mT5p854 / issue #53: takes the lock, or signals the instance that holds it. A holder
/// that does not answer is usually one that was just killed (Windows releases its lock a moment
/// after the process dies) or one still starting, so the lock and the signal are both retried
/// until `wait` runs out — never a silent exit while the lock is only briefly held.
pub fn acquire_or_focus(lock_name: &str, wait: std::time::Duration) -> Launch {
    acquire_or_focus_with(lock_name, wait, true)
}

/// `acquire_or_focus` with locked mode: when `network` is false no socket is opened or
/// connected to, and a second launch ends with `Launch::RunningLocked`.
pub fn acquire_or_focus_with(lock_name: &str, wait: std::time::Duration, network: bool) -> Launch {
    if !network {
        let guard = acquire_with(lock_name, false);
        return if guard.is_first {
            Launch::First(guard)
        } else {
            Launch::RunningLocked
        };
    }
    let deadline = std::time::Instant::now() + wait;
    loop {
        let guard = acquire(lock_name);
        if guard.is_first {
            return Launch::First(guard);
        }
        // This handle on the lock must go before the next try, or it keeps the lock alive.
        drop(guard);
        if signal_focus(lock_name) {
            return Launch::Focused;
        }
        if std::time::Instant::now() >= deadline {
            return Launch::Unresponsive;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// TOR-01-mT5p854: spawns a background thread that blocks on the first instance's listener and
/// calls `on_signal` for every connection a second launch makes. A no-op if this instance is
/// not the first (no listener was bound).
pub fn spawn_focus_listener(guard: &mut InstanceGuard, on_signal: impl Fn() + Send + 'static) {
    spawn_focus_listener_with(guard, Timings::PRODUCT, on_signal);
}

/// `spawn_focus_listener` with the exchange's waits given.
fn spawn_focus_listener_with(
    guard: &mut InstanceGuard,
    timings: Timings,
    on_signal: impl Fn() + Send + 'static,
) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    let Some(listener) = guard.listener.take() else {
        return;
    };
    let lock_name = guard.lock_name.clone();
    let on_signal = Arc::new(Mutex::new(on_signal));
    let in_flight = Arc::new(AtomicUsize::new(0));
    let accept_loop = move || {
        let mut accept_errors = 0u32;
        loop {
            let mut stream = match listener.accept() {
                Ok((stream, _)) => {
                    accept_errors = 0;
                    stream
                }
                Err(e) => {
                    // Back off on repeated errors instead of spinning on a broken listener.
                    accept_errors = accept_errors.saturating_add(1);
                    warn_limited(
                        &LOG_ACCEPT,
                        &ui_text::tr!("single_instance.the_focus_listener_could_not_accept", e = e),
                    );
                    let backoff_ms = (10u64 << accept_errors.min(7)).min(1000);
                    std::thread::sleep(std::time::Duration::from_millis(backoff_ms));
                    continue;
                }
            };
            // Issue #163: each connection is read on its own thread, so a slow or silent local
            // client cannot delay a genuine launch's request; at most `MAX_CONNECTIONS` are read
            // at once and the rest are closed unanswered (and logged).
            if in_flight.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                in_flight.fetch_sub(1, Ordering::SeqCst);
                warn_limited(
                    &LOG_OVER_CAP,
                    ui_text::tr!("single_instance.the_focus_listener_closed_a_connection"),
                );
                continue;
            }
            let slot = SlotGuard(Arc::clone(&in_flight));
            let lock_name = lock_name.clone();
            let on_signal = Arc::clone(&on_signal);
            let handler = move || {
                let _slot = slot;
                // Issue #155: only a request for this lock is answered and acted on — another
                // program that connects to the port gets neither an acknowledgement nor a
                // focused window. Every wait has a deadline.
                let _ = stream.set_write_timeout(Some(timings.ack));
                match read_line_limited(&stream, Some(timings.first_byte), timings.ack) {
                    Ok(line) if line == focus_request(&lock_name) => {
                        if stream.write_all(&focus_ack(&lock_name)).is_ok() {
                            let on_signal = on_signal.lock().unwrap_or_else(|poisoned| {
                                warn_limited(
                                    &LOG_POISON,
                                    ui_text::tr!(
                                        "single_instance.a_focus_callback_panicked_earlier_the"
                                    ),
                                );
                                poisoned.into_inner()
                            });
                            on_signal();
                        } else {
                            warn_limited(
                                &LOG_BAD_CONNECTION,
                                ui_text::tr!(
                                    "single_instance.the_focus_listener_could_not_acknowledge"
                                ),
                            );
                        }
                    }
                    Ok(_) => {
                        warn_limited(
                            &LOG_INVALID_LINE,
                            ui_text::tr!(
                                "single_instance.the_focus_listener_closed_a_connection_2"
                            ),
                        );
                    }
                    Err(problem) => {
                        warn_limited(
                            &LOG_BAD_CONNECTION,
                            &ui_text::tr!(
                                "single_instance.the_focus_listener_closed_a_connection_3",
                                problem = format!("{:?}", problem)
                            ),
                        );
                    }
                }
            };
            // `thread::spawn` panics when no thread can be made; here the connection is dropped
            // (its slot is freed with the closure) and the problem logged.
            if let Err(e) = std::thread::Builder::new()
                .name("focus-connection".to_string())
                .spawn(handler)
            {
                warn_limited(
                    &LOG_SPAWN,
                    &ui_text::tr!("single_instance.the_focus_listener_could_not_start", e = e),
                );
            }
        }
    };
    if let Err(e) = std::thread::Builder::new()
        .name("focus-listener".to_string())
        .spawn(accept_loop)
    {
        tracing::error!(
            "A second launch will not be able to focus this window: the focus listener thread \
             could not start ({e})."
        );
    }
}

/// TOR-01-mT5p854 (full behavior, exit-before-GUI half): whether a launch should show a
/// window at all. A second launch (`is_first == false`) must exit without ever creating one.
pub fn should_show_window(is_first: bool) -> bool {
    is_first
}

#[cfg(test)]
mod tests {
    use super::*;

    /// INT-24: in locked mode the first launch opens no listener and writes no port file, and a
    /// second launch connects to nothing: it ends with `RunningLocked`.
    #[test]
    fn test_int_24_locked_launch_opens_no_socket() {
        let name = format!("orion-int24-lock-{}", std::process::id());
        let _ = std::fs::remove_file(port_file(&name));
        let first = acquire_with(&name, false);
        assert!(first.is_first);
        assert!(first.listener.is_none(), "no listener in locked mode");
        assert!(!port_file(&name).exists(), "no port recorded");
        let second = acquire_or_focus_with(&name, std::time::Duration::from_millis(200), false);
        assert!(matches!(second, Launch::RunningLocked));
        drop(first);
        let again = acquire_or_focus_with(&name, std::time::Duration::from_millis(200), false);
        assert!(matches!(again, Launch::First(_)));
    }

    /// #192 review: the tests run on `Timings::PRODUCT` scaled, so the shipped values themselves
    /// are pinned here — a change to any of them (or to their order) must be deliberate.
    #[test]
    fn test_issue_163_the_shipped_listener_timings_are_pinned() {
        let p = Timings::PRODUCT;
        assert_eq!(p.connect, std::time::Duration::from_millis(250));
        assert_eq!(p.ack, std::time::Duration::from_millis(500));
        assert_eq!(p.first_byte, std::time::Duration::from_millis(150));
        assert!(
            p.first_byte < p.ack,
            "a silent client is dropped before the line wait ends"
        );
        assert_eq!(MAX_CONNECTIONS, 8);
    }

    /// Issue #146 review: a folder that cannot be resolved is reported (its name and the cause),
    /// never hashed as given. Here the folder does not exist; the real launch makes it first, so
    /// this is what a folder removed in between would give.
    #[test]
    fn test_issue_146_an_unresolvable_folder_is_an_error_naming_it() {
        let missing = std::env::temp_dir()
            .join(format!("orion-no-such-folder-{}", std::process::id()))
            .join("missing-data");
        let message = lock_name_for(&missing).unwrap_err();
        assert!(
            message
                .starts_with("Error: the --app-data folder 'missing-data' could not be resolved ("),
            "{message}"
        );
        assert!(message.contains("then run again."), "{message}");
        assert!(
            !message.contains("orion-no-such-folder"),
            "the folder's name only, never its path: {message}"
        );
    }

    /// Issue #146 review: two spellings of one folder (a `..` detour, another letter case, a
    /// trailing separator) are one lock, so two live copies never share an `app-state.json`; a
    /// different folder is a different lock.
    #[test]
    fn test_issue_146_lock_name_is_the_same_for_every_spelling_of_a_folder() {
        let root = std::env::temp_dir().join(format!("orion-lock-name-{}", std::process::id()));
        let folder = root.join("Data");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::create_dir_all(root.join("detour")).unwrap();
        let plain = lock_name_for(&folder).unwrap();
        let detour = lock_name_for(&root.join("detour").join("..").join("Data")).unwrap();
        assert_eq!(plain, detour, "a `..` detour is the same folder");
        let trailing = lock_name_for(&folder.join("")).unwrap();
        assert_eq!(plain, trailing, "a trailing separator is the same folder");
        if cfg!(windows) {
            let upper = std::path::PathBuf::from(folder.to_string_lossy().to_uppercase());
            assert_eq!(
                plain,
                lock_name_for(&upper).unwrap(),
                "letter case is the same folder"
            );
        }
        let other = root.join("Other");
        std::fs::create_dir_all(&other).unwrap();
        assert_ne!(
            plain,
            lock_name_for(&other).unwrap(),
            "another folder is another lock"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// TOR-01-mT5p854 (mechanism half): a second attempt to acquire the same named lock while
    /// the first guard is still alive observes that it is not the first instance.
    #[test]
    fn test_second_acquire_is_not_first() {
        let lock_name = format!("orion-test-{}", std::process::id());
        let first = acquire(&lock_name);
        assert!(
            first.is_first,
            "first acquire should report is_first = true"
        );

        let second = acquire(&lock_name);
        assert!(
            !second.is_first,
            "second acquire should report is_first = false"
        );
    }

    /// TOR-01-mT5p854 (full behavior): a second instance's focus signal is actually received
    /// by the first instance's listener thread — proves the real IPC mechanism `gui.rs` wires
    /// up, not just the lock-acquisition half.
    #[test]
    fn test_second_instance_signal_focuses_first() {
        let lock_name = format!("orion-test-signal-{}", std::process::id());
        let mut first = acquire(&lock_name);
        assert!(first.is_first);
        // The listener must really be up (it was silently missing when a hashed fixed port
        // happened to be taken — CI flake and a real focus failure).
        assert!(first.listener.is_some(), "the focus listener must start");

        let (tx, rx) = std::sync::mpsc::channel();
        spawn_focus_listener(&mut first, move || {
            let _ = tx.send(());
        });

        // Give the listener thread a moment to start accepting.
        std::thread::sleep(std::time::Duration::from_millis(50));

        let second = acquire(&lock_name);
        assert!(!second.is_first);
        signal_focus(&lock_name);

        rx.recv_timeout(std::time::Duration::from_secs(2))
            .expect("the first instance should receive the second instance's focus signal");
    }

    /// Issue #53 — Given an instance that holds the lock but no longer answers (killed: its
    /// listener is gone and Windows has not released its lock yet), When the app is launched
    /// again and the lock is released 300 ms later, Then the launch becomes the first instance
    /// instead of exiting silently.
    #[test]
    fn test_launch_waits_out_a_killed_instance_and_starts() {
        let lock_name = format!("orion-test-killed-{}", std::process::id());
        let mut dead = acquire(&lock_name);
        assert!(dead.is_first);
        drop(dead.listener.take()); // it no longer answers
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            drop(dead);
        });
        let started = std::time::Instant::now();
        let launch = acquire_or_focus(&lock_name, FOCUS_WAIT);
        releaser.join().unwrap();
        assert!(
            matches!(launch, Launch::First(ref g) if g.is_first),
            "the launch starts once the lock is free: {}",
            match launch {
                Launch::First(_) => "first",
                Launch::Focused => "focused",
                Launch::Unresponsive => "unresponsive",
                Launch::RunningLocked => "running locked",
            }
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }

    /// Issue #53 — a holder that never answers and never lets go is reported as unresponsive
    /// once the wait runs out (the launch then names the problem and the fix).
    #[test]
    fn test_launch_reports_a_holder_that_never_answers() {
        let lock_name = format!("orion-test-stuck-{}", std::process::id());
        let mut stuck = acquire(&lock_name);
        drop(stuck.listener.take());
        let launch = acquire_or_focus(&lock_name, std::time::Duration::from_millis(300));
        assert!(matches!(launch, Launch::Unresponsive));
        drop(stuck);
    }

    /// TOR-01-mT5p854 — a running instance that answers is focused, and the launch exits.
    #[test]
    fn test_launch_focuses_a_running_instance() {
        let lock_name = format!("orion-test-running-{}", std::process::id());
        let mut first = acquire(&lock_name);
        let (tx, rx) = std::sync::mpsc::channel();
        spawn_focus_listener(&mut first, move || {
            let _ = tx.send(());
        });
        let launch = acquire_or_focus(&lock_name, FOCUS_WAIT);
        assert!(matches!(launch, Launch::Focused));
        rx.recv_timeout(std::time::Duration::from_secs(2))
            .expect("the running instance got the focus signal");
    }

    /// Issue #175: how long a test waits for something that must happen. Far above any loaded
    /// machine's delay, and never what the test measures.
    const GENEROUS: std::time::Duration = std::time::Duration::from_secs(60);

    /// Polls `condition` until it holds or `GENEROUS` has passed.
    fn wait_until(mut condition: impl FnMut() -> bool) -> bool {
        let started = std::time::Instant::now();
        while started.elapsed() < GENEROUS {
            if condition() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    }

    /// A listener that is not this app's: it accepts every connection and reads what it is
    /// sent, but never sends the acknowledgement. Returns its port and a flag set once anything
    /// has connected.
    fn decoy_listener() -> (u16, std::sync::Arc<std::sync::atomic::AtomicBool>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let connected = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = std::sync::Arc::clone(&connected);
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                seen.store(true, std::sync::atomic::Ordering::SeqCst);
                let mut buf = [0u8; 256];
                let _ = stream.read(&mut buf);
            }
        });
        (port, connected)
    }

    /// Issue #155 — Given the port a killed instance recorded now belongs to some other
    /// listener (the OS hands freed ports out again), When a second launch signals focus, Then
    /// the stranger's silence is not "focused": `signal_focus` is false. The same for a stranger
    /// that answers with something other than this lock's acknowledgement, and for another
    /// ORION instance (a different lock name) — whose window is not focused either.
    #[test]
    fn test_issue_155_a_stranger_on_the_recorded_port_is_not_the_instance() {
        let lock_name = format!("orion-test-stranger-{}", std::process::id());

        // 1. A listener that never answers.
        let (port, connected) = decoy_listener();
        std::fs::write(port_file(&lock_name), port.to_string()).unwrap();
        assert!(
            !signal_focus(&lock_name),
            "silence is not an acknowledgement"
        );
        // The decoy thread notes the connection when it gets to it: wait for that, not for a
        // fixed moment (issue #175).
        assert!(
            wait_until(|| connected.load(std::sync::atomic::Ordering::SeqCst)),
            "the stranger was connected to"
        );

        // 2. A listener that answers with the wrong acknowledgement.
        let wrong = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        std::fs::write(
            port_file(&lock_name),
            wrong.local_addr().unwrap().port().to_string(),
        )
        .unwrap();
        std::thread::spawn(move || {
            for mut stream in wrong.incoming().flatten() {
                let mut buf = [0u8; 256];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(b"1");
            }
        });
        assert!(!signal_focus(&lock_name), "an old-style one-byte answer");

        // 3. Another ORION instance, under another lock name: it must not be focused.
        let other_name = format!("orion-test-other-{}", std::process::id());
        let mut other = acquire(&other_name);
        let (tx, rx) = std::sync::mpsc::channel();
        spawn_focus_listener(&mut other, move || {
            let _ = tx.send(());
        });
        std::fs::copy(port_file(&other_name), port_file(&lock_name)).unwrap();
        assert!(!signal_focus(&lock_name), "not this lock's instance");
        // Issue #175: "it was not asked to focus" says something only once the other instance has
        // demonstrably handled the stranger's request. Send it by hand and read until the
        // instance closes the connection: it does that when it is done with it, after the point
        // where it would have asked the window to focus, and without an acknowledgement.
        let other_port: u16 = std::fs::read_to_string(port_file(&other_name))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let mut stranger = TcpStream::connect(("127.0.0.1", other_port)).unwrap();
        stranger.write_all(&focus_request(&lock_name)).unwrap();
        stranger.set_read_timeout(Some(GENEROUS)).unwrap();
        let mut reply = [0u8; 16];
        assert!(
            matches!(stranger.read(&mut reply), Ok(0)),
            "the other instance finished with the request without answering it"
        );
        assert!(
            rx.try_recv().is_err(),
            "the other instance's window was not asked to focus"
        );
        // Its own launch still focuses it. Issue #175: `signal_focus` itself answers within
        // fixed waits (a quarter second to connect, half a second for the acknowledgement), so
        // on a loaded machine one try can lose to a delayed listener thread. What this asserts
        // is that the right instance acknowledges and is focused, so it tries until it does.
        assert!(
            wait_until(|| signal_focus(&other_name)),
            "the right instance acknowledges"
        );
        rx.recv_timeout(GENEROUS)
            .expect("the right instance is focused");
    }

    /// Issue #155 — the flake this fixes, deterministically: the killed instance's recorded
    /// port is now a stranger's, and its lock is released 300 ms later. The launch waits it out
    /// and starts (the issue #53 path); it never reports "focused" and exits.
    #[test]
    fn test_issue_155_launch_does_not_exit_on_a_stale_port_file() {
        let lock_name = format!("orion-test-stale-port-{}", std::process::id());
        let mut dead = acquire(&lock_name);
        assert!(dead.is_first);
        drop(dead.listener.take());
        let (port, connected) = decoy_listener();
        std::fs::write(port_file(&lock_name), port.to_string()).unwrap();
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            drop(dead);
        });
        let launch = acquire_or_focus(&lock_name, FOCUS_WAIT);
        releaser.join().unwrap();
        assert!(
            matches!(launch, Launch::First(ref guard) if guard.is_first),
            "the launch starts once the lock is free"
        );
        assert!(
            connected.load(std::sync::atomic::Ordering::SeqCst),
            "the stranger was tried"
        );
    }

    /// A running instance with a real listener, and the channel its focus requests arrive on.
    fn running_instance(
        label: &str,
    ) -> (String, InstanceGuard, std::sync::mpsc::Receiver<()>, u16) {
        running_instance_with(label, Timings::PRODUCT)
    }

    /// `running_instance`, its listener using `timings`.
    fn running_instance_with(
        label: &str,
        timings: Timings,
    ) -> (String, InstanceGuard, std::sync::mpsc::Receiver<()>, u16) {
        let lock_name = format!("orion-test-{label}-{}", std::process::id());
        let mut first = acquire(&lock_name);
        assert!(first.is_first);
        let port = first
            .listener
            .as_ref()
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let (tx, rx) = std::sync::mpsc::channel();
        spawn_focus_listener_with(&mut first, timings, move || {
            let _ = tx.send(());
        });
        (lock_name, first, rx, port)
    }

    /// Issue #175: the waits the #163 tests use, the product's scaled up so that a loaded
    /// machine's delay is small against every one of them: first byte 3 s, a whole line 10 s,
    /// connect 5 s. The tests assert how these relate, not how many milliseconds anything took.
    fn scaled_timings() -> Timings {
        Timings::PRODUCT.scaled(20)
    }

    /// Issue #163 — Given a local client that connected and then went silent, When a genuine
    /// second launch asks for focus, Then it is acknowledged within the first-byte wait (the
    /// silent clients do not hold the listener: served one after another, four of them would hold
    /// it for four whole line waits), and each silent client is dropped at the first-byte wait,
    /// not the whole line wait. The waits are the product's, scaled (issue #175).
    #[test]
    fn test_issue_163_a_silent_client_does_not_delay_a_focus_request() {
        let timings = scaled_timings();
        let (lock_name, _first, rx, port) = running_instance_with("silent", timings);
        let mut silents: Vec<TcpStream> = (0..4)
            .map(|_| TcpStream::connect(("127.0.0.1", port)).unwrap())
            .collect();
        let mut silent = silents.pop().unwrap();
        let started = std::time::Instant::now();
        assert!(
            signal_focus_with(&lock_name, timings),
            "the genuine launch is focused"
        );
        assert!(
            started.elapsed() < timings.first_byte,
            "focus took {:?} behind a silent client (first-byte wait {:?})",
            started.elapsed(),
            timings.first_byte
        );
        rx.recv_timeout(timings.ack)
            .expect("the window was asked to focus");
        // The silent connection is closed by the listener, at the first-byte wait.
        silent.set_read_timeout(Some(timings.ack * 3)).unwrap();
        let mut buf = [0u8; 8];
        assert!(
            matches!(silent.read(&mut buf), Ok(0) | Err(_)),
            "closed without an acknowledgement"
        );
        assert!(
            started.elapsed() < timings.ack,
            "the silent connection was held for {:?}: until the line wait ({:?}), not the \
             first-byte wait ({:?})",
            started.elapsed(),
            timings.ack,
            timings.first_byte
        );
    }

    /// Issue #163 — Given a client that sends a byte at a steady pace (each read arrives in
    /// time, the line never ends), Then the listener gives up at one total line wait (not one per
    /// read: that held it as long as the client kept going), and a genuine launch meanwhile is
    /// focused within the first-byte wait. The waits are the product's, scaled (issue #175).
    #[test]
    fn test_issue_163_a_dripping_client_is_cut_off_at_one_total_deadline() {
        let timings = scaled_timings();
        let (lock_name, _first, rx, port) = running_instance_with("drip", timings);
        let mut drip = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let started = std::time::Instant::now();
        // A byte every sixth of the first-byte wait (each read is in time), for three line waits.
        let pace = timings.first_byte / 6;
        let plan = timings.ack * 3;
        let dripper = std::thread::spawn(move || {
            while started.elapsed() < plan {
                if drip.write_all(b"s").is_err() {
                    return started.elapsed();
                }
                std::thread::sleep(pace);
            }
            started.elapsed()
        });
        std::thread::sleep(pace);
        let before = std::time::Instant::now();
        assert!(signal_focus_with(&lock_name, timings));
        assert!(
            before.elapsed() < timings.first_byte,
            "focus took {:?} behind a dripping client",
            before.elapsed()
        );
        rx.recv_timeout(timings.ack)
            .expect("the window was asked to focus");
        // The dripper's writes start failing soon after the line wait (the listener closed it),
        // long before its plan of three line waits ends.
        let ended = dripper.join().unwrap();
        assert!(
            ended < timings.ack * 2,
            "the dripping client was held for {ended:?} (line wait {:?})",
            timings.ack
        );
    }

    /// Issue #163 review — more connections than the cap (8), all silent: the cap holds (the
    /// extras are closed unanswered), the silent ones are dropped at the first-byte wait rather
    /// than holding their slots for the whole line wait, and a genuine launch — which retries as
    /// `acquire_or_focus` does — is focused before a line wait has passed. The waits are the
    /// product's, scaled (issue #175).
    #[test]
    fn test_issue_163_more_silent_connections_than_the_cap_do_not_starve_a_launch() {
        let timings = scaled_timings();
        let (lock_name, _first, rx, port) = running_instance_with("cap", timings);
        let started = std::time::Instant::now();
        let mut silents: Vec<TcpStream> = (0..12)
            .map(|_| TcpStream::connect(("127.0.0.1", port)).unwrap())
            .collect();
        let mut focused = false;
        while started.elapsed() < timings.ack {
            if signal_focus_with(&lock_name, timings) {
                focused = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(
            focused,
            "no focus within a line wait ({:?}) with 12 silent connections open",
            timings.ack
        );
        rx.recv_timeout(timings.ack)
            .expect("the window was asked to focus");
        // Every silent connection is closed without an acknowledgement, at the first-byte wait,
        // not the line wait.
        for silent in &mut silents {
            silent.set_read_timeout(Some(timings.ack * 3)).unwrap();
            let mut buf = [0u8; 8];
            assert!(matches!(silent.read(&mut buf), Ok(0) | Err(_)));
        }
        assert!(
            started.elapsed() < timings.ack,
            "the silent connections were held for {:?} (line wait {:?}, first-byte wait {:?})",
            started.elapsed(),
            timings.ack,
            timings.first_byte
        );
    }

    /// Issue #163 review — the log limiter lets a first problem through, then suppresses
    /// repeats until its interval has passed.
    #[test]
    fn test_issue_163_warn_limited_logs_once_per_interval() {
        let limit = LogLimit::new();
        assert_eq!(warn_limited(&limit, "first").as_deref(), Some("first"));
        assert_eq!(warn_limited(&limit, "second, suppressed"), None);
        assert_eq!(warn_limited(&limit, "third, suppressed"), None);
    }

    /// #178 review — suppressed repeats are counted, and the next line logged for that kind says
    /// how many were not logged, so a flood never disappears from the log.
    #[test]
    fn test_issue_163_suppressed_warnings_are_counted_in_the_next_line() {
        use std::sync::atomic::Ordering;
        let limit = LogLimit::new();
        assert!(warn_limited(&limit, "first").is_some());
        assert!(warn_limited(&limit, "again").is_none());
        assert!(warn_limited(&limit, "again").is_none());
        assert_eq!(limit.suppressed.load(Ordering::Relaxed), 2);
        // The interval has passed (a fresh window, as `previous == 0` means).
        limit.last.store(0, Ordering::Relaxed);
        let line = warn_limited(&limit, "later").expect("logged after the interval");
        assert!(line.contains("2 more like this"), "{line}");
        assert_eq!(limit.suppressed.load(Ordering::Relaxed), 0);
    }

    /// Issue #163 review — a connection slot is freed when its handler is dropped, panicking or
    /// not.
    #[test]
    fn test_issue_163_a_slot_is_freed_by_its_guard_even_on_panic() {
        let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(1));
        let slot = SlotGuard(std::sync::Arc::clone(&count));
        let result = std::thread::spawn(move || {
            let _slot = slot;
            panic!("handler panicked");
        })
        .join();
        assert!(result.is_err());
        assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    /// Issue #163 — a line longer than the 256-byte limit is refused (no acknowledgement, no
    /// focus), and the listener still serves a genuine launch right after.
    #[test]
    fn test_issue_163_an_overlong_line_is_refused_and_the_listener_carries_on() {
        let (lock_name, _first, rx, port) = running_instance("long");
        let mut long = TcpStream::connect(("127.0.0.1", port)).unwrap();
        // #192 review: no wall-clock guesses. Read until the listener closes the connection —
        // that is the moment it has handled the line — then check nothing was focused.
        long.set_read_timeout(Some(GENEROUS)).unwrap();
        let mut line = vec![b'a'; 300];
        line.push(b'\n');
        long.write_all(&line).unwrap();
        let mut answer = Vec::new();
        // Closing with unread bytes is a reset on Windows: either way the listener is done.
        match long.read_to_end(&mut answer) {
            Ok(_) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted
                ) => {}
            Err(e) => panic!("the listener did not close the connection after the line: {e}"),
        }
        assert!(answer.is_empty(), "no acknowledgement for a long line");
        assert!(
            rx.try_recv().is_err(),
            "a long line does not focus the window"
        );
        assert!(
            wait_until(|| signal_focus(&lock_name)),
            "a genuine launch is still acknowledged"
        );
        rx.recv_timeout(GENEROUS)
            .expect("a genuine launch still focuses");
    }

    #[test]
    fn test_should_show_window() {
        assert!(should_show_window(true));
        assert!(!should_show_window(false));
    }
}
