//! Session state for the G710+ (046d:c24d): game mode, backlight, remaps.
//!
//! [`G710Session`] is the host-side state machine a client keeps while
//! talking to one keyboard. It owns the state carriers the crate already
//! defines - [`BacklightCache`] for feature 8 (whose GET is never
//! trusted), [`SimulatedDevice`] as the in-memory stand-in for the vendor
//! interface - and adds the piece the dry-run writer did not have: the
//! session is the only place that knows what the device state *is now*,
//! as opposed to what one write planned.
//!
//! Two input paths and one output path, all dry-run:
//!
//! - [`G710Session::observe`] consumes a decoded [`G710Record`] (a reply
//!   the device sent, or a record the plan wrote and read back) and folds
//!   it into the state: game mode, LED nibble, mirrored or remapped G keys.
//! - [`G710Session::on_event`] consumes a report-3 [`Key3Event`]: M1-M3
//!   events select the active profile layer, other events are history
//!   only.
//! - [`G710Session::apply`] builds a [`WritePlan`] from typed intents,
//!   replays it against the session's own [`SimulatedDevice`] with the
//!   read-back verification the plan carries (g710-write-plan.md sections
//!   3.4 and 4), then folds the verified outcomes into the session state
//!   and the session log.
//!
//! The session never touches a HID handle: `apply` is a dry run, the
//! frames live in the [`SimulatedDevice`] send log. A feature 8 record
//! observed with the firmware default never overwrites the cache (the GET
//! always answers it, g710-hidpp10-ids.md row 5); a local `apply` through
//! feature 8 does.
//!
//! All layouts stay `[hypothesis]` until the USBPcap capture confirms
//! them (g710-hidpp10-ids.md, section 5); the session adds no new wire
//! formats, it reuses the crate's encoders, decoders, and writer.

use std::time::SystemTime;

use crate::backlight::{BacklightCache, DEFAULT_BRIGHTNESS};
use crate::error::LegacyError;
use crate::events::{Key3Event, Report3};
use crate::game_mode::GameModeState;
use crate::mapping::GKeyMapping;
use crate::record::G710Record;
use crate::writer::{
    DeviceSnapshot, SimulatedDevice, StepOutcome, StepVerdict, WriteError, WriteIntent, WritePlan,
};

/// One entry of the session log: the step, the device's read-back, the
/// verdict, and the time (g710-write-plan.md section 4, session-log
/// level 3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionLogEntry {
    id: u8,
    payload: Vec<u8>,
    readback: Vec<u8>,
    verdict: StepVerdict,
    at: SystemTime,
}

impl SessionLogEntry {
    /// The feature or report id the step wrote to.
    #[must_use]
    pub const fn id(&self) -> u8 {
        self.id
    }

    /// The payload the step wrote.
    #[must_use]
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }

    /// The bytes the device answered on read-back: the latched payload
    /// for a trusted feature, the firmware default for feature 8.
    #[must_use]
    pub fn readback(&self) -> &[u8] {
        &self.readback
    }

    /// How the step verified.
    #[must_use]
    pub const fn verdict(&self) -> StepVerdict {
        self.verdict
    }

    /// When the step ran.
    #[must_use]
    pub const fn at(&self) -> SystemTime {
        self.at
    }
}

/// A snapshot of one session's device state and brightness cache,
/// taken before a write run: [`G710Session::snapshot`]. A failed
/// run restores it (g710-write-plan.md, section 5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct G710Snapshot {
    device: DeviceSnapshot,
    cache: BacklightCache,
}

/// The host-side state of one G710+ session: game mode, backlight cache,
/// current mirror/remap state, the active profile layer, the simulated
/// device the dry runs replay against, and the session log.
///
/// Construct with [`G710Session::new`] or [`G710Session::with_device`];
/// every mutation goes through [`G710Session::observe`],
/// [`G710Session::on_event`], or [`G710Session::apply`]. No device
/// handle is ever opened.
#[derive(Clone, Debug)]
pub struct G710Session {
    device: SimulatedDevice,
    cache: BacklightCache,
    game_mode: GameModeState,
    mapping: Vec<GKeyMapping>,
    mirror_disabled: bool,
    active_layer: u8,
    log: Vec<SessionLogEntry>,
}

impl G710Session {
    /// A fresh session on the second USB interface, with `usage_id` from
    /// the capture (g710-hidpp10-ids.md row 8; `0` is the placeholder
    /// the `g710-001` fixture carries). The session starts at the
    /// device's documented default state: game mode off, no remap
    /// observed, mirroring enabled, layer 1, feature 8 untrusted.
    #[must_use]
    pub fn new(usage_id: u8) -> Self {
        Self {
            device: SimulatedDevice::new(usage_id),
            cache: BacklightCache::new(),
            game_mode: GameModeState::Off,
            mapping: Vec::new(),
            mirror_disabled: false,
            active_layer: 1,
            log: Vec::new(),
        }
    }

    /// A session against a device the caller built and primed first
    /// (`SimulatedDevice::with_stale` models the NVRAM-loss failure the
    /// write plan warns about).
    #[must_use]
    pub const fn with_device(device: SimulatedDevice) -> Self {
        Self {
            device,
            cache: BacklightCache::new(),
            game_mode: GameModeState::Off,
            mapping: Vec::new(),
            mirror_disabled: false,
            active_layer: 1,
            log: Vec::new(),
        }
    }

    /// The simulated device the dry runs replay against: frames
    /// accumulate here, never in a real channel.
    #[must_use]
    pub const fn device(&self) -> &SimulatedDevice {
        &self.device
    }

    /// The brightness cache: the host-side authority for feature 8.
    #[must_use]
    pub const fn cache(&self) -> &BacklightCache {
        &self.cache
    }

    /// Current game-mode state, per the records observed or applied.
    #[must_use]
    pub const fn game_mode(&self) -> GameModeState {
        self.game_mode
    }

    /// The G-key mapping table currently held, in document order: an
    /// empty table means the default (number-row mirroring, F1..F6).
    #[must_use]
    pub fn mapping(&self) -> &[GKeyMapping] {
        &self.mapping
    }

    /// Whether mirroring is disabled: the 13-zero feature 9 payload was
    /// observed or written.
    #[must_use]
    pub const fn mirror_disabled(&self) -> bool {
        self.mirror_disabled
    }

    /// The active profile layer (M1-M3) selected by the last M-key
    /// event, 1..=3. [hypothesis] The layer is host-side bookkeeping:
    /// M keys are modifiers handled on the keyboard side, LGS only
    /// displays state (g710-protocol.md § 4).
    #[must_use]
    pub const fn active_layer(&self) -> u8 {
        self.active_layer
    }

    /// The session log, oldest first.
    #[must_use]
    pub fn log(&self) -> &[SessionLogEntry] {
        &self.log
    }

    /// A snapshot of the device and the brightness cache, taken right
    /// before a write run. [`G710Session::apply`] saves it; if the
    /// read-back verification of any step fails, [`G710Session::restore`]
    /// returns the device and the cache to it: rollback = a rewrite of
    /// the previous state, from the copy saved in advance
    /// (g710-write-plan.md, section 5).
    #[must_use]
    pub fn snapshot(&self) -> G710Snapshot {
        G710Snapshot {
            device: self.device.snapshot(),
            cache: self.cache,
        }
    }

    /// Return the device and the brightness cache to a snapshot. Frames
    /// the device already sent stay in the send log: a rolled-back
    /// session still shows what went out.
    pub fn restore(&mut self, snapshot: &G710Snapshot) {
        self.device.restore(&snapshot.device);
        self.cache = snapshot.cache;
    }

    /// Fold one decoded device record into the session state.
    ///
    /// A feature 8 record never overwrites the cache when it carries the
    /// firmware default (the GET always answers it, g710-hidpp10-ids.md
    /// row 5): only a non-default byte, or a local [`G710Session::apply`]
    /// through feature 8, is trusted. A feature 6 record records the LED
    /// nibble; game mode, the mapping table, and the mirror flag update
    /// from their records. Key events are history here: use
    /// [`G710Session::on_event`] for layer tracking.
    pub fn observe(&mut self, record: &G710Record) {
        match record {
            G710Record::Leds(bits) => self.cache.record_led_nibble(*bits),
            G710Record::Backlight(brightness) if *brightness != DEFAULT_BRIGHTNESS => {
                self.cache.record_set(*brightness);
            }
            // A feature 8 record at the firmware default is not
            // authoritative (g710-hidpp10-ids.md row 5); key events are
            // history here, `on_event` tracks layers.
            G710Record::KeyEvent(_) | G710Record::Backlight(_) => {}
            G710Record::GKeyMapping(entries) => {
                self.mirror_disabled = false;
                self.mapping.clone_from(entries);
            }
            G710Record::MirrorDisabled => {
                self.mirror_disabled = true;
                self.mapping.clear();
            }
            G710Record::GameMode(state) => self.game_mode = *state,
        }
    }

    /// Consume a decoded report-3 event. M-key events select the active
    /// profile layer (M1 -> 1, M2 -> 2, M3 -> 3); other events are
    /// recorded and change no state. Returns the active layer after the
    /// event.
    pub fn on_event(&mut self, event: &Key3Event) -> u8 {
        if let Key3Event::MKey(layer) = event {
            self.active_layer = *layer;
        }
        self.active_layer
    }

    /// Decode a report-3 payload and feed it to
    /// [`G710Session::on_event`]. Returns the active layer.
    ///
    /// # Errors
    ///
    /// [`G710SessionError::Decode`] when the payload is not a valid
    /// report-3 event; the state stays untouched.
    pub fn on_report3(&mut self, payload: &[u8]) -> Result<u8, G710SessionError> {
        let report =
            Report3::decode(payload).map_err(|error| G710SessionError::Decode { error })?;
        Ok(self.on_event(&report.event()))
    }

    /// Apply a set of write intentions as a dry run: build the plan
    /// (which encodes and round-trip-verifies every payload,
    /// g710-write-plan.md section 3.4), replay it against the session's
    /// simulated device with read-back verification (section 4), then
    /// fold the verified outcomes into the session state and log.
    ///
    /// Protocol: a snapshot is taken before the run; the device answers
    /// every step whose GET is trusted; a read-back disagreement fails
    /// the run, triggers a rollback to the snapshot (device and cache),
    /// and records a `StepVerdict::Failed` entry in the session log.
    /// Nothing retries.
    ///
    /// # Errors
    ///
    /// [`WriteError`] when the plan refuses the intentions (empty,
    /// over-capacity G-key table) or a trusted feature's read-back
    /// disagrees with the written payload.
    pub fn apply(&mut self, intents: &[WriteIntent]) -> Result<Vec<StepOutcome>, WriteError> {
        let plan = WritePlan::new(intents)?;
        let snapshot = self.snapshot();
        match plan.run(&mut self.device, &mut self.cache) {
            Ok(outcomes) => {
                // The whole run verified: fold every step into the state,
                // from the plan's own round-trip record, and log it. `run`
                // returns outcomes in step order, so the zip is exact.
                for (step, outcome) in plan.steps().iter().zip(&outcomes) {
                    self.observe(step.record());
                    self.log.push(SessionLogEntry {
                        id: step.id(),
                        payload: step.payload().to_vec(),
                        readback: outcome.readback().to_vec(),
                        verdict: outcome.verdict(),
                        at: outcome.at(),
                    });
                }
                Ok(outcomes)
            }
            Err(error) => {
                // Rollback (g710-write-plan.md, section 5): the device and
                // the cache return to the snapshot; the log keeps the
                // failed step with what the device answered.
                self.restore(&snapshot);
                if let WriteError::ReadbackMismatch {
                    id,
                    written,
                    read,
                } = &error
                {
                    self.log.push(SessionLogEntry {
                        id: *id,
                        payload: written.clone(),
                        readback: read.clone(),
                        verdict: StepVerdict::Failed,
                        at: SystemTime::now(),
                    });
                }
                Err(error)
            }
        }
    }
}

/// Errors of [`G710Session::on_report3`] beyond the plan itself.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum G710SessionError {
    /// A report-3 payload is not a valid key-event record.
    #[error(transparent)]
    Decode {
        /// What the report-3 decoder rejected.
        error: LegacyError,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::{MIRROR_DISABLE_PAYLOAD, encode_game_mode};
    use crate::led::LedBits;
    use crate::record::{FEATURE_ID_BACKLIGHT, FEATURE_ID_GKEY_MAPPING, REPORT_ID_GAME_MODE};

    /// The documented default G1..G6 -> F1..F6 table (g710-protocol.md § 4).
    fn default_table() -> Vec<GKeyMapping> {
        crate::mapping::decode_gkey_mapping(&[
            0x3a, 0x00, 0x3b, 0x00, 0x3c, 0x00, 0x3d, 0x00, 0x3e, 0x00, 0x3f, 0x00,
        ])
        .expect("documented table decodes")
    }

    fn nibble(value: u8) -> LedBits {
        // 0x50 on the wire is nibble 0x05 (feature 6, `leds << 4`).
        crate::led::decode_leds(&[value << 4]).expect("nibble decodes")
    }

    #[test]
    fn a_new_session_starts_at_defaults() {
        let session = G710Session::new(0);
        assert_eq!(session.game_mode(), GameModeState::Off);
        assert_eq!(session.cache().brightness(), DEFAULT_BRIGHTNESS);
        assert!(!session.cache().set_seen());
        assert!(session.mapping().is_empty());
        assert!(!session.mirror_disabled());
        assert_eq!(session.active_layer(), 1);
        assert!(session.log().is_empty());
        assert!(session.device().frames().is_empty());
    }

    #[test]
    fn observe_tracks_game_mode_and_leds() {
        let mut session = G710Session::new(0);
        session.observe(&G710Record::GameMode(GameModeState::On));
        assert_eq!(session.game_mode(), GameModeState::On);
        session.observe(&G710Record::Leds(nibble(0x05)));
        assert_eq!(session.cache().brightness(), 0x05);
    }

    #[test]
    fn observe_of_a_default_backlight_get_does_not_touch_the_cache() {
        // A feature 8 record carrying the firmware default is not
        // authoritative (g710-hidpp10-ids.md row 5): after a local set,
        // a default GET must not overwrite the cached value.
        let mut session = G710Session::new(0);
        session
            .apply(&[WriteIntent::Backlight(0x06)])
            .expect("brightness writes through the cache");
        assert_eq!(session.cache().brightness(), 0x06);
        assert!(session.cache().set_seen());
        session.observe(&G710Record::Backlight(DEFAULT_BRIGHTNESS));
        assert_eq!(session.cache().brightness(), 0x06);
    }

    #[test]
    fn observe_of_a_non_default_backlight_is_trusted() {
        let mut session = G710Session::new(0);
        session.observe(&G710Record::Backlight(0x04));
        assert_eq!(session.cache().brightness(), 0x04);
        assert!(session.cache().set_seen());
    }

    #[test]
    fn observe_tracks_mirror_and_remap_exclusively() {
        let mut session = G710Session::new(0);
        session.observe(&G710Record::GKeyMapping(default_table()));
        assert!(!session.mirror_disabled());
        assert_eq!(session.mapping(), default_table());
        session.observe(&G710Record::MirrorDisabled);
        assert!(session.mirror_disabled());
        assert!(session.mapping().is_empty());
    }

    #[test]
    fn m_key_events_select_the_layer() {
        let mut session = G710Session::new(0);
        assert_eq!(session.on_event(&Key3Event::MKey(2)), 2);
        assert_eq!(session.active_layer(), 2);
        // G keys and record start are history, not layer changes.
        assert_eq!(session.on_event(&Key3Event::GKey(3)), 2);
        assert_eq!(session.on_event(&Key3Event::RecordStart), 2);
        assert_eq!(session.active_layer(), 2);
    }

    #[test]
    fn on_report3_decodes_and_selects_the_layer() {
        let mut session = G710Session::new(0);
        assert_eq!(
            session
                .on_report3(&[0x12, 0x00, 0x00, 0x00])
                .expect("M2 decodes"),
            2
        );
        let error = session
            .on_report3(&[0xff, 0x00, 0x00, 0x00])
            .expect_err("unknown code must fail");
        assert!(matches!(error, G710SessionError::Decode { .. }));
        // A failed decode leaves the layer untouched.
        assert_eq!(session.active_layer(), 2);
    }

    #[test]
    fn apply_replays_the_plan_and_folds_the_state() {
        let mut session = G710Session::new(0);
        let outcomes = session
            .apply(&[
                WriteIntent::DisableMirror,
                WriteIntent::Backlight(0x07),
                WriteIntent::Leds(nibble(0x03)),
                WriteIntent::GameMode(GameModeState::On),
                WriteIntent::Remap(default_table()),
            ])
            .expect("every trusted feature verifies");
        assert_eq!(outcomes.len(), 5);
        assert_eq!(session.game_mode(), GameModeState::On);
        // Feature 6's LED nibble lands in the cache afterwards by the
        // existing BacklightCache contract (record_led_nibble): the last
        // fold wins, so brightness reads the LED nibble here, not 0x07.
        assert_eq!(session.cache().brightness(), 0x03);
        assert!(session.cache().set_seen());
        // Remap and mirror-disable are mutually exclusive records: the
        // plan sends the remap last, so it wins the session state.
        assert!(!session.mirror_disabled());
        assert_eq!(session.mapping(), default_table());
        assert_eq!(session.log().len(), 5);
        assert_eq!(session.device().frames().len(), 5);
        for (index, entry) in session.log().iter().enumerate() {
            if entry.id() == FEATURE_ID_BACKLIGHT {
                // Feature 8 never verifies through its GET.
                assert_eq!(entry.verdict(), StepVerdict::NotTrusted);
                assert_eq!(entry.readback(), [DEFAULT_BRIGHTNESS]);
            } else {
                assert_eq!(entry.verdict(), StepVerdict::Verified, "step {index}");
                assert_eq!(entry.payload(), entry.readback());
            }
        }
    }

    #[test]
    fn the_session_log_records_the_plan_identity() {
        let mut session = G710Session::new(0);
        session
            .apply(&[
                WriteIntent::GameMode(GameModeState::On),
                WriteIntent::Leds(nibble(0x09)),
            ])
            .expect("minimal session");
        assert_eq!(session.log()[0].id(), crate::record::FEATURE_ID_LEDS);
        assert_eq!(session.log()[0].payload(), [0x09 << 4]);
        assert_eq!(session.log()[1].id(), REPORT_ID_GAME_MODE);
        assert_eq!(
            session.log()[1].payload(),
            [0x05, 0x01, 0x19, 0x49, 0x51, 0xff, 0xff]
        );
    }

    #[test]
    fn a_mismatched_readback_rolls_the_session_back() {
        let stale = [0x01, 0x00, 0x02, 0x00];
        // Prime the device's feature 9 GET with a stale payload (the
        // NVRAM-loss failure, g710-write-plan.md § 5) - the priming is
        // entirely the writer's `with_stale`.
        let device = SimulatedDevice::new(0).with_stale(FEATURE_ID_GKEY_MAPPING, &stale);
        let mut session = G710Session::with_device(device);
        let error = session
            .apply(&[WriteIntent::Remap(default_table())])
            .expect_err("stale readback must fail");
        assert!(matches!(
            error,
            WriteError::ReadbackMismatch {
                id: FEATURE_ID_GKEY_MAPPING,
                ..
            }
        ));
        // Rollback (g710-write-plan.md § 5): the session state stays at
        // its pre-apply values ...
        assert!(session.mapping().is_empty());
        assert!(!session.mirror_disabled());
        assert_eq!(session.game_mode(), GameModeState::Off);
        // ... the log records the failed step with the device's answer,
        // and the frames already sent stay visible as telemetry.
        assert_eq!(session.log().len(), 1);
        assert_eq!(session.log()[0].id(), FEATURE_ID_GKEY_MAPPING);
        assert_eq!(session.log()[0].verdict(), StepVerdict::Failed);
        assert_eq!(session.log()[0].readback(), stale);
        assert_eq!(session.device().frames().len(), 1);
    }

    #[test]
    fn a_failed_run_restores_the_device_to_its_snapshot() {
        // A stale feature 9 (the NVRAM-loss failure, g710-write-plan.md
        // § 5) fails the run at the first step: the run stops before the
        // game-mode frame goes out. Rollback must return the device and
        // the cache to the snapshot taken before the run.
        let stale = [0x01, 0x00, 0x02, 0x00];
        let device = SimulatedDevice::new(0).with_stale(FEATURE_ID_GKEY_MAPPING, &stale);
        let mut session = G710Session::with_device(device);
        let snapshot = session.snapshot();
        let error = session
            .apply(&[
                WriteIntent::GameMode(GameModeState::On),
                WriteIntent::Remap(default_table()),
            ])
            .expect_err("stale readback must fail");
        assert!(matches!(
            error,
            WriteError::ReadbackMismatch {
                id: FEATURE_ID_GKEY_MAPPING,
                ..
            }
        ));
        // Device is back at the snapshot: the game-mode frame was never
        // sent, so a read of it times out (never latched).
        assert_eq!(session.device().snapshot(), snapshot.device);
        assert!(matches!(
            session.device().read(REPORT_ID_GAME_MODE),
            Err(WriteError::GetTimeout {
                id: REPORT_ID_GAME_MODE
            })
        ));
        // Cache is back at the pre-apply state too.
        assert!(!session.cache().set_seen());
        assert_eq!(session.cache().brightness(), DEFAULT_BRIGHTNESS);
    }

    #[test]
    fn a_successful_run_keeps_the_device_at_the_new_state() {
        let mut session = G710Session::new(0);
        let snapshot = session.snapshot();
        assert_eq!(session.device().snapshot(), snapshot.device, "pristine device");
        session
            .apply(&[
                WriteIntent::GameMode(GameModeState::On),
                WriteIntent::Leds(nibble(0x09)),
            ])
            .expect("verified run");
        // A clean run leaves the device past its pre-run snapshot.
        assert_ne!(session.device().snapshot(), snapshot.device);
        assert_eq!(
            session
                .device()
                .read(REPORT_ID_GAME_MODE)
                .expect("latched game mode"),
            encode_game_mode(GameModeState::On).to_vec()
        );
    }

    #[test]
    fn apply_of_an_empty_set_fails_before_any_frame() {
        let mut session = G710Session::new(0);
        let error = session.apply(&[]).expect_err("empty plan refused");
        assert_eq!(error, WriteError::EmptyPlan);
        assert!(session.device().frames().is_empty());
        assert!(session.log().is_empty());
    }

    #[test]
    fn mirror_disable_writes_the_thirteen_zeros() {
        let mut session = G710Session::new(0);
        session
            .apply(&[WriteIntent::DisableMirror])
            .expect("mirror plan");
        assert!(session.mirror_disabled());
        let frame = &session.device().frames()[0];
        assert_eq!(frame.id(), FEATURE_ID_GKEY_MAPPING);
        assert_eq!(frame.payload(), MIRROR_DISABLE_PAYLOAD);
    }
}
