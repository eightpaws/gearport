//! 0.3 evidence dossier cross-check (wave40): every `evidence_facts` entry
//! in `fixtures/raw-hid/legacy-0.3/records.json` must agree with the
//! `LegacyDevice::evidence()` dossier of the same device, statement by
//! statement, source by source. Facts never upgrade the verdict: the
//! dossier's `confirmed` flag must still match [`LegacyDevice::confirmed`].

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

use gearport_legacy::legacy::{DeviceEvidence, LegacyDevice};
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
fn fixture_evidence_facts_agree_with_the_dossiers() {
    let fixture = fixture();
    for entry in fixture
        .get("devices")
        .and_then(Value::as_array)
        .expect("devices array")
    {
        let id = entry.get("id").and_then(Value::as_str).expect("id");
        let model = LegacyDevice::from_id(id).expect("known device");
        let dossier = model.evidence();
        assert!(
            !dossier.device_id.is_empty(),
            "{id}: the dossier must carry the device id"
        );
        let facts = entry
            .get("evidence_facts")
            .and_then(Value::as_array)
            .unwrap_or_else(|| panic!("{id}: evidence_facts array required"));
        assert_eq!(
            facts.len(),
            dossier.facts.len(),
            "{id}: fixture fact count must match the dossier"
        );
        for (fact, documented) in facts.iter().zip(dossier.facts) {
            let statement = fact
                .get("statement")
                .and_then(Value::as_str)
                .expect("statement");
            let source = fact.get("source").and_then(Value::as_str).expect("source");
            assert_eq!(
                statement, documented.statement,
                "{id}: statement must agree with the dossier"
            );
            assert_eq!(
                source, documented.source,
                "{id}: source must agree with the dossier"
            );
        }
    }
}

#[test]
fn g110_and_g500_dossiers_carry_no_facts_at_all() {
    // The no-data devices: the fixture and the dossier must both stay empty.
    let fixture = fixture();
    for id in ["g110", "g500"] {
        let model = LegacyDevice::from_id(id).expect("known device");
        let dossier = model.evidence();
        assert!(!dossier.confirmed, "{id}: not confirmed");
        assert!(dossier.facts.is_empty(), "{id}: no observed facts");
        let facts = device(&fixture, id)
            .get("evidence_facts")
            .and_then(Value::as_array)
            .expect("evidence_facts");
        assert!(facts.is_empty(), "{id}: the fixture must carry no facts");
    }
}

#[test]
fn every_dossier_fact_source_is_a_repository_path() {
    // Every fact must name a file inside the repository; a fact that points
    // outside cannot be checked against evidence and must not pass.
    let fixture = fixture();
    for entry in fixture
        .get("devices")
        .and_then(Value::as_array)
        .expect("devices array")
    {
        let id = entry.get("id").and_then(Value::as_str).expect("id");
        let model = LegacyDevice::from_id(id).expect("known device");
        let dossier: DeviceEvidence = model.evidence();
        for fact in dossier.facts {
            assert!(
                fact.source.starts_with("crates/"),
                "{id}: fact source {:?} must be a repository path",
                fact.source
            );
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .and_then(std::path::Path::parent)
                .expect("workspace root")
                .join(fact.source);
            assert!(
                path.is_file(),
                "{id}: fact source {:?} does not exist in the repository",
                fact.source
            );
        }
    }
}

#[test]
fn the_dossier_never_upgrades_an_unconfirmed_device() {
    // Evidence anatomy is descriptive: only `confirmed` gates decoding.
    for model in LegacyDevice::ALL {
        let dossier = model.evidence();
        assert_eq!(
            dossier.confirmed,
            model.confirmed(),
            "{}: dossier verdict must match the decoding gate",
            model.id()
        );
        if dossier.confirmed {
            assert_eq!(model.id(), "g600", "G600 is the only confirmed device");
            assert!(
                dossier.hypothesis.is_none(),
                "confirmed devices need no [hypothesis]"
            );
        } else {
            assert!(
                dossier
                    .hypothesis
                    .is_some_and(|note| note.starts_with("[hypothesis]")),
                "{} must carry an explicit [hypothesis]",
                model.id()
            );
        }
    }
}

#[test]
fn g602_dossier_names_the_receiver_and_the_wpid_observation() {
    let dossier = LegacyDevice::G602.evidence();
    assert!(
        !dossier.confirmed,
        "the receiver and the wpid observation do not confirm the device"
    );
    assert!(
        dossier
            .facts
            .iter()
            .any(|fact| fact.source == "crates/gearport-device-registry/src/receiver.rs"),
        "the G602 dossier must name the receiver table"
    );
    assert!(
        dossier
            .facts
            .iter()
            .any(|fact| fact.source == "crates/gearport-device/src/write/dpi.rs"),
        "the G602 dossier must name the write-layer observation"
    );
    assert!(
        dossier
            .facts
            .iter()
            .any(|fact| fact.statement.contains("402c")),
        "the G602 dossier must record the wpid 0x402c observation"
    );
}

#[test]
fn g700_dossier_records_the_hidpp10_observation_only() {
    let dossier = LegacyDevice::G700.evidence();
    assert!(!dossier.confirmed, "the observation is not a confirmation");
    assert!(
        dossier
            .facts
            .iter()
            .any(|fact| fact.source == "crates/gearport-device/src/inventory/tests/cache.rs"),
        "the G700 dossier must name the inventory observation"
    );
    assert!(
        !dossier.requires.is_empty(),
        "the G700 still requires a probe and a registry entry"
    );
}
