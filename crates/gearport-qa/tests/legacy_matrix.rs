//! 0.3 detection matrix (wave39): the fixture's evidence labels, identities
//! and the registry-backed `detect()` must agree device by device, and every
//! unconfirmed fixture entry must refuse the frames presented to it even
//! where the fixture documents rules for a different device.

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
    G600_COLLECTION, G600_FRAME_RULES, G600_PROFILE_LEN, LegacyDevice, detect, g602_receiver,
    g602_receiver_registered, parse_frame,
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

fn devices(fixture: &Value) -> Vec<&Value> {
    fixture
        .get("devices")
        .and_then(Value::as_array)
        .expect("devices array")
        .iter()
        .collect()
}

#[test]
fn fixture_evidence_labels_agree_with_the_code() {
    // The fixture labels each entry with the evidence level the code
    // publishes for it: confirmed registry, receiver-only, or no data.
    let fixture = fixture();
    for entry in devices(&fixture) {
        let id = entry.get("id").and_then(Value::as_str).expect("id");
        let device = LegacyDevice::from_id(id).expect("fixture device");
        let evidence = entry
            .get("evidence")
            .and_then(Value::as_str)
            .expect("evidence");
        match device {
            LegacyDevice::G600 => assert_eq!(
                evidence, "confirmed-registry",
                "{id}: the only confirmed device"
            ),
            LegacyDevice::G602 => assert_eq!(
                evidence, "receiver-only",
                "{id}: only the bundled receiver is registered"
            ),
            _ => assert_eq!(evidence, "no-data", "{id}: no data in this repository"),
        }
    }
}

#[test]
fn each_fixture_identity_detects_as_its_own_device() {
    // A fixture identity that matches the collection must detect as its
    // device through the same table the code publishes; the G600 registry
    // tuple is checked directly against the crate re-export as well.
    let fixture = fixture();
    for entry in devices(&fixture) {
        let id = entry.get("id").and_then(Value::as_str).expect("id");
        let device = LegacyDevice::from_id(id).expect("fixture device");
        match entry.get("identity") {
            None | Some(Value::Null) => {}
            Some(identity) => {
                assert!(
                    device.confirmed(),
                    "{id}: identity without a confirmed device"
                );
                let u16_field = |name: &str| -> u16 {
                    u16::try_from(
                        identity
                            .get(name)
                            .and_then(Value::as_u64)
                            .unwrap_or_else(|| panic!("{id}: {name}")),
                    )
                    .unwrap_or_else(|_| panic!("{id}: {name} does not fit u16"))
                };
                assert_eq!(
                    detect(
                        u16_field("vendor_id"),
                        u16_field("product_id"),
                        u16_field("usage_page"),
                        u16_field("usage_id")
                    ),
                    Some(device),
                    "{id}: the fixture identity must detect as the device"
                );
            }
        }
    }
    // The registry tuple the crate re-exports must detect as G600.
    assert_eq!(
        detect(
            G600_COLLECTION.vendor_id,
            G600_COLLECTION.product_id,
            G600_COLLECTION.usage_page,
            G600_COLLECTION.usage_id
        ),
        Some(LegacyDevice::G600)
    );
    // The receiver identity is not a device: detect stays silent.
    assert!(g602_receiver_registered());
    assert_eq!(detect(0x046d, 0xc537, 0x0001, 0x0002), None);
}

#[test]
fn unconfirmed_fixture_devices_refuse_the_confirmed_frame_space() {
    // The G600's documented rules are the frame space other devices must
    // not borrow: a documented report, under any payload shape, presented
    // to an unconfirmed device refuses rather than decodes.
    let fixture = fixture();
    let reports: Vec<u8> = G600_FRAME_RULES.iter().map(|rule| rule.report_id).collect();
    assert!(!reports.is_empty(), "the G600 rules must exist");
    let shapes: [&[u8]; 3] = [&[], &[0x5a; 8], &[0xa5; G600_PROFILE_LEN]];
    for entry in devices(&fixture) {
        let id = entry.get("id").and_then(Value::as_str).expect("id");
        let device = LegacyDevice::from_id(id).expect("fixture device");
        if device.confirmed() {
            continue;
        }
        assert!(
            matches!(entry.get("identity"), None | Some(Value::Null)),
            "{id}: an unconfirmed device must not claim an identity"
        );
        for &report in &reports {
            for payload in shapes {
                assert!(matches!(
                    parse_frame(device, report, payload),
                    Err(LegacyError::UnconfirmedDevice { device: refused, code })
                        if refused == device.id() && code == report
                ));
            }
        }
    }
}

#[test]
fn the_g602_receiver_descriptor_matches_the_registry_entry() {
    let receiver = g602_receiver().expect("the G602 receiver must be registered");
    assert_eq!(receiver.vendor_id, 0x046d);
    assert_eq!(receiver.product_id, 0xc537);
    // A receiver identity is a pairing fact, never a device collection.
    assert_eq!(detect(0x046d, 0xc537, 0x0001, 0x0002), None);
    // The fixture names the receiver within the g602 note, and the code
    // agrees: receiver-only evidence, no device identity.
    let fixture = fixture();
    let entry = fixture
        .get("devices")
        .and_then(Value::as_array)
        .expect("devices array")
        .iter()
        .find(|entry| entry.get("id").and_then(Value::as_str) == Some("g602"))
        .expect("g602 entry");
    assert!(
        entry
            .get("hypothesis")
            .and_then(Value::as_str)
            .is_some_and(|note| note.contains("046d:c537")),
        "the g602 note must name the receiver id"
    );
}
