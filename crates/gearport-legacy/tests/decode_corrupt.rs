//! Property tests: record decoding on corrupt and random bytes,
//! deterministically.
//!
//! The decoders treat everything arriving from the vendor interface as
//! hostile input: unknown ids, wrong lengths, arbitrary bytes must
//! produce a [`LegacyError`], never a panic or a silent fallback. This
//! file verifies that property over fixed-seed, bounded lanes of random
//! and deliberately corrupted records - a fuzz harness inside the box:
//! no external fuzzing dependency (the crate stays dependency-free),
//! one fixed seed and a fixed iteration count per lane, so the suite is
//! reproducible and always finishes.
//!
//! Lanes (each seeded once, `ITERATIONS_PER_LANE` cases):
//!
//! 1. documented report and feature ids with random payloads;
//! 2. fully random ids and payloads, arbitrary bytes included;
//! 3. the documented records, each with 1..3 random corruptions
//!    (single-bit flips, truncations that keep the id byte, appends,
//!    byte overwrites).
//!
//! Per case the checks are: decoding never panics (a panic fails the
//! case - that is the property under test), `decode_record` and
//! `decode_report` agree, decoding the same input twice is stable,
//! every error is [`LegacyError::BadLength`] or
//! [`LegacyError::UnknownCode`], and a decoded `GKeyMapping` carries
//! one entry per two payload bytes. A sanity lane decodes the documented
//! records themselves, so the property lanes never run against a
//! decoder that rejects everything.

use gearport_legacy::{
    FEATURE_ID_BACKLIGHT, FEATURE_ID_GKEY_MAPPING, FEATURE_ID_LEDS, G710Record, LegacyError,
    MIRROR_DISABLE_LEN, REPORT_ID_GAME_MODE, REPORT_ID_KEY_EVENTS, decode_record, decode_report,
};

/// Cases per lane: bounded so the whole suite stays fast.
const ITERATIONS_PER_LANE: usize = 8_192;

/// Longest random payload the lanes generate.
const MAX_PAYLOAD_LEN: usize = 32;

/// Fixed seeds, one per lane (fractions of the golden ratio and its
/// companions; any distinct non-zero constants would do).
const LANE_SEEDS: [u64; 3] = [
    0x9E37_79B9_7F4A_7C15,
    0xBF58_476D_1CE4_E5B9,
    0x94D0_49BB_1331_11EB,
];

/// Report and feature ids with documented layouts (g710-protocol.md § 4).
const DOCUMENTED_IDS: [u8; 5] = [
    REPORT_ID_KEY_EVENTS,
    FEATURE_ID_LEDS,
    FEATURE_ID_BACKLIGHT,
    FEATURE_ID_GKEY_MAPPING,
    REPORT_ID_GAME_MODE,
];

/// The documented records as `(id, payload)` pairs: the starting points
/// of the corruption lane and of the sanity check.
const DOCUMENTED_RECORDS: [(u8, &[u8]); 9] = [
    (REPORT_ID_KEY_EVENTS, &[0x01, 0x00, 0x00, 0x00]), // G1 press
    (REPORT_ID_KEY_EVENTS, &[0x06, 0x00, 0x00, 0x00]), // G6 press
    (REPORT_ID_KEY_EVENTS, &[0x11, 0x00, 0x00, 0x00]), // M1 layer
    (REPORT_ID_KEY_EVENTS, &[0x21, 0x00, 0x00, 0x00]), // M-R record start
    (FEATURE_ID_LEDS, &[0x30]),                        // LED nibble
    (FEATURE_ID_BACKLIGHT, &[0x04]),                   // brightness
    (FEATURE_ID_GKEY_MAPPING, &[0x00; MIRROR_DISABLE_LEN]), // mirror disabled
    (FEATURE_ID_GKEY_MAPPING, &[0x3a, 0x00, 0x3b, 0x00]), // two mappings
    (
        REPORT_ID_GAME_MODE,
        &[0x05, 0x01, 0x19, 0x49, 0x51, 0xff, 0xff, 0xff],
    ), // game mode, the live 8-byte frame
];

/// Deterministic xorshift64 PRNG. Pure integer arithmetic: same seed,
/// same bytes, on every platform and run - no library dependency, no
/// platform entropy.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        // xorshift must never start at zero: every state would stay zero.
        assert_ne!(seed, 0, "the xorshift64 state must not be zero");
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn byte(&mut self) -> u8 {
        // The mask keeps the cast lossless: no truncation expectation.
        (self.next_u64() & 0xff) as u8
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded by the caller's budget (at most ITERATIONS_PER_LANE), fits usize on every supported target"
    )]
    fn below(&mut self, bound: usize) -> usize {
        debug_assert!(bound > 0);
        (self.next_u64() % (bound as u64)) as usize
    }
}

/// Random payload of length `0..=max_len`.
fn random_payload(rng: &mut Rng, max_len: usize) -> Vec<u8> {
    (0..rng.below(max_len + 1)).map(|_| rng.byte()).collect()
}

/// One documented record corrupted 1..3 times. Any byte may be hit,
/// including the leading id; truncation never empties the frame.
fn corrupt(rng: &mut Rng, record: &(u8, &[u8])) -> (u8, Vec<u8>) {
    let (id, payload) = *record;
    let mut frame = vec![id];
    frame.extend_from_slice(payload);
    for _ in 0..=rng.below(3) {
        match rng.below(4) {
            0 => {
                // Flip one bit at a random position.
                let index = rng.below(frame.len());
                frame[index] ^= 1u8 << rng.below(8);
            }
            1 if frame.len() > 1 => {
                // Truncate, keeping the id byte.
                frame.truncate(1 + rng.below(frame.len() - 1));
            }
            2 => frame.push(rng.byte()),
            _ => {
                // Overwrite one byte.
                let index = rng.below(frame.len());
                frame[index] = rng.byte();
            }
        }
    }
    // Split off the leading id byte: the lane feeds the (possibly
    // corrupted) id and payload as the decoders receive them.
    (frame[0], frame[1..].to_vec())
}

/// Run the property checks on one case. A panic from any decoder fails
/// the case - that is the property under test, not a workaround.
fn assert_case(id: u8, payload: &[u8]) {
    let direct = decode_record(id, payload);
    let mut frame = Vec::with_capacity(payload.len() + 1);
    frame.push(id);
    frame.extend_from_slice(payload);
    let envelope = decode_report(&frame);
    assert_eq!(
        envelope, direct,
        "record {id:#04x} {payload:02x?}: the envelope must forward to decode_record"
    );
    assert_eq!(
        decode_record(id, payload),
        direct,
        "record {id:#04x} {payload:02x?}: decoding twice must be stable"
    );
    if let Err(error) = direct {
        assert!(
            matches!(
                error,
                LegacyError::BadLength { .. } | LegacyError::UnknownCode { .. }
            ),
            "record {id:#04x} {payload:02x?}: unexpected error variant {error:?}"
        );
    }
    if let Ok(G710Record::GKeyMapping(entries)) = &direct {
        // Two bytes per entry, one entry per G key (g710-protocol.md § 4).
        assert_eq!(
            entries.len(),
            payload.len() / 2,
            "record {id:#04x}: mapping entries"
        );
    }
    if let Ok(G710Record::KeyEvent(event)) = &direct {
        use gearport_legacy::Key3Event;
        match event.event() {
            Key3Event::GKey(index) => assert!((1..=6).contains(&index)),
            Key3Event::MKey(index) => assert!((1..=3).contains(&index)),
            Key3Event::RecordStart => {}
        }
    }
}

/// Lane 1: the documented ids, random payloads of random length.
fn lane_documented_ids(rng: &mut Rng, cases: &mut Vec<(u8, Vec<u8>)>) {
    for _ in 0..ITERATIONS_PER_LANE {
        // Three quarters a documented id, one quarter any byte at all.
        let id = if rng.below(4) == 0 {
            rng.byte()
        } else {
            DOCUMENTED_IDS[rng.below(DOCUMENTED_IDS.len())]
        };
        cases.push((id, random_payload(rng, MAX_PAYLOAD_LEN)));
    }
}

/// Lane 2: fully random ids and payloads.
fn lane_fully_random(rng: &mut Rng, cases: &mut Vec<(u8, Vec<u8>)>) {
    for _ in 0..ITERATIONS_PER_LANE {
        cases.push((rng.byte(), random_payload(rng, MAX_PAYLOAD_LEN)));
    }
}

/// Lane 3: the documented records, each corrupted 1..3 times.
fn lane_corrupted_records(rng: &mut Rng, cases: &mut Vec<(u8, Vec<u8>)>) {
    for _ in 0..ITERATIONS_PER_LANE {
        let record = DOCUMENTED_RECORDS[rng.below(DOCUMENTED_RECORDS.len())];
        cases.push(corrupt(rng, &record));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rng_reproduces_its_sequence() {
        // The lanes are only as trustworthy as the generator: two runs
        // from the same seed must draw the same bytes.
        let mut first = Rng::new(LANE_SEEDS[0]);
        let mut second = Rng::new(LANE_SEEDS[0]);
        for _ in 0..256 {
            assert_eq!(first.next_u64(), second.next_u64());
        }
    }

    #[test]
    fn documented_ids_with_random_payloads_never_panic() {
        let mut rng = Rng::new(LANE_SEEDS[0]);
        let mut cases = Vec::with_capacity(ITERATIONS_PER_LANE);
        lane_documented_ids(&mut rng, &mut cases);
        assert_eq!(cases.len(), ITERATIONS_PER_LANE);
        for (id, payload) in &cases {
            assert_case(*id, payload);
        }
    }

    #[test]
    fn fully_random_ids_and_payloads_never_panic() {
        let mut rng = Rng::new(LANE_SEEDS[1]);
        let mut cases = Vec::with_capacity(ITERATIONS_PER_LANE);
        lane_fully_random(&mut rng, &mut cases);
        assert_eq!(cases.len(), ITERATIONS_PER_LANE);
        for (id, payload) in &cases {
            assert_case(*id, payload);
        }
    }

    #[test]
    fn corrupted_documented_records_never_panic() {
        let mut rng = Rng::new(LANE_SEEDS[2]);
        let mut cases = Vec::with_capacity(ITERATIONS_PER_LANE);
        lane_corrupted_records(&mut rng, &mut cases);
        assert_eq!(cases.len(), ITERATIONS_PER_LANE);
        for (id, payload) in &cases {
            assert_case(*id, payload);
        }
    }

    #[test]
    fn documented_records_decode_without_error() {
        // Sanity: the corruption lane starts from records that really
        // decode, so the property lanes never run against a decoder
        // that rejects everything.
        for (index, (id, payload)) in DOCUMENTED_RECORDS.iter().enumerate() {
            let decoded = decode_record(*id, payload)
                .unwrap_or_else(|error| panic!("record {index} ({id:#04x}) must decode: {error}"));
            let mut frame = vec![*id];
            frame.extend_from_slice(payload);
            assert_eq!(
                decode_report(&frame),
                Ok(decoded),
                "record {index} envelope"
            );
        }
    }
}
