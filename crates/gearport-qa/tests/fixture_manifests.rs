//! WP1 (wave14/w10): every repository fixture under `fixtures/devices` must
//! load through the strict corpus boundary and carry a manifest that agrees
//! with its profile and cassettes. This stand checks the required specimens
//! (g502-x-lightspeed-001, g512-001, g710-001) plus the whole corpus list.

#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test file is its own test-only crate"
)]

use gearport_qa::{corpus_ids, load_fixture, replay_fixture};
use openlogi_fixture::FIXTURE_SCHEMA_VERSION;

/// One specimen required by the QA contract, with what its manifest must state.
const REQUIRED_SPECIMENS: [(&str, &str); 3] = [
    ("g502-x-lightspeed-001", "g502-x-lightspeed-001-profile"),
    ("g512-001", "g512-001-profile"),
    ("g710-001", "g710-001-profile"),
];

#[test]
fn every_required_specimen_loads_and_replays() {
    let ids = corpus_ids();
    for (id, _) in REQUIRED_SPECIMENS {
        assert!(
            ids.iter().any(|listed| listed == id),
            "{id} missing from corpus"
        );
        let fixture = load_fixture(id).unwrap_or_else(|error| panic!("{id}: {error}"));
        replay_fixture(&fixture).unwrap_or_else(|error| panic!("{id}: {error}"));
    }
}

#[test]
fn required_specimen_manifests_agree_with_their_assets() {
    for (id, profile_id) in REQUIRED_SPECIMENS {
        let fixture = load_fixture(id).unwrap_or_else(|error| panic!("{id}: {error}"));
        let manifest = &fixture.manifest();
        let schema_version = &manifest.schema_version;
        assert_eq!(
            schema_version, &FIXTURE_SCHEMA_VERSION,
            "{id}: schema version"
        );
        assert_eq!(&manifest.id, id, "{id}: manifest id");
        let profile = &fixture.profile();
        assert_eq!(
            &manifest.profile_id, profile_id,
            "{id}: manifest profile_id"
        );
        assert_eq!(&profile.id, &manifest.profile_id, "{id}: profile id");
        assert_eq!(
            profile.schema_version, *schema_version,
            "{id}: profile schema version"
        );
        assert!(
            !manifest.identity_ledger.is_empty(),
            "{id}: identity ledger"
        );
        assert_eq!(
            fixture.cassettes().len(),
            manifest.cases.len(),
            "{id}: one cassette per declared case"
        );
        let mut expected: Vec<&str> = manifest
            .cases
            .iter()
            .map(|case| case.name.as_str())
            .collect();
        expected.sort_unstable();
        let mut actual: Vec<&str> = fixture
            .cassettes()
            .iter()
            .map(|cassette| cassette.name.as_str())
            .collect();
        actual.sort_unstable();
        assert_eq!(expected, actual, "{id}: case names match cassettes");
        for cassette in fixture.cassettes() {
            assert!(
                !cassette.exchanges.is_empty(),
                "{id}/{}: empty cassette",
                cassette.name
            );
        }
    }
}

#[test]
fn corpus_listing_contains_every_directory_specimen() {
    let ids = corpus_ids();
    assert!(
        ids.len() >= REQUIRED_SPECIMENS.len(),
        "corpus looks truncated: {ids:?}"
    );
    for id in REQUIRED_SPECIMENS {
        assert!(
            ids.iter().any(|listed| listed == id.0),
            "{:?} listed: {ids:?}",
            id.0
        );
    }
    let sorted = {
        let mut sorted = ids.clone();
        sorted.sort();
        sorted
    };
    assert_eq!(ids, sorted, "corpus_ids must be sorted");
}
