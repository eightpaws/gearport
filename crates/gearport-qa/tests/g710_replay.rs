//! QA replay stand for the G710+ legacy raw-HID fixture
//! (`fixtures/raw-hid/g710-001/records.json`).
//!
//! The QA crate is the repository's fixture/replay contract: every recorded
//! step must decode through the production `gearport-legacy` decoders into
//! exactly the reviewed expectation, and the envelope decoder must agree
//! with the payload decoder. Corrupted data must fail loudly: unknown ids,
//! wrong lengths, and unknown event codes are `LegacyError`s, never silent
//! fallbacks.

#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test file is its own test-only crate"
)]
#![expect(
    clippy::expect_used,
    reason = "fixture helpers sit outside any `#[test]` fn, where `allow-expect-in-tests` cannot see them"
)]

use std::fs;
use std::path::{Path, PathBuf};

use gearport_legacy::{
    G710Record, GameModeState, Key3Event, LegacyError, decode_record, decode_report,
};
use serde_json::Value;

/// Fixture path, relative to the repository root.
const FIXTURE: &str = "fixtures/raw-hid/g710-001/records.json";

/// One recorded step: report id, payload bytes, and the reviewed expectation.
type Step = (u8, Vec<u8>, Value);

/// One recorded case: its name and every step of it, in fixture order.
type Case<'a> = (&'a str, Vec<Step>);

fn workspace_root() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crate lives at <workspace>/crates/gearport-qa");
    root.to_path_buf()
}

fn fixture() -> Value {
    let path = workspace_root().join(FIXTURE);
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("{} is not valid JSON: {error}", path.display()))
}

fn small_u8(value: &Value, key: &str) -> u8 {
    let number = value
        .get(key)
        .and_then(Value::as_u64)
        .unwrap_or_else(|| panic!("missing or non-numeric field {key:?}"));
    u8::try_from(number).unwrap_or_else(|_| panic!("{key} does not fit u8: {number}"))
}

fn parse_hex(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "odd-length hex payload: {text:?}"
    );
    (0..text.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&text[index..index + 2], 16).expect("valid hex byte"))
        .collect()
}

fn steps_of(fixture: &Value) -> Vec<Case<'_>> {
    fixture
        .get("cases")
        .and_then(Value::as_array)
        .expect("the fixture declares a cases array")
        .iter()
        .map(|case| {
            let name = case
                .get("name")
                .and_then(Value::as_str)
                .expect("every case has a name");
            let steps = case
                .get("steps")
                .and_then(Value::as_array)
                .expect("every case has a steps array");
            (
                name,
                steps
                    .iter()
                    .map(|step| {
                        let report = step
                            .get("report")
                            .and_then(Value::as_u64)
                            .and_then(|value| u8::try_from(value).ok())
                            .expect("every step has a report id");
                        let payload = parse_hex(
                            step.get("payload")
                                .and_then(Value::as_str)
                                .expect("every step has a hex payload"),
                        );
                        let expect = step.get("expect").expect("every step has an expectation");
                        (report, payload, expect.clone())
                    })
                    .collect(),
            )
        })
        .collect()
}

fn assert_matches_expectation(record: &G710Record, expect: &Value) {
    let kind = expect
        .get("kind")
        .and_then(Value::as_str)
        .expect("expect.kind");
    match kind {
        "m-key" => assert!(
            matches!(
                record,
                G710Record::KeyEvent(event) if event.event() == Key3Event::MKey(small_u8(expect, "index"))
            ),
            "expected M-key {}, got {record:?}",
            small_u8(expect, "index")
        ),
        "g-key" => assert!(
            matches!(
                record,
                G710Record::KeyEvent(event) if event.event() == Key3Event::GKey(small_u8(expect, "index"))
            ),
            "expected G-key {}, got {record:?}",
            small_u8(expect, "index")
        ),
        "record-start" => assert!(
            matches!(
                record,
                G710Record::KeyEvent(event) if event.event() == Key3Event::RecordStart
            ),
            "expected M-R record start, got {record:?}"
        ),
        "leds" => assert!(
            matches!(
                record,
                G710Record::Leds(leds) if leds.bits() == small_u8(expect, "bits")
            ),
            "expected LED nibble {}, got {record:?}",
            small_u8(expect, "bits")
        ),
        "backlight" => assert_eq!(
            record,
            &G710Record::Backlight(small_u8(expect, "brightness")),
            "backlight expectation mismatch"
        ),
        "gkey-mapping" => {
            let G710Record::GKeyMapping(entries) = record else {
                panic!("expected a G-key mapping, got {record:?}");
            };
            let usages = expect
                .get("usages")
                .and_then(Value::as_array)
                .expect("gkey-mapping declares usages");
            assert_eq!(entries.len(), usages.len(), "mapping entry count");
            for (index, (entry, usage)) in entries.iter().zip(usages).enumerate() {
                assert_eq!(
                    entry.key(),
                    u8::try_from(index + 1).expect("mapping keys are 1-based"),
                    "mapping key order"
                );
                assert_eq!(
                    entry.usage(),
                    u16::try_from(usage.as_u64().expect("mapping usage is numeric"))
                        .expect("usage fits u16"),
                    "G{} usage",
                    entry.key()
                );
            }
        }
        "mirror-disabled" => assert!(
            matches!(record, G710Record::MirrorDisabled),
            "expected mirror disable, got {record:?}"
        ),
        "game-mode" => {
            let expected = if expect
                .get("on")
                .and_then(Value::as_bool)
                .expect("game-mode declares on")
            {
                GameModeState::On
            } else {
                GameModeState::Off
            };
            assert_eq!(record, &G710Record::GameMode(expected), "game mode");
        }
        other => panic!("unknown expectation kind {other:?}"),
    }
}

/// Every recorded step must decode through both `gearport-legacy` entries
/// into exactly the reviewed expectation, and the envelope decoder must
/// agree with the payload decoder on every step.
#[test]
fn replays_every_recorded_step() {
    let records = fixture();
    assert_eq!(
        records.get("specimen").and_then(Value::as_str),
        Some("g710-001"),
        "fixture identity"
    );
    assert_eq!(
        records.get("schema_version").and_then(Value::as_u64),
        Some(1),
        "fixture schema version"
    );
    let cases = steps_of(&records);
    let names: Vec<&str> = cases.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        names,
        ["m1-m3", "g-keys", "backlight", "game-mode"],
        "case set"
    );
    let mut steps_seen = 0;
    for (name, steps) in &cases {
        assert!(!steps.is_empty(), "{name}: no recorded steps");
        for (report, payload, expect) in steps {
            let decoded = decode_record(*report, payload).unwrap_or_else(|error| {
                panic!("{name}: report {report} payload {payload:02x?}: {error}")
            });
            assert_matches_expectation(&decoded, expect);
            // The envelope decoder (report id + payload) must agree with the
            // payload decoder.
            let mut envelope = vec![*report];
            envelope.extend_from_slice(payload);
            assert_eq!(
                decode_report(&envelope),
                Ok(decoded),
                "{name}: envelope decoder disagrees with the payload decoder"
            );
            steps_seen += 1;
        }
    }
    assert_eq!(steps_seen, 19, "recorded step count");
}

/// Corrupted wire data must fail loudly with the documented error, never
/// silently decode: report ids outside the documented set, wrong payload
/// lengths, and unknown event codes all produce [`LegacyError`].
const CORRUPT_REPORTS: &[(u8, &[u8], LegacyError)] = &[
    (
        3,
        &[0x01, 0x00, 0x00],
        LegacyError::BadLength {
            expected: 4,
            got: 3,
        },
    ),
    (
        3,
        &[0x01, 0x00, 0x00, 0x00, 0x00],
        LegacyError::BadLength {
            expected: 4,
            got: 5,
        },
    ),
    (
        3,
        &[0x00, 0x00, 0x00, 0x00],
        LegacyError::UnknownCode {
            context: "report 3 event",
            code: 0x00,
        },
    ),
    (
        3,
        &[0x07, 0x00, 0x00, 0x00],
        LegacyError::UnknownCode {
            context: "report 3 event",
            code: 0x07,
        },
    ),
    (
        3,
        &[0x14, 0x00, 0x00, 0x00],
        LegacyError::UnknownCode {
            context: "report 3 event",
            code: 0x14,
        },
    ),
    (
        5,
        &[0x05, 0x01, 0x19, 0x49, 0x51, 0xff],
        LegacyError::BadLength {
            expected: 8,
            got: 6,
        },
    ),
    (
        5,
        // The 7-byte layout the decoder used to hold: the length is
        // rejected before any byte check (hw-g710-live.md).
        &[0x05, 0x01, 0x19, 0x49, 0x51, 0xff, 0xff],
        LegacyError::BadLength {
            expected: 8,
            got: 7,
        },
    ),
    (
        5,
        &[0x06, 0x01, 0x19, 0x49, 0x51, 0xff, 0xff, 0xff],
        LegacyError::UnknownCode {
            context: "game mode prefix",
            code: 0x19,
        },
    ),
    (
        5,
        &[0x05, 0x01, 0x19, 0x48, 0x51, 0xff, 0xff, 0xff],
        LegacyError::UnknownCode {
            context: "game mode frame",
            code: 0x48,
        },
    ),
    (
        6,
        &[],
        LegacyError::BadLength {
            expected: 1,
            got: 0,
        },
    ),
    (
        8,
        &[],
        LegacyError::BadLength {
            expected: 1,
            got: 0,
        },
    ),
    (
        9,
        &[],
        LegacyError::BadLength {
            expected: 2,
            got: 0,
        },
    ),
    (
        9,
        &[0x3a],
        LegacyError::BadLength {
            expected: 2,
            got: 1,
        },
    ),
    (
        0x42,
        &[],
        LegacyError::UnknownCode {
            context: "G710 report id",
            code: 0x42,
        },
    ),
];

#[test]
fn corrupt_reports_are_rejected() {
    for (id, payload, expected) in CORRUPT_REPORTS {
        assert_eq!(
            decode_record(*id, payload),
            Err(*expected),
            "id 0x{id:02x} payload {payload:02x?} must be rejected"
        );
    }
    // An empty envelope carries no report id at all.
    assert_eq!(
        decode_report(&[]),
        Err(LegacyError::BadLength {
            expected: 1,
            got: 0
        }),
        "empty report frame must be rejected"
    );
}

/// Fixed seed for the corruption lane: the same bytes on every run, on
/// every platform (any distinct non-zero constant would do).
const CORRUPT_LANES_SEED: u64 = 0x9E37_79B9_7F4A_7C15;

/// Mutations per recorded step: bounded so the whole lane stays fast.
const CORRUPT_CASES_PER_STEP: usize = 64;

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
        reason = "bounded by CORRUPT_CASES_PER_STEP, fits usize on every supported target"
    )]
    fn below(&mut self, bound: usize) -> usize {
        debug_assert!(bound > 0);
        (self.next_u64() % (bound as u64)) as usize
    }
}

/// One recorded frame corrupted up to three times: a bit flip anywhere
/// (including the report id), a truncation that keeps the id byte
/// (possibly down to an empty payload), an append, or an overwrite.
fn corrupt_frame(rng: &mut Rng, id: u8, payload: &[u8]) -> (u8, Vec<u8>) {
    let mut frame = vec![id];
    frame.extend_from_slice(payload);
    for _ in 0..=rng.below(3) {
        match rng.below(4) {
            0 => {
                // Flip one bit at a random position, id included.
                let index = rng.below(frame.len());
                frame[index] ^= 1u8 << rng.below(8);
            }
            1 if frame.len() > 1 => {
                // Truncate; an empty payload is a legal corruption.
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
    (frame[0], frame[1..].to_vec())
}

/// Every recorded g710 frame, corrupted deterministically, must never
/// panic the production decoders: each outcome is either a stable
/// [`LegacyError`] of the documented variants or a valid record, and
/// the envelope decoder must agree with the payload decoder on every
/// case.
#[test]
fn corrupted_recorded_steps_never_panic_the_legacy_decoders() {
    let mut rng = Rng::new(CORRUPT_LANES_SEED);
    let records = fixture();
    let cases = steps_of(&records);
    let mut errors_seen = 0;
    let mut checked = 0;
    for (name, steps) in &cases {
        for (report, payload, _expect) in steps {
            for _ in 0..CORRUPT_CASES_PER_STEP {
                let (id, corrupted) = corrupt_frame(&mut rng, *report, payload);
                let direct = decode_record(id, &corrupted);
                let mut envelope = vec![id];
                envelope.extend_from_slice(&corrupted);
                assert_eq!(
                    decode_report(&envelope),
                    direct,
                    "{name}: record {id:#04x} {corrupted:02x?}: the envelope decoder must \
                     agree with the payload decoder"
                );
                assert_eq!(
                    decode_record(id, &corrupted),
                    direct,
                    "{name}: record {id:#04x} {corrupted:02x?}: decoding must be stable"
                );
                match &direct {
                    Ok(record) => {
                        if let G710Record::GKeyMapping(entries) = record {
                            // Two bytes per entry, one mapping per G key.
                            assert_eq!(
                                entries.len(),
                                corrupted.len() / 2,
                                "{name}: record {id:#04x}: mapping entries"
                            );
                        }
                    }
                    Err(LegacyError::BadLength { .. } | LegacyError::UnknownCode { .. }) => {
                        errors_seen += 1;
                    }
                    Err(other) => panic!(
                        "{name}: record {id:#04x} {corrupted:02x?}: unexpected error variant \
                         {other:?}"
                    ),
                }
                checked += 1;
            }
        }
    }
    // The lane starts from frames that really decode; a lane that never
    // produced an error would be blind to the rejection path.
    assert!(
        errors_seen > 0,
        "the corruption lane never produced an error"
    );
    assert_eq!(
        checked,
        19 * CORRUPT_CASES_PER_STEP,
        "every recorded step corrupts through the lane"
    );
}
