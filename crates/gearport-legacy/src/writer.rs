//! A dry-run writer for the G710+ (046d:c24d) set directions. [hypothesis]
//!
//! `docs/specs/g710-write-plan.md` owns the write procedure: one session per
//! setting, encoding through [`crate::encode`] as the only byte source,
//! round-trip verification before anything goes out, and a session log with
//! the intent, the bytes, and the read-back response. The live channel itself
//! (the raw-HID transport on the second USB interface) is owned by
//! `openlogi-device` or a later crate; nothing here may reach a device.
//!
//! This module is the in-crate part of that plan. A [`WritePlan`] collects
//! typed [`WriteIntent`]s, encodes each of them through the crate's encoders,
//! and pre-verifies every payload through [`crate::record::decode_record`]:
//! a payload that does not decode back to the same record never leaves the
//! plan (the round-trip contract the encoders and decoders share).
//! [`WritePlan::run`] then replays the plan against a [`SimulatedDevice`] -
//! an in-memory stand-in for the vendor interface that records the frames a
//! real write would carry and answers reads the way the plan documents:
//! feature 6 and 9 echo the latched value, feature 8 always answers the
//! firmware default, and a read of a feature never written times out (the
//! `HID_QUIRK_NOGET` class of problem, g710-write-plan.md section 4). A
//! session that does not agree is reported, never retried.
//!
//! Every layout in this crate stays `[hypothesis]` until the USBPcap capture
//! confirms it (g710-hidpp10-ids.md, section 5); until then a dry run is the
//! only write path that exists.

use std::collections::BTreeMap;
use std::time::SystemTime;

use thiserror::Error;

use crate::backlight::{BacklightCache, DEFAULT_BRIGHTNESS};
use crate::encode::{
    MIRROR_DISABLE_PAYLOAD, encode_backlight, encode_game_mode, encode_gkey_mapping,
    encode_leds_value,
};
use crate::error::LegacyError;
use crate::game_mode::GameModeState;
use crate::led::LedBits;
use crate::mapping::GKeyMapping;
use crate::record::{
    FEATURE_ID_BACKLIGHT, FEATURE_ID_GKEY_MAPPING, FEATURE_ID_LEDS, G710Record,
    REPORT_ID_GAME_MODE, decode_record,
};
use crate::{LOGITECH_VENDOR_ID, PRODUCT_ID, USAGE_PAGE};

/// A write intention for one of the documented set directions.
///
/// The intent is the typed form g710-write-plan.md section 3 asks for: the
/// caller never hands raw bytes to the writer, and the writer never
/// re-encodes them. Every variant maps to exactly one feature or report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteIntent {
    /// G keys remapped to their usages, one entry per key, 1..=6 keys.
    Remap(Vec<GKeyMapping>),
    /// G-key mirroring into the number row disabled: the 13-zero feature 9
    /// payload.
    DisableMirror,
    /// Backlight brightness byte (feature 8). The device GET never confirms
    /// it; [`BacklightCache`] is the host-side authority.
    Backlight(u8),
    /// LED layer state for M1-M3 and M-R (feature 6).
    Leds(LedBits),
    /// Game-mode state, the `0x0305` frame (Windows path).
    GameMode(GameModeState),
}

impl WriteIntent {
    /// The feature or report id this intent writes to.
    fn feature(&self) -> u8 {
        match self {
            Self::Remap(_) | Self::DisableMirror => FEATURE_ID_GKEY_MAPPING,
            Self::Backlight(_) => FEATURE_ID_BACKLIGHT,
            Self::Leds(_) => FEATURE_ID_LEDS,
            Self::GameMode(_) => REPORT_ID_GAME_MODE,
        }
    }

    /// The payload bytes the intent encodes to, through the crate's encoders
    /// only - the single byte source of the write path.
    ///
    /// # Errors
    ///
    /// [`LegacyError::BadLength`] when the encoding refuses the input: an
    /// empty or over-capacity G-key table. The write plan aborts on it.
    fn encode_payload(&self) -> Result<Vec<u8>, LegacyError> {
        match self {
            Self::Remap(entries) => encode_gkey_mapping(entries),
            Self::DisableMirror => Ok(MIRROR_DISABLE_PAYLOAD.to_vec()),
            Self::Backlight(brightness) => Ok(encode_backlight(*brightness).to_vec()),
            Self::Leds(bits) => Ok(vec![encode_leds_value(*bits)]),
            Self::GameMode(state) => Ok(encode_game_mode(*state).to_vec()),
        }
    }
}

/// Session ordering (g710-write-plan.md section 3): the G-key mapping and
/// its mirror-disable first, then the backlight family, and the game mode
/// last, so neither LED state nor a fresh mapping overwrites the game state.
fn session_rank(intent: &WriteIntent) -> u8 {
    match intent {
        WriteIntent::Remap(_) | WriteIntent::DisableMirror => 0,
        WriteIntent::Backlight(_) => 1,
        WriteIntent::Leds(_) => 2,
        WriteIntent::GameMode(_) => 3,
    }
}

/// One step the plan already carries: the intent, the encoded payload, and
/// the record the payload decodes to. [`PlannedStep::record`] is the proof
/// the round-trip happened before anything goes out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedStep {
    intent: WriteIntent,
    id: u8,
    payload: Vec<u8>,
    record: G710Record,
}

impl PlannedStep {
    /// The intent this step carries.
    #[must_use]
    pub fn intent(&self) -> &WriteIntent {
        &self.intent
    }

    /// The feature or report id the step writes to.
    #[must_use]
    pub fn id(&self) -> u8 {
        self.id
    }

    /// The payload bytes the device receives.
    #[must_use]
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }

    /// The record the payload decodes to - the step's round-trip proof.
    #[must_use]
    pub fn record(&self) -> &G710Record {
        &self.record
    }
}

/// A dry-run write session: ordered, encoded, and pre-verified steps that a
/// [`SimulatedDevice`] can replay without any HID channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WritePlan {
    steps: Vec<PlannedStep>,
}

impl WritePlan {
    /// Build a session from the intentions: each one is encoded through the
    /// crate's encoders, its payload must decode back through
    /// [`decode_record`], and the session is ordered by
    /// g710-write-plan.md section 3.
    ///
    /// # Errors
    ///
    /// [`WriteError::EmptyPlan`] when the slice carries no intent.
    /// [`WriteError::Encode`] when an encoding refuses the input (empty or
    /// over-capacity G-key table) or a payload does not decode.
    pub fn new(intents: &[WriteIntent]) -> Result<Self, WriteError> {
        if intents.is_empty() {
            return Err(WriteError::EmptyPlan);
        }
        let mut ordered: Vec<(u8, usize, &WriteIntent)> = intents
            .iter()
            .enumerate()
            .map(|(index, intent)| (session_rank(intent), index, intent))
            .collect();
        // A stable sort keeps the caller's order inside each family group.
        ordered.sort_by_key(|(rank, index, _)| (*rank, *index));
        let mut steps = Vec::with_capacity(intents.len());
        for (_, _, intent) in ordered {
            let id = intent.feature();
            let payload = intent.encode_payload().map_err(WriteError::Encode)?;
            // g710-write-plan.md section 3.4: the payload is verified before
            // it leaves the plan, through the same decoder the device's
            // replies go through.
            let record = decode_record(id, &payload).map_err(WriteError::Encode)?;
            steps.push(PlannedStep {
                intent: intent.clone(),
                id,
                payload,
                record,
            });
        }
        Ok(Self { steps })
    }

    /// The ordered steps: feature 9 (remap, mirror-disable) first, then the
    /// backlight family, and the `0x0305` frame last.
    #[must_use]
    pub fn steps(&self) -> &[PlannedStep] {
        &self.steps
    }

    /// Replay the session against a simulated device: each step's payload is
    /// recorded as a frame, the plan's read-back runs where a GET is trusted
    /// (g710-write-plan.md sections 3.6 and 4.3), and the feature 8 payload
    /// is recorded in the `cache` instead - its GET always answers the
    /// firmware default, so the host cache is the only authority.
    ///
    /// # Errors
    ///
    /// [`WriteError::ReadbackMismatch`] when a trusted feature answers with
    /// bytes other than the step's payload: the session stops, it never
    /// retries.
    pub fn run(
        &self,
        device: &mut SimulatedDevice,
        cache: &mut BacklightCache,
    ) -> Result<Vec<StepOutcome>, WriteError> {
        let mut outcomes = Vec::with_capacity(self.steps.len());
        for step in &self.steps {
            device.send(step);
            if step.id == FEATURE_ID_BACKLIGHT {
                // g710-write-plan.md sections 1.6 and 4.3: feature 8 GET is
                // never authoritative; the host cache records the value the
                // session just set. The read-back stays the default for the
                // log, which is exactly why the cache is the authority.
                cache.record_set(step.payload[0]);
                outcomes.push(StepOutcome {
                    intent: step.intent.clone(),
                    id: step.id,
                    payload: step.payload.clone(),
                    readback: vec![DEFAULT_BRIGHTNESS],
                    verdict: StepVerdict::NotTrusted,
                    at: SystemTime::now(),
                });
                continue;
            }
            // Read back where the GET is trusted: features 6 and 9 and the
            // `0x0305` frame. A reply other than what was written fails the
            // session - the plan never retries a bad write.
            let readback = device.read(step.id)?;
            if readback != step.payload {
                return Err(WriteError::ReadbackMismatch {
                    id: step.id,
                    written: step.payload.clone(),
                    read: readback,
                });
            }
            outcomes.push(StepOutcome {
                intent: step.intent.clone(),
                id: step.id,
                payload: step.payload.clone(),
                readback,
                verdict: StepVerdict::Verified,
                at: SystemTime::now(),
            });
        }
        Ok(outcomes)
    }
}

/// Verdict of one step after the session ran it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepVerdict {
    /// A trusted feature answered with exactly the payload that was written.
    Verified,
    /// Feature 8: its GET always answers the firmware default, so the value
    /// is only trusted through [`BacklightCache`].
    NotTrusted,
    /// A trusted features read-back disagreed with the payload: the run
    /// failed and the session rolled back (g710-write-plan.md, section 5).
    Failed,
}

/// One session outcome: the intent, the bytes, the device's read-back, and
/// the verdict, with the time the session ran (g710-write-plan.md sections
/// 3.7 and 4.3 session log).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepOutcome {
    intent: WriteIntent,
    id: u8,
    payload: Vec<u8>,
    readback: Vec<u8>,
    verdict: StepVerdict,
    at: SystemTime,
}

impl StepOutcome {
    /// The intent the step carried.
    #[must_use]
    pub fn intent(&self) -> &WriteIntent {
        &self.intent
    }

    /// The feature or report id of the step.
    #[must_use]
    pub fn id(&self) -> u8 {
        self.id
    }

    /// The payload the step wrote.
    #[must_use]
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }

    /// The bytes the device answered: the latched value for a trusted
    /// feature, the firmware default for feature 8.
    #[must_use]
    pub fn readback(&self) -> &[u8] {
        &self.readback
    }

    /// How the step's write verified.
    #[must_use]
    pub fn verdict(&self) -> StepVerdict {
        self.verdict
    }

    /// When the session ran the step.
    #[must_use]
    pub fn at(&self) -> SystemTime {
        self.at
    }
}

/// One frame a live write would have sent: the id, the payload, and the
/// time. Frames only accumulate in the [`SimulatedDevice`]; nothing leaves
/// it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    id: u8,
    payload: Vec<u8>,
    at: SystemTime,
}

impl Frame {
    /// The feature or report id of the frame.
    #[must_use]
    pub fn id(&self) -> u8 {
        self.id
    }

    /// The payload bytes of the frame.
    #[must_use]
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }

    /// When the frame would have been sent.
    #[must_use]
    pub fn at(&self) -> SystemTime {
        self.at
    }
}

/// A pre-apply copy of the device state: the latched values and the primed
/// read-back answers. Rollback = перезапись предыдущего состояния, от
/// предварительно сохранённой копии (g710-write-plan.md, § 5); a
/// [`SimulatedDevice`] is returned to it by [`SimulatedDevice::restore`].
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct DeviceSnapshot {
    latched: BTreeMap<u8, Vec<u8>>,
    primed: BTreeMap<u8, Vec<u8>>,
}

/// An in-memory stand-in for the G710+ second USB interface: it records the
/// frames a write would carry, latches what each trusted feature holds, and
/// answers reads the way g710-write-plan.md documents. It holds no HID
/// handle: a [`SimulatedDevice`] only ever changes through the plan's
/// [`WritePlan::run`].
///
/// [hypothesis] The latched-read behaviour models the documented device and
/// stays unconfirmed by capture until the USBPcap plan closes (section 5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimulatedDevice {
    usage_id: u8,
    primed: BTreeMap<u8, Vec<u8>>,
    latched: BTreeMap<u8, Vec<u8>>,
    frames: Vec<Frame>,
}

impl SimulatedDevice {
    /// A new simulated device on the second USB interface. `usage_id` is the
    /// second interface's usage id, known only from the USBPcap capture
    /// (g710-hidpp10-ids.md, row 8): `0` is the unconfirmed placeholder the
    /// `g710-001` fixture carries.
    #[must_use]
    pub fn new(usage_id: u8) -> Self {
        Self {
            usage_id,
            primed: BTreeMap::new(),
            latched: BTreeMap::new(),
            frames: Vec::new(),
        }
    }

    /// Prime a response for a read: when a feature is primed, the device
    /// answers its GET with `response` instead of what it latched - the
    /// NVRAM-loss failure g710-write-plan.md section 5 warns about.
    #[must_use]
    pub fn with_stale(mut self, id: u8, response: &[u8]) -> Self {
        self.primed.insert(id, response.to_vec());
        self
    }

    /// The device identity: VID, PID, usage page, and usage id. The first
    /// three are the crate's constants (g710-hidpp10-ids.md, section 1); the
    /// usage id is a capture-only value.
    #[must_use]
    pub fn identity(&self) -> (u16, u16, u16, u8) {
        (LOGITECH_VENDOR_ID, PRODUCT_ID, USAGE_PAGE, self.usage_id)
    }

    /// Frames the device would have received, in order, with their times.
    #[must_use]
    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }

    /// Send one planned step to the device: the frame joins the send log and
    /// the feature's latch takes the payload.
    pub fn send(&mut self, step: &PlannedStep) {
        self.frames.push(Frame {
            id: step.id,
            payload: step.payload.clone(),
            at: SystemTime::now(),
        });
        self.latched.insert(step.id, step.payload.clone());
    }

    /// A snapshot of the device's latched and primed state, taken before any
    /// write. [`G710Session::apply`] saves it, and if the read-back
    /// verification of any step fails, [`SimulatedDevice::restore`] returns
    /// the device to it: откат = перезапись предыдущего состояния, от
    /// предварительно сохранённой копии (g710-write-plan.md, § 5).
    #[must_use]
    pub fn snapshot(&self) -> DeviceSnapshot {
        DeviceSnapshot {
            latched: self.latched.clone(),
            primed: self.primed.clone(),
        }
    }

    /// Return the latched and primed state to a snapshot. Frames in the
    /// send log stay: a rolled-back session still shows the frames it sent.
    pub fn restore(&mut self, snapshot: &DeviceSnapshot) {
        self.latched = snapshot.latched.clone();
        self.primed = snapshot.primed.clone();
    }

    /// Read one feature back, the way the plan documents it
    /// (g710-write-plan.md sections 4.3 and 6): a primed response wins,
    /// feature 8 always answers the firmware default, and a feature that was
    /// never written times out - the `HID_QUIRK_NOGET` class of problem the
    /// plan expects on this device.
    ///
    /// # Errors
    ///
    /// [`WriteError::GetTimeout`] when the feature was never latched and is
    /// not primed.
    pub fn read(&self, id: u8) -> Result<Vec<u8>, WriteError> {
        if let Some(response) = self.primed.get(&id) {
            return Ok(response.clone());
        }
        if id == FEATURE_ID_BACKLIGHT {
            // Feature 8 GET always answers the firmware default (jk8978/K900,
            // g710-hidpp10-ids.md, row 5): the byte the session set only
            // lives in the host cache.
            return Ok(vec![DEFAULT_BRIGHTNESS]);
        }
        self.latched
            .get(&id)
            .cloned()
            .ok_or(WriteError::GetTimeout { id })
    }
}

/// Failures of the dry-run write session. Unknown or divergent device state
/// is reported, never retried.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum WriteError {
    /// The payload encoding or its round-trip decode failed.
    #[error(transparent)]
    Encode(#[from] LegacyError),
    /// The session carries no intent: there is nothing to write.
    #[error("the write plan is empty: no step to send")]
    EmptyPlan,
    /// A trusted feature answered a read with bytes other than the step's
    /// payload: the session did not verify and never retries.
    #[error("feature {id:02} readback mismatch: written {written:02x?}, device holds {read:02x?}")]
    ReadbackMismatch {
        /// The feature or report id of the mismatching step.
        id: u8,
        /// The payload the step would have written.
        written: Vec<u8>,
        /// The bytes the device answered.
        read: Vec<u8>,
    },
    /// A feature's GET timed out: the `HID_QUIRK_NOGET` class of problem the
    /// write plan expects on this device (g710-write-plan.md section 4).
    #[error("feature {id:02} get timed out: the device never latched this feature")]
    GetTimeout {
        /// The feature or report id that was read.
        id: u8,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::led::decode_leds;
    use crate::mapping::decode_gkey_mapping;

    /// The documented default G1..G6 -> F1..F6 remap table
    /// (g710-protocol.md, section 4), decoded through the public decoder.
    fn default_table() -> Vec<GKeyMapping> {
        decode_gkey_mapping(&[
            0x3a, 0x00, 0x3b, 0x00, 0x3c, 0x00, 0x3d, 0x00, 0x3e, 0x00, 0x3f, 0x00,
        ])
        .expect("documented table decodes")
    }

    fn nibble(value: u8) -> LedBits {
        // 0x50 on the wire is nibble 0x05 (feature 6, `leds << 4`).
        decode_leds(&[value << 4]).expect("nibble decodes")
    }

    #[test]
    fn orders_the_session_by_the_write_plan() {
        // Game mode, mirror-disable, backlight, LEDs, and remap arrive in a
        // scrambled order; the plan must send mapping first and game mode
        // last (g710-write-plan.md, section 3).
        let plan = WritePlan::new(&[
            WriteIntent::GameMode(GameModeState::On),
            WriteIntent::DisableMirror,
            WriteIntent::Backlight(0x03),
            WriteIntent::Leds(nibble(0x05)),
            WriteIntent::Remap(default_table()),
        ])
        .expect("five intents order");
        let ids: Vec<u8> = plan.steps().iter().map(PlannedStep::id).collect();
        assert_eq!(
            ids,
            vec![
                FEATURE_ID_GKEY_MAPPING,
                FEATURE_ID_GKEY_MAPPING,
                FEATURE_ID_BACKLIGHT,
                FEATURE_ID_LEDS,
                REPORT_ID_GAME_MODE,
            ]
        );
    }

    #[test]
    fn empty_slice_is_a_plan_error() {
        let error = WritePlan::new(&[]).expect_err("empty is refused");
        assert_eq!(error, WriteError::EmptyPlan);
    }

    #[test]
    fn encoding_refusals_abort_the_plan() {
        // The G-key table is 1..=6 entries of 2 bytes; both refusals stop
        // the plan without a step (g710-write-plan.md, section 3.3).
        let error = WritePlan::new(&[WriteIntent::Remap(Vec::new())]).expect_err("empty refused");
        assert!(matches!(
            error,
            WriteError::Encode(LegacyError::BadLength { .. })
        ));
        // Eight entries decode, but the encoder must not ship them.
        let eight = decode_gkey_mapping(&[
            0x3a, 0x00, 0x3b, 0x00, 0x3c, 0x00, 0x3d, 0x00, 0x3e, 0x00, 0x3f, 0x00, 0x40, 0x00,
            0x41, 0x00,
        ])
        .expect("eight entries decode");
        let error = WritePlan::new(&[WriteIntent::Remap(eight)]).expect_err("eight keys");
        assert!(matches!(
            error,
            WriteError::Encode(LegacyError::BadLength { .. })
        ));
    }

    #[test]
    fn every_payload_round_trips_before_it_leaves_the_plan() {
        let plan = WritePlan::new(&[
            WriteIntent::Remap(default_table()),
            WriteIntent::Backlight(0x04),
            WriteIntent::GameMode(GameModeState::Off),
        ])
        .expect("three intents");
        for step in plan.steps() {
            // The step's own record is what decode_record produced; the
            // payload must decode to the same thing through the public path.
            assert_eq!(
                decode_record(step.id(), step.payload()).expect("payload decodes"),
                *step.record()
            );
        }
    }

    #[test]
    fn a_dry_run_verifies_every_trusted_feature() {
        let mut device = SimulatedDevice::new(0);
        let mut cache = BacklightCache::new();
        let outcomes = WritePlan::new(&[
            WriteIntent::Remap(default_table()),
            WriteIntent::Leds(nibble(0x05)),
            WriteIntent::Backlight(0x06),
            WriteIntent::GameMode(GameModeState::On),
        ])
        .expect("session")
        .run(&mut device, &mut cache)
        .expect("the device latches its own write");
        assert_eq!(outcomes.len(), 4);
        for outcome in &outcomes {
            if outcome.id() == FEATURE_ID_BACKLIGHT {
                // Feature 8 never verifies through its GET.
                assert_eq!(outcome.verdict(), StepVerdict::NotTrusted);
                assert_eq!(outcome.readback(), [DEFAULT_BRIGHTNESS]);
            } else {
                assert_eq!(outcome.verdict(), StepVerdict::Verified);
                assert_eq!(outcome.payload(), outcome.readback());
            }
        }
        assert_eq!(device.frames().len(), 4, "every step reached the log");
        assert_eq!(cache.brightness(), 0x06);
        assert!(cache.set_seen());
    }

    #[test]
    fn feature_8_get_answers_the_firmware_default_never_the_set_byte() {
        // The latched byte and the read disagree by construction: the device
        // GET always reports DEFAULT_BRIGHTNESS (g710-hidpp10-ids.md, row 5).
        let mut device = SimulatedDevice::new(0);
        let plan = WritePlan::new(&[WriteIntent::Backlight(0x08)]).expect("brightness plan");
        device.send(&plan.steps()[0]);
        assert_eq!(
            device
                .read(FEATURE_ID_BACKLIGHT)
                .expect("GET answers the default"),
            vec![DEFAULT_BRIGHTNESS]
        );
    }

    #[test]
    fn a_broken_nvr_readback_fails_the_session() {
        // The device answers feature 9 with a stale payload: the session
        // must report the mismatch, never retry (g710-write-plan.md,
        // section 5: NVRAM persistence is not guaranteed before capture).
        let stale = [0x01, 0x00, 0x02, 0x00];
        let mut device = SimulatedDevice::new(0).with_stale(FEATURE_ID_GKEY_MAPPING, &stale);
        let written: Vec<u8> = default_table()
            .iter()
            .flat_map(|entry| entry.usage().to_le_bytes())
            .collect();
        let error = WritePlan::new(&[WriteIntent::Remap(default_table())])
            .expect("remap plan")
            .run(&mut device, &mut BacklightCache::new())
            .expect_err("stale readback must fail");
        assert_eq!(
            error,
            WriteError::ReadbackMismatch {
                id: FEATURE_ID_GKEY_MAPPING,
                written,
                read: stale.to_vec(),
            }
        );
    }

    #[test]
    fn reading_a_never_written_feature_times_out() {
        // The GET timeout is the HID_QUIRK_NOGET class the write plan
        // expects: report it, do not rely on the GET.
        let device = SimulatedDevice::new(0);
        assert_eq!(
            device.read(FEATURE_ID_LEDS),
            Err(WriteError::GetTimeout {
                id: FEATURE_ID_LEDS
            })
        );
    }

    #[test]
    fn mirror_disable_reaches_the_device_as_thirteen_zeros() {
        let plan = WritePlan::new(&[WriteIntent::DisableMirror]).expect("mirror plan");
        assert_eq!(plan.steps().len(), 1);
        assert_eq!(plan.steps()[0].payload(), MIRROR_DISABLE_PAYLOAD);
        assert_eq!(*plan.steps()[0].record(), G710Record::MirrorDisabled);
    }

    #[test]
    fn the_device_identity_carries_the_crate_constants() {
        let device = SimulatedDevice::new(0x03);
        assert_eq!(
            device.identity(),
            (LOGITECH_VENDOR_ID, PRODUCT_ID, USAGE_PAGE, 0x03)
        );
    }

    #[test]
    fn frames_record_the_written_payload_and_time() {
        let mut device = SimulatedDevice::new(0);
        let plan = WritePlan::new(&[WriteIntent::GameMode(GameModeState::On)]).expect("game plan");
        device.send(&plan.steps()[0]);
        assert_eq!(device.frames().len(), 1);
        let frame = &device.frames()[0];
        assert_eq!(frame.id(), REPORT_ID_GAME_MODE);
        assert_eq!(
            frame.payload(),
            [0x05, 0x01, 0x19, 0x49, 0x51, 0xff, 0xff, 0xff]
        );
        assert!(frame.at() <= SystemTime::now());
    }
}
