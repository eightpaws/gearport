//! Env-gated perf marks: `GEARPORT_PERF=1` makes [`mark`] time each
//! startup or lifecycle milestone into the tracing log and into a
//! per-process file under the temp directory, so the GUI — whose release
//! build discards stderr — can still be measured.
//!
//! With the variable unset (the default) [`mark`] is a OnceLock load and
//! a bool check: no clock, no I/O, no lock contention. [`init`] must run
//! once, first thing in `main`, before any [`mark`].

use std::ffi::OsStr;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// The environment variable that turns the marks on; only the exact
/// value `1` enables them.
pub const PERF_ENV: &str = "GEARPORT_PERF";

/// The file the marks are appended to, under the temp directory, named
/// after the process: `gearport-perf-<process>.log`.
fn log_path(process: &str) -> PathBuf {
    std::env::temp_dir().join(format!("gearport-perf-{process}.log"))
}

/// Whether a `GEARPORT_PERF` value enables the marks. Split out from
/// [`Perf::start`] so the parsing rule is unit-testable without
/// mutating the process environment.
fn env_enabled(value: Option<&OsStr>) -> bool {
    value.is_some_and(|value| value == "1")
}

/// Process-wide perf state, installed once by [`init`].
static PERF: OnceLock<Perf> = OnceLock::new();

struct Perf {
    enabled: bool,
    start: Instant,
    log: Mutex<Option<std::fs::File>>,
}

impl Perf {
    fn start(process: &str) -> Self {
        let enabled = env_enabled(std::env::var_os(PERF_ENV).as_deref());
        let log = if enabled {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(log_path(process))
                .ok()
        } else {
            None
        };
        Self {
            enabled,
            start: Instant::now(),
            log: Mutex::new(log),
        }
    }

    fn mark(&self, label: &str) {
        if !self.enabled {
            return;
        }
        let ms = self.start.elapsed().as_millis();
        tracing::info!(target: "gearport_perf", label, ms, "perf mark");
        if let Ok(mut file) = self.log.lock()
            && let Some(file) = file.as_mut()
        {
            // The file is best effort: the tracing line stands on its own.
            let _ = writeln!(file, "{label} {ms}");
            let _ = file.flush();
        }
    }
}

/// Install the process-wide perf state. Call once, first thing in
/// `main`, before any [`mark`]; a second call is ignored. `process`
/// names the log file the marks are appended to, so the GUI and the
/// agent never write over each other.
pub fn init(process: &str) {
    let _ = PERF.set(Perf::start(process));
}

/// Whether `GEARPORT_PERF` enabled the marks for this process.
#[must_use]
pub fn enabled() -> bool {
    PERF.get().is_some_and(|perf| perf.enabled)
}

/// Record the `label` milestone with the milliseconds elapsed since
/// [`init`]. A no-op unless `GEARPORT_PERF=1` was set.
pub fn mark(label: &str) {
    if let Some(perf) = PERF.get() {
        perf.mark(label);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_value_one_enables() {
        assert!(env_enabled(Some(OsStr::new("1"))));
        assert!(!env_enabled(Some(OsStr::new("0"))));
        assert!(!env_enabled(Some(OsStr::new("true"))));
        assert!(!env_enabled(Some(OsStr::new(""))));
        assert!(!env_enabled(None));
    }

    #[test]
    fn mark_writes_the_label_and_milliseconds_to_the_log() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("perf.log");
        let perf = Perf {
            enabled: true,
            start: Instant::now(),
            log: Mutex::new(Some(std::fs::File::create(&path).expect("create log"))),
        };
        std::thread::sleep(std::time::Duration::from_millis(5));
        perf.mark("first_frame");
        let text = std::fs::read_to_string(&path).expect("read log");
        let (label, ms) = text.split_once(' ').expect("label ms line");
        assert_eq!(label, "first_frame");
        let ms: u128 = ms.trim().parse().expect("ms number");
        assert!(ms >= 3, "elapsed too small: {ms}");
    }

    #[test]
    fn disabled_marks_never_touch_the_log() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("perf.log");
        let perf = Perf {
            enabled: false,
            start: Instant::now(),
            log: Mutex::new(Some(std::fs::File::create(&path).expect("create log"))),
        };
        std::thread::sleep(std::time::Duration::from_millis(1));
        perf.mark("first_frame");
        let text = std::fs::read_to_string(&path).expect("read log");
        assert!(text.is_empty(), "a disabled mark wrote: {text}");
    }
}