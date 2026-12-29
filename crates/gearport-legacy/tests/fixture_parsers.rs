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
use gearport_legacy::legacy::{G600Frame, LegacyDevice, parse_frame, parse_g600_frame};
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
