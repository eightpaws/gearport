//! Live configuration, persistence, and rollback state.

use std::{
    ops::Deref,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError, Receiver, Sender},
        Mutex, MutexGuard, PoisonError,
    },
    thread::{Builder, JoinHandle},
    time::Duration,
};

use openlogi_core::config::{Config, ConfigFile, ConfigRevision};
use tracing::warn;

/// How long a [`Saver::push_wait`] call waits for the writer before handing
/// the save to the background. Saves normally finish in well under a frame;
/// anything slower than this keeps running on the writer thread instead of
/// stalling the UI thread, and later saves coalesce into it.
const PUSH_WAIT: Duration = Duration::from_millis(100);

/// Where [`super::AppState`] may persist configuration mutations.
///
/// Runtime state uses [`Self::UserFile`]. Tests opt into
/// [`Self::MemoryOnly`] so realistic device fixtures can never modify the
/// developer's actual `config.toml`.
#[derive(Debug, Clone)]
pub enum ConfigPersistence {
    /// Persist through the tracked user file, preserving comments and refusing
    /// to overwrite edits made after startup.
    UserFile(ConfigFile),
    /// A load error made the config unsafe to write for this process lifetime.
    ReadOnly(String),
    /// Keep changes in the in-memory [`Config`] only.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "test-only persistence boundary")
    )]
    MemoryOnly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ConfigIssue {
    Persistence(String),
    Reload(String),
}

impl ConfigIssue {
    fn message(&self) -> &str {
        match self {
            Self::Persistence(message) | Self::Reload(message) => message,
        }
    }
}

/// One save handed to the [`Saver`]: the config to write and the channel its
/// outcome travels back on.
struct Pending {
    config: Arc<Config>,
    what: String,
    outcome: Sender<SaveOutcome>,
}

/// The result of one writer save: the revision it wrote, or the failure.
type SaveOutcome = Result<ConfigRevision, String>;

/// What [`Saver::push_wait`] returned to its caller.
#[derive(Debug)]
enum PushWait {
    /// The writer finished the save; the outcome carries its revision or the
    /// failure that restores the last persisted config.
    Written(SaveOutcome),
    /// The writer is busy, so the save continues in the background; a newer
    /// push coalesces into it.
    Queued,
    /// A newer push replaced this one before the writer took it: the newer
    /// snapshot carries these changes, so this save is not lost.
    Superseded,
    /// The writer thread exited without answering, so the caller must save
    /// inline to avoid losing the change.
    WriterGone,
}

/// Instructions to the writer thread beyond plain saves.
enum Control {
    /// Install a reloaded file as the writer's handle.
    Replace(ConfigFile),
    /// Answer once the writer is idle again, so callers can observe a settled
    /// file.
    Barrier(Sender<()>),
}

/// A wake the writer loop consumes; see [`Wake`].
enum Wake {
    /// A [`Pending`] save is queued for the latest snapshot.
    Save,
    /// A [`Control`] message for the writer.
    Control(Control),
    /// A liveness probe: the writer answers nothing, but a live writer keeps
    /// the channel open.
    Ping,
    /// Flush the queued save, then exit.
    Shutdown,
}

/// State shared between [`ConfigState`] and its writer thread.
struct SaverState {
    /// The latest save requested, latest-wins: a newer request drops the
    /// older one before the writer takes it.
    pending: Mutex<Option<Pending>>,
    /// Whether the writer is inside a save right now.
    busy: AtomicBool,
    /// The revision of the file as of the last completed save.
    revision: Mutex<ConfigRevision>,
    /// The latest asynchronous save failure, picked up by the UI thread so it
    /// can surface like a synchronous one.
    failure: Mutex<Option<(String, String)>>,
    /// A test-only delay applied inside every save, so tests can overlap a
    /// save with the pushes that follow it.
    #[cfg(test)]
    delay: Option<Duration>,
}

impl SaverState {
    /// Take the queued save, if any. Dropping an older [`Pending`] drops its
    /// outcome channel, which is how a coalesced push tells its waiter it was
    /// superseded.
    fn take_pending(&self) -> Option<Pending> {
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    fn is_busy(&self) -> bool {
        self.busy.load(Ordering::Relaxed)
    }

    fn take_failure(&self) -> Option<(String, String)> {
        self.failure
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

/// The background writer thread: it owns the [`ConfigFile`] handle and
/// performs every `config.toml` save, so renders, backups, and atomic writes
/// never run on the caller's thread.
struct Saver {
    wake_tx: Sender<Wake>,
    state: Arc<SaverState>,
    join: Option<JoinHandle<()>>,
}

impl Saver {
    /// Spawn the writer thread. `None` means the thread could not start, and
    /// [`ConfigState`] saves inline instead.
    fn spawn(shared: Arc<Mutex<ConfigFile>>, state: Arc<SaverState>) -> Option<Self> {
        let (wake_tx, wake_rx) = mpsc::channel();
        let state_for_thread = state.clone();
        let join = Builder::new()
            .name("config-saver".to_string())
            .spawn(move || writer_loop(&shared, &state_for_thread, &wake_rx))
            .ok()?;
        Some(Self {
            wake_tx,
            state,
            join: Some(join),
        })
    }

    /// Queue `config` for the writer and report what happened to it.
    fn push_wait(&self, config: &Config, what: &str) -> PushWait {
        let outcome_rx = {
            let (outcome_tx, outcome_rx) = mpsc::channel();
            let pending = Pending {
                config: Arc::new(config.clone()),
                what: (*what).to_string(),
                outcome: outcome_tx,
            };
            *self
                .state
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(pending);
            outcome_rx
        };
        if self.wake_tx.send(Wake::Save).is_err() {
            return PushWait::WriterGone;
        }
        if self.state.is_busy() {
            return PushWait::Queued;
        }
        match outcome_rx.recv_timeout(PUSH_WAIT) {
            Ok(result) => PushWait::Written(result),
            Err(RecvTimeoutError::Timeout) => PushWait::Queued,
            Err(RecvTimeoutError::Disconnected) => {
                // Either a newer push replaced this pending save (the newer
                // snapshot carries these changes), or the writer exited.
                if self.wake_tx.send(Wake::Ping).is_ok() {
                    PushWait::Superseded
                } else {
                    PushWait::WriterGone
                }
            }
        }
    }

    /// Wait until any in-flight save finished, so callers can observe a
    /// settled file.
    fn sync(&self) {
        let (tx, rx) = mpsc::channel();
        if self
            .wake_tx
            .send(Wake::Control(Control::Barrier(tx)))
            .is_ok()
        {
            let _ = rx.recv();
        }
    }

    /// Hand the writer a reloaded file and wait until it installed it. `false`
    /// means the writer is gone, so the caller must install it inline.
    fn replace(&self, file: &ConfigFile) -> bool {
        let (tx, rx) = mpsc::channel();
        if self
            .wake_tx
            .send(Wake::Control(Control::Replace(file.clone())))
            .is_err()
        {
            return false;
        }
        if self
            .wake_tx
            .send(Wake::Control(Control::Barrier(tx)))
            .is_err()
        {
            return false;
        }
        rx.recv().is_ok()
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        // Flush on exit: the writer saves whatever is still queued, then ends.
        let _ = self.wake_tx.send(Wake::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// The writer loop: consume wakes, save the latest queued snapshot, and honor
/// control messages in order.
fn writer_loop(shared: &Arc<Mutex<ConfigFile>>, state: &SaverState, wake_rx: &Receiver<Wake>) {
    while let Ok(wake) = wake_rx.recv() {
        match wake {
            Wake::Save => {
                if let Some(pending) = state.take_pending() {
                    run_save(shared, state, &pending);
                }
            }
            Wake::Control(Control::Replace(file)) => {
                let mut guard = lock(shared);
                *guard = file;
                *lock(&state.revision) = guard.revision();
            }
            Wake::Control(Control::Barrier(out)) => {
                let _ = out.send(());
            }
            Wake::Ping => {}
            Wake::Shutdown => {
                while let Some(pending) = state.take_pending() {
                    run_save(shared, state, &pending);
                }
                return;
            }
        }
    }
}

/// Save one pending snapshot, marking the writer busy for the whole write.
fn run_save(shared: &Arc<Mutex<ConfigFile>>, state: &SaverState, pending: &Pending) {
    state.busy.store(true, Ordering::Relaxed);
    #[cfg(test)]
    if let Some(delay) = state.delay {
        std::thread::sleep(delay);
    }
    let result = {
        let mut guard = lock(shared);
        match guard.save(&pending.config) {
            Ok(()) => Ok(guard.revision()),
            Err(error) => Err(error.to_string()),
        }
    };
    state.busy.store(false, Ordering::Relaxed);
    match &result {
        Ok(revision) => *lock(&state.revision) = *revision,
        Err(error) => {
            *lock(&state.failure) = Some((pending.what.clone(), error.clone()));
        }
    }
    let _ = pending.outcome.send(result);
}

/// Lock a mutex without dying on a poisoned neighbor: a save that panicked
/// must not be able to take the writer (or the UI's reads) with it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The persistence target behind [`ConfigState`]'s public surface.
enum Mode {
    /// The user's `config.toml`. The writer thread owns the handle; `saver:
    /// None` means the thread could not start (or exited), so saves run
    /// inline instead of being lost.
    User {
        shared: Arc<Mutex<ConfigFile>>,
        state: Arc<SaverState>,
        saver: Option<Saver>,
    },
    /// A load error made writes unsafe for this process lifetime.
    ReadOnly(String),
    /// Keep changes in memory only.
    MemoryOnly,
}

/// Owns the live and last-persisted revisions as one rollback boundary.
pub(super) struct ConfigState {
    current: Config,
    persisted: Config,
    mode: Mode,
    issue: Option<ConfigIssue>,
    /// The revision of `config.toml` the agent last reported it loaded, or
    /// `None` before its first report.
    agent_revision: Option<ConfigRevision>,
}

impl ConfigState {
    pub(super) fn new(current: Config, persistence: ConfigPersistence) -> Self {
        let (mode, issue) = match persistence {
            ConfigPersistence::UserFile(file) => {
                let shared = Arc::new(Mutex::new(file));
                let state = Arc::new(SaverState {
                    pending: Mutex::new(None),
                    busy: AtomicBool::new(false),
                    revision: Mutex::new(lock(&shared).revision()),
                    failure: Mutex::new(None),
                    #[cfg(test)]
                    delay: None,
                });
                let saver = Saver::spawn(shared.clone(), state.clone());
                (
                    Mode::User {
                        shared,
                        state,
                        saver,
                    },
                    None,
                )
            }
            ConfigPersistence::ReadOnly(error) => (
                Mode::ReadOnly(error.clone()),
                Some(ConfigIssue::Persistence(error)),
            ),
            ConfigPersistence::MemoryOnly => (Mode::MemoryOnly, None),
        };
        let persisted = current.clone();
        Self {
            current,
            persisted,
            mode,
            issue,
            agent_revision: None,
        }
    }

    pub(super) fn issue(&self) -> Option<&str> {
        self.issue.as_ref().map(ConfigIssue::message)
    }

    pub(super) fn should_reload_agent(&self) -> bool {
        self.issue.is_none() && matches!(self.mode, Mode::User { .. })
    }

    /// The revision of `config.toml` as this process last loaded or saved
    /// it. Without a user file there is no such file, so the revision matches
    /// no file the agent reads.
    pub(super) fn revision(&self) -> ConfigRevision {
        match &self.mode {
            Mode::User { state, .. } => *lock(&state.revision),
            Mode::ReadOnly(_) | Mode::MemoryOnly => ConfigRevision::default(),
        }
    }

    /// Whether another writer saved `config.toml` since this process last
    /// loaded or saved it, asked when the agent reports it loaded the file
    /// at `reported`.
    ///
    /// The report only says when to look. A report the agent made before,
    /// or of this process's own revision, needs no look. Any other is read
    /// from the file, which answers: the agent may only be behind, still at
    /// an earlier save of this process, and then the file is unchanged. A
    /// report whose file could not be read is looked at again with the next.
    pub(super) fn saved_elsewhere(&mut self, reported: ConfigRevision) -> bool {
        if self.agent_revision == Some(reported) || reported == self.revision() {
            self.agent_revision = Some(reported);
            return false;
        }
        self.pickup_writer_failure();
        let shared = match &self.mode {
            Mode::User { shared, .. } => shared.clone(),
            Mode::ReadOnly(_) | Mode::MemoryOnly => return false,
        };
        // The reload and the handle's own revision are read under the writer's
        // lock, so a save still in flight cannot be mistaken for an external
        // edit. The guard ends with the reload call, not the match.
        let reloaded = lock(&shared).reload();
        match reloaded {
            Ok((_, on_disk)) => {
                self.agent_revision = Some(reported);
                on_disk.revision() != lock(&shared).revision()
            }
            Err(error) => {
                warn!(%error, "could not read config.toml the agent reloaded");
                false
            }
        }
    }

    pub(super) fn is_writable(&self) -> bool {
        !matches!(self.mode, Mode::ReadOnly(_))
    }

    /// Scope an uncommitted edit to this rollback boundary. Runtime callers
    /// must follow it with the appropriate `AppState` persistence path; startup
    /// migration and tests are the only intentional in-memory-only callers.
    pub(super) fn edit<R>(&mut self, edit: impl FnOnce(&mut Config) -> R) -> R {
        edit(&mut self.current)
    }

    /// Persist the live revision, restoring the last persisted one on failure.
    pub(super) fn persist(&mut self, what: &str) -> bool {
        // Decide under a short borrow of the mode, then act on the outcome
        // with the borrow released.
        enum Outcome {
            Landed,
            Deferred,
            Failed(String),
            Inline,
            ReadOnly,
            Memory,
        }
        self.pickup_writer_failure();
        let outcome = match &self.mode {
            Mode::User { state, saver, .. } => match saver {
                Some(saver) => match saver.push_wait(&self.current, what) {
                    PushWait::Written(Ok(_)) => Outcome::Landed,
                    PushWait::Written(Err(error)) => {
                        // The synchronous path already carries the failure;
                        // the writer's failure slot must not report it twice.
                        state.take_failure();
                        Outcome::Failed(error)
                    }
                    PushWait::Queued | PushWait::Superseded => Outcome::Deferred,
                    PushWait::WriterGone => Outcome::Inline,
                },
                None => Outcome::Inline,
            },
            Mode::ReadOnly(_) => Outcome::ReadOnly,
            Mode::MemoryOnly => Outcome::Memory,
        };
        match outcome {
            Outcome::Landed => {
                self.persist_succeeded();
                true
            }
            Outcome::Deferred => {
                // The writer is busy: the save continues in the background and
                // a newer push coalesces into it, so the latest config always
                // lands without stalling this thread.
                true
            }
            Outcome::Failed(error) => {
                warn!(error = %error, what, "could not persist to config.toml");
                self.issue = Some(ConfigIssue::Persistence(error));
                self.restore();
                false
            }
            Outcome::Inline => self.persist_inline(what),
            Outcome::ReadOnly => {
                warn!(what, "could not persist to config.toml: read-only");
                self.restore();
                false
            }
            Outcome::Memory => {
                self.persisted.clone_from(&self.current);
                true
            }
        }
    }

    /// Persist a recoverable feature transaction without replacing the whole
    /// window with [`ConfigIssue`]. On failure the live config is restored to
    /// the last persisted revision and the caller retains its recovery token.
    pub(super) fn persist_feature(&mut self, what: &str) -> Result<(), String> {
        let (shared, state) = match &self.mode {
            Mode::User { shared, state, .. } => (shared.clone(), state.clone()),
            Mode::ReadOnly(error) => {
                let error = error.clone();
                self.restore();
                return Err(error);
            }
            Mode::MemoryOnly => {
                self.current.clone_from(&self.persisted);
                return Ok(());
            }
        };
        let result = lock(&shared).save(&self.current);
        match result {
            Ok(()) => {
                *lock(&state.revision) = lock(&shared).revision();
                self.persisted.clone_from(&self.current);
                Ok(())
            }
            Err(error) => {
                warn!(error = %error, what, "could not persist feature transaction");
                self.restore();
                Err(error.to_string())
            }
        }
    }

    /// Refresh the tracked source revision for feature-local conflict retry.
    pub(super) fn refresh_feature(&mut self) -> Result<(), String> {
        let config = {
            let (shared, state, saver) = match &self.mode {
                Mode::User {
                    shared, state, saver, ..
                } => (shared, state, saver),
                Mode::ReadOnly(error) => return Err(error.clone()),
                Mode::MemoryOnly => {
                    self.current.clone_from(&self.persisted);
                    return Ok(());
                }
            };
            // A settled file first: an in-flight save must finish before the
            // reloaded content means anything.
            if let Some(saver) = saver {
                saver.sync();
            }
            let (config, fresh) = match lock(shared).reload() {
                Ok(pair) => pair,
                Err(error) => return Err(error.to_string()),
            };
            // Install the reloaded handle for later saves; without a writer
            // (or with one that exited), swap it inline.
            let installed = saver
                .as_ref()
                .is_some_and(|saver| saver.replace(&fresh));
            if !installed {
                *lock(shared) = fresh;
                *lock(&state.revision) = lock(shared).revision();
            }
            config
        };
        self.current = config;
        self.persisted = self.current.clone();
        Ok(())
    }

    pub(super) fn apply_reload_result(
        &mut self,
        result: Result<(), openlogi_ipc::ConfigReloadError>,
    ) -> bool {
        let next = match result {
            Err(error) => Some(ConfigIssue::Reload(error.message)),
            Ok(()) if matches!(&self.issue, Some(ConfigIssue::Reload(_))) => None,
            Ok(()) => return false,
        };
        if self.issue == next {
            return false;
        }
        self.issue = next;
        true
    }

    /// Surface a save failure the writer reported after its caller already
    /// moved on, with the same rollback a synchronous failure gets.
    fn pickup_writer_failure(&mut self) {
        let state = match &self.mode {
            Mode::User { state, .. } => state.clone(),
            Mode::ReadOnly(_) | Mode::MemoryOnly => return,
        };
        if let Some((what, error)) = state.take_failure() {
            warn!(error = %error, what, "could not persist to config.toml");
            self.issue = Some(ConfigIssue::Persistence(error));
            self.restore();
        }
    }

    fn persist_succeeded(&mut self) {
        self.persisted.clone_from(&self.current);
        if matches!(self.issue, Some(ConfigIssue::Persistence(_))) {
            self.issue = None;
        }
    }

    /// Save with the handle directly, for when the writer thread could not
    /// start or exited: the change still lands instead of being lost.
    fn persist_inline(&mut self, what: &str) -> bool {
        let (shared, state) = match &self.mode {
            Mode::User { shared, state, .. } => (shared.clone(), state.clone()),
            Mode::ReadOnly(_) | Mode::MemoryOnly => return false,
        };
        // Bind the save result before matching: a guard held as a match
        // scrutinee would still lock `shared` in the arms, and re-locking it
        // on this thread deadlocks.
        let result = lock(&shared).save(&self.current);
        match result {
            Ok(()) => {
                *lock(&state.revision) = lock(&shared).revision();
                self.persist_succeeded();
                true
            }
            Err(error) => {
                warn!(error = %error, what, "could not persist to config.toml");
                self.issue = Some(ConfigIssue::Persistence(error.to_string()));
                self.restore();
                false
            }
        }
    }

    fn restore(&mut self) {
        self.current.clone_from(&self.persisted);
    }
}

impl Deref for ConfigState {
    type Target = Config;

    fn deref(&self) -> &Self::Target {
        &self.current
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    /// A tracked [`ConfigFile`] at a fresh path inside a temporary directory,
    /// plus the shared state a writer would run against.
    fn tracked_saver(
        delay: Option<Duration>,
    ) -> (
        tempfile::TempDir,
        std::path::PathBuf,
        Arc<Mutex<ConfigFile>>,
        Arc<SaverState>,
    ) {
        let dir = tempfile::tempdir().expect("temporary directory");
        let path = dir.path().join(openlogi_core::paths::CONFIG_FILE);
        let (_, file) = ConfigFile::load_from_path(&path).expect("fresh config file");
        let shared = Arc::new(Mutex::new(file));
        let state = Arc::new(SaverState {
            pending: Mutex::new(None),
            busy: AtomicBool::new(false),
            revision: Mutex::new(lock(&shared).revision()),
            failure: Mutex::new(None),
            delay,
        });
        (dir, path, shared, state)
    }

    fn themed(theme: &str) -> Config {
        let mut config = Config::default();
        config.app_settings.theme_light = Some(theme.to_string());
        config
    }

    #[test]
    fn a_fast_save_completes_before_persist_returns() {
        let (_dir, path, file) = {
            let (dir, path, shared, _state) = tracked_saver(None);
            (dir, path, shared.lock().unwrap_or_else(PoisonError::into_inner).clone())
        };
        let mut state = ConfigState::new(Config::default(), ConfigPersistence::UserFile(file));
        state.edit(|config| config.app_settings.theme_light = Some("Test".to_string()));
        assert!(
            state.persist("test"),
            "a healthy writer must land the save synchronously"
        );
        let saved =
            std::fs::read_to_string(&path).expect("the save landed before persist returned");
        assert!(
            saved.contains("Test"),
            "the file must already hold the saved value: {saved}"
        );
        assert!(state.issue().is_none());
    }

    #[test]
    fn a_slow_save_stops_blocking_persist() {
        let (_dir, path, shared, state) = tracked_saver(Some(Duration::from_millis(500)));
        let saver = Saver::spawn(shared.clone(), state.clone()).expect("writer thread");
        let started = Instant::now();
        let outcome = saver.push_wait(&Config::default(), "slow");
        assert!(
            started.elapsed() < Duration::from_millis(400),
            "push_wait must hand a slow save to the writer instead of waiting"
        );
        assert!(
            matches!(outcome, PushWait::Queued),
            "the save must continue in the background: {outcome:?}"
        );
        assert!(state.is_busy(), "the writer must be inside the save");
        drop(saver);
        let file_text = std::fs::read_to_string(&path).expect("the flush wrote the file");
        assert!(!file_text.is_empty());
    }

    #[test]
    fn overlapping_saves_are_coalesced_to_the_latest() {
        let (_dir, path, shared, state) = tracked_saver(Some(Duration::from_millis(200)));
        let saver = Saver::spawn(shared.clone(), state.clone()).expect("writer thread");

        // A goes first and holds the writer inside its save.
        let (atx, arx) = mpsc::channel();
        *lock(&state.pending) = Some(Pending {
            config: Arc::new(themed("A")),
            what: "a".to_string(),
            outcome: atx,
        });
        saver.wake_tx.send(Wake::Save).expect("writer is alive");
        std::thread::sleep(Duration::from_millis(50));

        // B, then C: C replaces B in the pending slot, so B's changes are only
        // kept if C's snapshot carries them.
        let (btx, brx) = mpsc::channel();
        *lock(&state.pending) = Some(Pending {
            config: Arc::new(themed("B")),
            what: "b".to_string(),
            outcome: btx,
        });
        let (ctx, crx) = mpsc::channel();
        *lock(&state.pending) = Some(Pending {
            config: Arc::new(themed("C")),
            what: "c".to_string(),
            outcome: ctx,
        });
        saver.wake_tx.send(Wake::Save).expect("writer is alive");

        // A lands; B was superseded and answers nothing; C is the final write.
        assert!(arx.recv().is_ok(), "the first save must complete");
        assert!(
            brx.recv().is_err(),
            "a coalesced save must not pretend to have been written"
        );
        assert!(crx.recv().is_ok(), "the latest save must complete");
        let file_text = std::fs::read_to_string(&path).expect("saved config");
        assert!(
            file_text.contains("\"C\""),
            "the latest snapshot must win: {file_text}"
        );
        assert!(!file_text.contains("\"B\""), "a superseded save must not linger");
    }

    #[test]
    fn dropping_the_saver_flushes_a_pending_save() {
        let (_dir, path, shared, state) = tracked_saver(Some(Duration::from_millis(150)));
        let saver = Saver::spawn(shared.clone(), state.clone()).expect("writer thread");
        let outcome = saver.push_wait(&themed("Flushed"), "flush");
        assert!(
            matches!(outcome, PushWait::Queued),
            "the slow save must hand off instead of blocking: {outcome:?}"
        );
        drop(saver);
        let file_text = std::fs::read_to_string(&path).expect("the flush landed the save");
        assert!(file_text.contains("Flushed"));
    }

    #[test]
    fn a_writer_that_exited_is_reported_and_callers_fall_back() {
        let (_dir, path, _shared, state) = tracked_saver(None);

        // A Saver whose writer never started: the channel ends at once.
        let (tx, rx) = mpsc::channel::<Wake>();
        drop(rx);
        let saver = Saver {
            wake_tx: tx,
            state: state.clone(),
            join: None,
        };
        assert!(matches!(
            saver.push_wait(&Config::default(), "gone"),
            PushWait::WriterGone
        ));

        // A ConfigState without a writer saves inline instead of losing the
        // change.
        let mut state = ConfigState::new(
            Config::default(),
            ConfigPersistence::UserFile(
                ConfigFile::load_from_path(&path)
                    .expect("tracked file")
                    .1,
            ),
        );
        if let Mode::User { saver, .. } = &mut state.mode {
            *saver = None;
        }
        state.edit(|config| config.app_settings.theme_light = Some("Inline".to_string()));
        assert!(state.persist("inline"), "the inline fallback must save");
        let file_text = std::fs::read_to_string(&path).expect("the inline save landed");
        assert!(file_text.contains("Inline"));
    }

    #[test]
    fn a_read_only_config_rolls_back_and_reports() {
        let mut state =
            ConfigState::new(Config::default(), ConfigPersistence::ReadOnly("invalid config".into()));
        state.edit(|config| config.app_settings.theme_light = Some("X".to_string()));
        assert!(!state.persist("read only"));
        assert_eq!(state.issue(), Some("invalid config"));
        assert!(state.app_settings.theme_light.is_none());
    }
}