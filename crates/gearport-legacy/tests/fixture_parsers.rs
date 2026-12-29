//! 0.3 legacy parsers against the recorded fixture: every documented
//! G600 frame rule in `records.json` must agree with the crate's report
//! ids and payload lengths, and unconfirmed devices must be refused
//! rather than decoded.

#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test file is its own test-only crate"
)]
#![expect(
    clippy::expect_used,
    reason = "fixture helpers sit outside any `#[test]` fn, where the test-module exemption cannot reach them"
)]

use std::fs;
use std::path::PathBuf;

use gearport_legacy::LegacyError;
use gearport_legacy::legacy::{
    G600_PROFILE_LEN, G600Frame, LegacyDevice, parse_frame, parse_g600_frame,
};
use serde_json::Value;

const FIXTURE: &str = "fixtures/raw-hid/legacy-0.3/records.json";

fn fixture() -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("workspace root")
        .join(FIXTURE);
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("{FIXTURE} is not valid JSON: {error}"))
}

fn device<'a>(fixture: &'a Value, id: &str) -> &'a Value {
    fixture
        .get("devices")
        .and_then(Value::as_array)
        .expect("devices array")
        .iter()
        .find(|entry| entry.get("id").and_then(Value::as_str) == Some(id))
        .unwrap_or_else(|| panic!("fixture has no {id} entry"))
}

#[test]
fn documented_g600_frame_rules_agree_with_the_crate() {
    let fixture = fixture();
    let rules = device(&fixture, "g600")
        .get("frame_rules")
        .and_then(Value::as_array)
        .expect("G600 frame rules");
    assert!(!rules.is_empty(), "fixture must document at least one rule");
    for rule in rules {
        let report = u8::try_from(
            rule.get("report")
                .and_then(Value::as_u64)
                .expect("report id"),
        )
        .expect("report id fits u8");
        let length = rule.get("length").and_then(Value::as_u64);
        let payload = match length {
            Some(len) => vec![0u8; usize::try_from(len).expect("length fits usize")],
            None => vec![0u8; 4],
        };
        let decoded = parse_g600_frame(report, &payload)
            .unwrap_or_else(|e| panic!("documented report {report:#04x} must decode: {e}"));
        assert_eq!(
            decoded.report_id(),
            report,
            "decoded report id must match the fixture"
        );
    }
}

#[test]
fn unconfirmed_devices_are_refused_not_decoded() {
    for device in [
        LegacyDevice::G110,
        LegacyDevice::G500,
        LegacyDevice::G602,
        LegacyDevice::G700,
    ] {
        for report in [0x00u8, 0x01, 0xf0, 0xf3] {
            let result = parse_frame(device, report, &[0u8; 4]);
            assert!(
                result.is_err(),
                "{} must refuse report {report:#04x}, got {:?}",
                device.id(),
                result
            );
        }
    }
}

#[test]
fn confirmed_g600_decodes_and_others_do_not() {
    // G600 is the only confirmed device; its active-profile frame decodes.
    let g600 = parse_g600_frame(0xf0, &[0x01]);
    assert_eq!(g600, Ok(G600Frame::ActiveProfileAndDpiSlot));
    // Undocumented ids are refused.
    assert!(matches!(
        parse_g600_frame(0xf6, &[0x01]),
        Err(LegacyError::UnknownCode { .. })
    ));
    // Wrong-length profile frames are refused.
    assert!(matches!(
        parse_g600_frame(0xf3, &[0x01; 10]),
        Err(LegacyError::BadLength { .. })
    ));
}

#[test]
fn documented_g600_frames_decode_with_nonempty_payloads() {
    // The same frames with non-trivial payloads must decode identically:
    // the parser verifies id and length, contents stay opaque.
    for index in 1u8..=3 {
        let report = 0xf2 + index;
        for payload in [
            vec![0x01u8; G600_PROFILE_LEN],
            vec![0x5au8; G600_PROFILE_LEN],
            vec![0xa5u8; G600_PROFILE_LEN],
        ] {
            assert_eq!(
                parse_g600_frame(report, &payload),
                Ok(G600Frame::OnboardProfile { index })
            );
        }
    }
    // The id-only frame accepts any payload shape.
    let shapes: [&[u8]; 3] = [&[], &[0x3fu8], &[0xc9u8; 7]];
    for payload in shapes {
        assert_eq!(
            parse_g600_frame(0xf0, payload),
            Ok(G600Frame::ActiveProfileAndDpiSlot)
        );
    }
}

#[test]
fn unknown_report_ids_are_refused_on_every_boundary() {
    // Every byte of the report id space that is not 0xf0/0xf3/0xf4/0xf5
    // must be refused with UnknownCode; the neighbours of the documented
    // ids are the most likely mistakes.
    for report in [0x00u8, 0x02, 0x7f, 0x80, 0xf1, 0xf2, 0xf6, 0xfe, 0xff] {
        assert!(
            matches!(
                parse_g600_frame(report, &[0x01; 4]),
                Err(LegacyError::UnknownCode { .. })
            ),
            "report {report:#04x} must be refused"
        );
    }
    // Empty payloads are never accepted for a length-documented id.
    for report in [0xf3u8, 0xf4, 0xf5] {
        assert!(matches!(
            parse_g600_frame(report, &[]),
            Err(LegacyError::BadLength { .. })
        ));
    }
}

#[test]
fn unconfirmed_devices_refuse_the_documented_g600_frames() {
    // Whatever a frame looks like, an unconfirmed device refuses it: the
    // documented G600 rules must not decode under the other ids.
    let shapes: [&[u8]; 3] = [&[], &[0x00; 4], &[0xa5; G600_PROFILE_LEN]];
    for device in [
        LegacyDevice::G110,
        LegacyDevice::G500,
        LegacyDevice::G602,
        LegacyDevice::G700,
    ] {
        for report in [0xf0u8, 0xf3, 0xf4, 0xf5] {
            for payload in shapes {
                assert!(matches!(
                    parse_frame(device, report, payload),
                    Err(LegacyError::UnconfirmedDevice { device: id, code })
                        if id == device.id() && code == report
                ));
            }
        }
    }
}
