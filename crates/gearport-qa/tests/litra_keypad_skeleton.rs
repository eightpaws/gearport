//! 0.3 skeleton stand: the `fixtures/raw-hid/litra-keypad-0.3` fixture must
//! agree exactly with the `gearport_device_registry::category` skeleton and
//! the identity tables it looks up, and the fixture itself must not smuggle
//! in unconfirmed identities.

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

use gearport_device_registry::LOGITECH_VENDOR_ID;
use gearport_device_registry::category::{Category, Detected, detect};
use gearport_device_registry::keypad::KEYPADS;
use gearport_device_registry::litra::LITRA_DEVICES;
use serde_json::Value;

const FIXTURE: &str = "fixtures/raw-hid/litra-keypad-0.3/records.json";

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

fn devices(fixture: &Value) -> &[Value] {
    fixture
        .get("devices")
        .and_then(Value::as_array)
        .expect("devices array")
}

fn device<'a>(fixture: &'a Value, id: &str) -> &'a Value {
    devices(fixture)
        .iter()
        .find(|entry| entry.get("id").and_then(Value::as_str) == Some(id))
        .unwrap_or_else(|| panic!("fixture has no {id} entry"))
}

fn device_by_name<'a>(fixture: &'a Value, name: &str) -> &'a Value {
    devices(fixture)
        .iter()
        .find(|entry| entry.get("name").and_then(Value::as_str) == Some(name))
        .unwrap_or_else(|| panic!("fixture has no {name} entry"))
}

fn u16_field(value: &Value, field: &str) -> u16 {
    u16::try_from(
        value
            .get(field)
            .and_then(Value::as_u64)
            .unwrap_or_else(|| panic!("identity {field}")),
    )
    .unwrap_or_else(|_| panic!("{field} does not fit u16"))
}

#[test]
fn the_fixture_claims_only_table_identities() {
    let fixture = fixture();
    assert_eq!(
        fixture.get("schema_version").and_then(Value::as_u64),
        Some(1),
        "schema version"
    );
    // Every USB identity the fixture claims must be one the tables claim -
    // the fixture may not invent a product the registry does not know. The
    // one extra entry is the explicit no-data stub.
    let identities: Vec<(u16, u16)> = devices(&fixture)
        .iter()
        .filter_map(|entry| {
            let identity = entry.get("identity")?;
            if identity.is_null() {
                return None;
            }
            Some((
                u16_field(identity, "vendor_id"),
                u16_field(identity, "product_id"),
            ))
        })
        .collect();
    assert_eq!(
        identities.len(),
        LITRA_DEVICES.len() + KEYPADS.len(),
        "one confirmed identity per table entry"
    );
    assert_eq!(
        devices(&fixture).len(),
        LITRA_DEVICES.len() + KEYPADS.len() + 1,
        "the no-data stub rides alongside"
    );
    for (vendor_id, product_id) in &identities {
        let detected = detect(*vendor_id, *product_id)
            .unwrap_or_else(|| panic!("{vendor_id:04x}:{product_id:04x} is not a table identity"));
        assert!(
            *vendor_id == LOGITECH_VENDOR_ID,
            "{detected:?} leaked in for a foreign vendor"
        );
    }
}

#[test]
fn every_table_identity_appears_in_the_fixture_with_its_category_and_name() {
    let fixture = fixture();
    for litra in LITRA_DEVICES {
        let entry = device_by_name(&fixture, litra.model.name());
        assert_eq!(entry.get("category").and_then(Value::as_str), Some("light"));
        assert_eq!(
            entry.get("evidence").and_then(Value::as_str),
            Some("confirmed-registry")
        );
        let identity = entry.get("identity").expect("litra identity");
        assert_eq!(u16_field(identity, "vendor_id"), LOGITECH_VENDOR_ID);
        assert_eq!(u16_field(identity, "product_id"), litra.product_id);
    }
    for keypad in KEYPADS {
        let entry = device_by_name(&fixture, keypad.name);
        assert_eq!(
            entry.get("category").and_then(Value::as_str),
            Some("keypad")
        );
        assert_eq!(
            entry.get("evidence").and_then(Value::as_str),
            Some("confirmed-registry")
        );
        let identity = entry.get("identity").expect("keypad identity");
        assert_eq!(u16_field(identity, "vendor_id"), keypad.vendor_id);
        assert_eq!(u16_field(identity, "product_id"), keypad.product_id);
    }
}

#[test]
fn the_skeleton_detects_every_table_identity_and_nothing_else() {
    for litra in LITRA_DEVICES {
        assert_eq!(
            detect(LOGITECH_VENDOR_ID, litra.product_id),
            Some(Detected {
                category: Category::Light,
                name: litra.model.name(),
            })
        );
    }
    for keypad in KEYPADS {
        assert_eq!(
            detect(LOGITECH_VENDOR_ID, keypad.product_id),
            Some(Detected {
                category: Category::Keypad,
                name: keypad.name,
            })
        );
    }
    // A PID no table lists, and a foreign vendor, are never claimed.
    assert_eq!(detect(LOGITECH_VENDOR_ID, 0xc902), None);
    assert_eq!(detect(0x1234, 0xc900), None);
}

#[test]
fn the_hypothesis_console_entry_stays_unconfirmed() {
    let fixture = fixture();
    let entry = device(&fixture, "programmable-controller-console");
    assert_eq!(entry.get("identity"), Some(&Value::Null));
    assert_eq!(entry.get("category"), Some(&Value::Null));
    assert_eq!(entry.get("control"), Some(&Value::Null));
    assert!(
        entry
            .get("note")
            .and_then(Value::as_str)
            .is_some_and(|note| note.contains("[hypothesis]")),
        "the console entry must carry the [hypothesis] marker"
    );
}

#[test]
fn the_fixture_control_agrees_with_the_detected_verdict() {
    let fixture = fixture();
    // Every confirmed identity carries the control verdict `detect` gives it
    // (Control::as_str); the no-data stub carries none.
    for entry in devices(&fixture) {
        let control = entry.get("control");
        match entry.get("identity") {
            None | Some(Value::Null) => {
                assert_eq!(control, Some(&Value::Null));
            }
            Some(identity) => {
                let detected = detect(
                    u16_field(identity, "vendor_id"),
                    u16_field(identity, "product_id"),
                )
                .expect("the fixture claims a table identity");
                assert_eq!(
                    control.and_then(Value::as_str),
                    Some(detected.control().as_str()),
                    "control verdict of {:?}",
                    entry.get("id")
                );
            }
        }
    }
}
