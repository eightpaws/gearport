//! 0.3 skeleton stand: the `fixtures/raw-hid/legacy-0.3` no-data fixture
//! must agree exactly with the `gearport-legacy::legacy` code skeleton, and
//! the fixture itself must not smuggle in unconfirmed identities or payloads.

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

use gearport_legacy::legacy::{
    G600_COLLECTION, G600_FRAME_RULES, G600Frame, LegacyDevice, detect, parse_g600_frame,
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
fn fixture_covers_every_skeleton_device_and_nothing_else() {
    let fixture = fixture();
    assert_eq!(
        fixture.get("schema_version").and_then(Value::as_u64),
        Some(1),
        "schema version"
    );
    let devices = fixture
        .get("devices")
        .and_then(Value::as_array)
        .expect("devices array");
    assert_eq!(devices.len(), LegacyDevice::ALL.len(), "device count");
    for entry in devices {
        let id = entry.get("id").and_then(Value::as_str).expect("id");
        assert!(
            LegacyDevice::ALL.iter().any(|device| device.id() == id),
            "unknown fixture device {id}"
        );
        assert!(
            entry
                .get("note")
                .and_then(Value::as_str)
                .is_some_and(|note| note.contains("[hypothesis]")
                    || entry.get("evidence").and_then(Value::as_str) == Some("confirmed-registry")),
            "{id}: unconfirmed entries must carry the [hypothesis] marker"
        );
    }
}

#[test]
fn only_the_g600_carries_identity_and_frame_rules() {
    let fixture = fixture();
    for model in LegacyDevice::ALL {
        let entry = device(&fixture, model.id());
        if model == LegacyDevice::G600 {
            assert_eq!(
                entry.get("evidence").and_then(Value::as_str),
                Some("confirmed-registry")
            );
            let identity = entry.get("identity").expect("G600 identity");
            assert_eq!(
                identity.get("vendor_id").and_then(Value::as_u64),
                Some(u64::from(G600_COLLECTION.vendor_id))
            );
            assert_eq!(
                identity.get("product_id").and_then(Value::as_u64),
                Some(u64::from(G600_COLLECTION.product_id))
            );
            assert_eq!(
                identity.get("usage_page").and_then(Value::as_u64),
                Some(u64::from(G600_COLLECTION.usage_page))
            );
            assert_eq!(
                identity.get("usage_id").and_then(Value::as_u64),
                Some(u64::from(G600_COLLECTION.usage_id))
            );
            let rules = entry
                .get("frame_rules")
                .and_then(Value::as_array)
                .expect("G600 frame rules");
            assert_eq!(rules.len(), G600_FRAME_RULES.len(), "frame rule count");
            for (rule, documented) in rules.iter().zip(G600_FRAME_RULES) {
                assert_eq!(
                    rule.get("report").and_then(Value::as_u64),
                    Some(u64::from(documented.report_id)),
                    "report id {}",
                    documented.report_id
                );
                let fixture_len = rule.get("length").and_then(Value::as_u64);
                assert_eq!(
                    fixture_len,
                    documented.length.map(|length| length as u64),
                    "length of report {}",
                    documented.report_id
                );
                assert_eq!(
                    rule.get("meaning").and_then(Value::as_str),
                    Some(documented.meaning),
                    "meaning of report {}",
                    documented.report_id
                );
            }
        } else {
            assert_eq!(
                entry.get("identity"),
                Some(&Value::Null),
                "{}: unconfirmed devices must not claim an identity",
                model.id()
            );
            assert!(
                entry
                    .get("frame_rules")
                    .and_then(Value::as_array)
                    .is_some_and(Vec::is_empty),
                "{}: unconfirmed devices must not claim frame rules",
                model.id()
            );
        }
    }
}

#[test]
fn skeleton_detects_only_the_g600_collection() {
    // Confirmed G600 vendor collection (registry identity).
    assert_eq!(
        detect(0x046d, 0xc24a, 0xff80, 0x0080),
        Some(LegacyDevice::G600)
    );
    // G602 is known only through its bundled Nano receiver, never the device.
    assert_eq!(detect(0x046d, 0xc537, 0x0001, 0x0002), None);
    // Nothing else has a confirmed identity in this repository.
    assert_eq!(detect(0x046d, 0xc24d, 0xff00, 0x0001), None);
}

#[test]
fn g600_frame_parser_always_agrees_with_the_fixture_rules() {
    let fixture = fixture();
    let rules = device(&fixture, "g600")
        .get("frame_rules")
        .and_then(Value::as_array)
        .expect("G600 frame rules");
    for rule in rules {
        let report = u8::try_from(
            rule.get("report")
                .and_then(Value::as_u64)
                .expect("report id"),
        )
        .expect("u8 report id");
        let length = rule.get("length").and_then(Value::as_u64);
        // The documented length, when present, is the only valid payload.
        let payload = vec![0u8; length.map_or(0, |len| usize::try_from(len).expect("len"))];
        let parsed = parse_g600_frame(report, &payload);
        match length {
            Some(154) => assert_eq!(
                parsed,
                Ok(G600Frame::OnboardProfile {
                    index: report - 0xf2
                })
            ),
            Some(other) => assert!(
                parsed.is_err(),
                "report {report:#x}: unexpected length {other} must not parse"
            ),
            None => assert!(
                parsed.is_ok(),
                "report {report:#x}: length-free frame must parse"
            ),
        }
        // A wrong-length payload must never parse when a length is documented.
        if length.is_some() {
            assert!(
                parse_g600_frame(report, &[0u8; 10]).is_err(),
                "report {report:#x}: short payload rejected"
            );
        }
    }
}

#[test]
fn fixture_hypothesis_notes_agree_with_the_code() {
    let fixture = fixture();
    for entry in fixture
        .get("devices")
        .and_then(Value::as_array)
        .expect("devices array")
    {
        let id = entry.get("id").and_then(Value::as_str).expect("id");
        let device = LegacyDevice::from_id(id).unwrap_or_else(|| panic!("unknown id {id}"));
        match device.hypothesis() {
            Some(note) => {
                assert!(
                    note.starts_with("[hypothesis]"),
                    "{id}: code note must be an explicit [hypothesis]"
                );
                assert_eq!(
                    entry.get("hypothesis").and_then(Value::as_str),
                    Some(note),
                    "{id}: fixture and code hypothesis notes must agree exactly"
                );
            }
            None => assert!(
                entry.get("hypothesis").is_none(),
                "{id}: a confirmed device must not carry a fixture hypothesis"
            ),
        }
    }
}
