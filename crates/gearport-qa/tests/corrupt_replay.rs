//! WP1 (wave23/w8): corrupt-replay sweep over the whole QA corpus.
//!
//! The QA stand already replays the required specimens individually.
//! This file extends the contract to the corpus as a whole and to its
//! damage resistance:
//!
//! 1. every specimen under `fixtures/devices` loads through the strict
//!    corpus boundary and replays self-consistently;
//! 2. corrupted requests never produce responses the cassette never
//!    recorded: a damaged request either misses its match or is answered
//!    with a payload byte-identical to a recorded response;
//! 3. corrupted fixture files (scribbled and truncated manifest, scribbled
//!    case, missing manifest) fail the strict loader with a typed
//!    `LoadError` and never panic.

#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test file is its own test-only crate"
)]
#![expect(
    clippy::expect_used,
    reason = "corpus helpers sit outside any `#[test]` fn, where `allow-expect-in-tests` cannot see them"
)]

use std::fs;
use std::path::Path;

use gearport_qa::{
    CassetteReplay, ReplayOutcome, corpus_ids, fixture_dir, load_fixture, replay_fixture,
};
use openlogi_fixture::fs::Fixture;

/// One specimen of the corpus, used by the loader-damage shapes.
const SPECIMEN: &str = "g502-x-lightspeed-001";

/// Copies one fixture directory under a scratch root, keeping the
/// specimen directory name (the loader ties the manifest id to the
/// directory name).
fn copy_tree(source: &Path, target: &Path) {
    fs::create_dir_all(target).expect("scratch directory must be creatable");
    for entry in fs::read_dir(source).expect("fixture directory must be readable") {
        let entry = entry.expect("directory entry must be listable");
        let path = entry.path();
        let target = target.join(entry.file_name());
        if entry
            .file_type()
            .expect("file type must be readable")
            .is_dir()
        {
            copy_tree(&path, &target);
        } else {
            fs::copy(&path, &target).expect("fixture assets must copy");
        }
    }
}

/// Opens one per-shape scratch root, clearing any stale state first.
fn scratch_root(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("scratch root must be creatable");
    root
}

/// Replaces the first byte of a file with `X`, breaking its JSON
/// structure at the very first character.
fn scribble_first_byte(path: &Path) {
    let mut bytes = fs::read(path).expect("corruption target must be readable");
    let first = bytes.first_mut().expect("fixture assets are non-empty");
    *first = b'X';
    fs::write(path, bytes).expect("corrupted asset must be writable");
}

/// One specimen plant for every loader-damage shape: a fresh copy of
/// the corpus specimen under a scratch root.
fn plant(name: &str) -> std::path::PathBuf {
    let specimen = scratch_root(name).join(SPECIMEN);
    copy_tree(&fixture_dir(SPECIMEN), &specimen);
    specimen
}

#[test]
fn every_devices_specimen_loads_and_replays() {
    let ids = corpus_ids();
    assert!(
        !ids.is_empty(),
        "the fixtures/devices corpus must not be empty: {ids:?}"
    );
    for id in &ids {
        let fixture = load_fixture(id).unwrap_or_else(|error| panic!("{id}: {error}"));
        // g710-001 is the profile-only raw-HID specimen: its cassettes
        // live outside the corpus, so it legitimately declares none.
        replay_fixture(&fixture).unwrap_or_else(|error| panic!("{id}: {error}"));
    }
}

#[test]
fn corrupted_requests_never_answer_with_unrecorded_responses() {
    for id in corpus_ids() {
        let fixture = load_fixture(&id).unwrap_or_else(|error| panic!("{id}: {error}"));
        for cassette in fixture.cassettes() {
            for exchange in &cassette.exchanges {
                // Three damage shapes per recorded request: the report id
                // byte, one mid-payload byte, and the last byte.
                let shapes: [(usize, u8); 3] = [
                    (0, 0xff),
                    (1, 0xff),
                    (exchange.request.len().saturating_sub(1), 0xff),
                ];
                for (position, mask) in shapes {
                    let mut corrupted = exchange.request.clone();
                    if corrupted.is_empty() {
                        corrupted.push(mask);
                    } else {
                        let index = position.min(corrupted.len() - 1);
                        corrupted[index] ^= mask;
                    }
                    let mut replay = CassetteReplay::new(cassette);
                    match replay.send(&corrupted) {
                        ReplayOutcome::NoMatch => {}
                        ReplayOutcome::Response(payload) => {
                            // The matcher may only answer from a recorded
                            // exchange: any payload the cassette never
                            // recorded would be a forged response.
                            assert!(
                                cassette
                                    .exchanges
                                    .iter()
                                    .any(|entry| entry.response.as_deref() == payload),
                                "{id}/{}: a corrupted request returned an unrecorded response",
                                cassette.name
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn corrupted_fixture_files_are_rejected_without_panic() {
    // Shape 1: a scribbled first byte in the manifest.
    let specimen = plant("gearport-qa-corrupt-manifest");
    scribble_first_byte(&specimen.join("manifest.json"));
    let error = Fixture::load(&specimen)
        .expect_err("a scribbled manifest must not load")
        .to_string();
    assert!(
        error.contains("manifest.json"),
        "damage must name the broken asset: {error}"
    );

    // Shape 2: the manifest truncated to zero bytes.
    let specimen = plant("gearport-qa-corrupt-truncated");
    fs::write(specimen.join("manifest.json"), []).expect("truncated manifest must be writable");
    let error = Fixture::load(&specimen)
        .expect_err("a truncated manifest must not load")
        .to_string();
    assert!(
        error.contains("manifest.json"),
        "damage must name the broken asset: {error}"
    );

    // Shape 3: a scribbled case file.
    let specimen = plant("gearport-qa-corrupt-case");
    let case = fs::read_dir(specimen.join("cases"))
        .expect("case directory must be listable")
        .next()
        .expect("specimen declares at least one case")
        .expect("case entry must be listable")
        .path();
    scribble_first_byte(&case);
    let error = Fixture::load(&specimen)
        .expect_err("a scribbled case must not load")
        .to_string();
    assert!(
        error.contains("cases"),
        "damage must name the broken asset: {error}"
    );

    // Shape 4: the manifest removed entirely.
    let specimen = plant("gearport-qa-corrupt-missing");
    fs::remove_file(specimen.join("manifest.json")).expect("manifest removal must succeed");
    let error = Fixture::load(&specimen)
        .expect_err("a missing manifest must not load")
        .to_string();
    assert!(
        error.contains("manifest.json"),
        "damage must name the missing asset: {error}"
    );
}
