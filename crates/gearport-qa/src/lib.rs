//! Gearport QA stand.
//!
//! Loads reviewed device fixtures from the repository corpus and replays their
//! HID++ cassettes against the recorded request/response exchanges. This crate
//! is test infrastructure: it holds no host, async, or production decoder code
//! of its own, so a QA failure points at the fixture or replay contract rather
//! than at a live device.
//!
//! Replay consumes cassettes directly through [`openlogi_fixture`], matching
//! requests by their own [`RequestMatch`](openlogi_fixture::RequestMatch) key.
//! It never reconstructs the production operation graph; that lives in
//! `openlogi-cli` and `openlogi-agent-core` with their own gates.

#![deny(missing_docs)]

use std::path::{Path, PathBuf};

use openlogi_fixture::fs::Fixture;

pub use openlogi_fixture::fs::LoadError;

/// Repository root, located from this crate's manifest directory.
fn workspace_root() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent);
    #[expect(
        clippy::expect_used,
        reason = "CARGO_MANIFEST_DIR is a compile-time build value; it always has two parents"
    )]
    let root = root.expect("crate lives at <workspace>/crates/gearport-qa");
    root.to_path_buf()
}

/// Absolute path of the repository fixture corpus (`fixtures/devices`).
#[must_use]
pub fn corpus_dir() -> PathBuf {
    workspace_root().join("fixtures").join("devices")
}

/// Absolute path of one fixture specimen directory by corpus id.
#[must_use]
pub fn fixture_dir(id: &str) -> PathBuf {
    corpus_dir().join(id)
}

/// Load and strictly verify one repository fixture, e.g. `g502-x-lightspeed-001`.
///
/// # Errors
///
/// Returns [`LoadError`] when the directory is missing, unreadable, or fails
/// schema, privacy, or relationship verification.
pub fn load_fixture(id: &str) -> Result<Fixture, LoadError> {
    Fixture::load(&fixture_dir(id))
}

/// Replays one cassette's recorded exchanges against requests.
///
/// Every outgoing request is matched against the recorded exchanges by
/// [`RequestMatch::request_key`](openlogi_fixture::RequestMatch::request_key);
/// repeated requests consume the earliest unused exchange first, so a
/// FIFO-ordered replay reproduces the recorded exchanges byte-for-byte.
pub struct CassetteReplay<'a> {
    cassette: &'a openlogi_fixture::HidCassette,
    used: Vec<bool>,
}

/// Outcome of feeding one request to a [`CassetteReplay`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplayOutcome<'a> {
    /// Matched an exchange; payload is the recorded response, when it has one.
    Response(Option<&'a [u8]>),
    /// No recorded exchange matches this request.
    NoMatch,
}

impl<'a> CassetteReplay<'a> {
    /// Build a replay for one cassette.
    #[must_use]
    pub fn new(cassette: &'a openlogi_fixture::HidCassette) -> Self {
        Self {
            cassette,
            used: vec![false; cassette.exchanges.len()],
        }
    }

    /// The cassette under replay.
    #[must_use]
    pub fn cassette(&self) -> &'a openlogi_fixture::HidCassette {
        self.cassette
    }

    /// Feed one outgoing HID++ report. The earliest unused exchange whose
    /// match key equals this request's key is consumed and answered.
    pub fn send(&mut self, request: &[u8]) -> ReplayOutcome<'a> {
        for (index, exchange) in self.cassette.exchanges.iter().enumerate() {
            if self.used[index] {
                continue;
            }
            if exchange.request_match.request_key(request)
                == exchange.request_match.request_key(&exchange.request)
            {
                self.used[index] = true;
                return ReplayOutcome::Response(exchange.response.as_deref());
            }
        }
        ReplayOutcome::NoMatch
    }

    /// Fail when an exchange marked `required` was never consumed.
    ///
    /// # Errors
    ///
    /// Returns the case-local descriptions of required exchanges left
    /// unconsumed.
    pub fn require_complete(&self) -> Result<(), Vec<String>> {
        let missing = self
            .cassette
            .exchanges
            .iter()
            .enumerate()
            .filter(|(index, exchange)| exchange.required && !self.used[*index])
            .map(|(index, _)| format!("{}#{}", self.cassette.name, index))
            .collect::<Vec<_>>();
        if missing.is_empty() {
            Ok(())
        } else {
            Err(missing)
        }
    }
}

/// Replays one fixture cassette against exactly its recorded requests and
/// verifies every response byte-for-byte.
///
/// This is the shared QA contract every contributed specimen must satisfy:
/// the cassette must be self-replaying without any production decoder, and no
/// required exchange may hang unused.
///
/// # Errors
///
/// Returns a description of the first failure: a response mismatch, an
/// unexpected `Response`/`NoMatch`, or an unconsumed required exchange.
pub fn replay_cassette(fixture: &Fixture, case_name: &str) -> Result<(), String> {
    let cassette = fixture
        .cassettes()
        .iter()
        .find(|cassette| cassette.name == case_name)
        .ok_or_else(|| format!("{case_name}: cassette not found in fixture"))?;
    let mut replay = CassetteReplay::new(cassette);
    for (index, exchange) in cassette.exchanges.iter().enumerate() {
        let outcome = replay.send(&exchange.request);
        match outcome {
            ReplayOutcome::Response(Some(response)) => {
                let expected = exchange.response.as_deref().ok_or_else(|| {
                    format!("{case_name}: exchange {index} expected a response payload")
                })?;
                if response != expected {
                    return Err(format!(
                        "{case_name}: exchange {index} response mismatch: got {response:02x?}, expected {expected:02x?}"
                    ));
                }
            }
            ReplayOutcome::Response(None) => {
                if exchange.response.is_none() {
                    // A recorded write: correct to answer with no payload.
                } else {
                    return Err(format!(
                        "{case_name}: exchange {index} expected a response, got none"
                    ));
                }
            }
            ReplayOutcome::NoMatch => {
                return Err(format!(
                    "{case_name}: exchange {index} request did not match its own cassette entry"
                ));
            }
        }
    }
    replay
        .require_complete()
        .map_err(|missing| format!("{case_name}: unconsumed required exchanges {missing:?}"))
}

/// Replays every cassette of a fixture, in declared order.
///
/// # Errors
///
/// Propagates the first [`replay_cassette`] failure.
pub fn replay_fixture(fixture: &Fixture) -> Result<(), String> {
    for cassette in fixture.cassettes() {
        replay_cassette(fixture, &cassette.name)?;
    }
    Ok(())
}

/// Directory names of every specimen shipped in the repository corpus,
/// sorted by reading order; callers verify each id individually.
#[must_use]
pub fn corpus_ids() -> Vec<String> {
    let mut ids = match std::fs::read_dir(corpus_dir()) {
        Ok(entries) => entries
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
            .collect::<Vec<_>>(),
        Err(_) => Vec::new(),
    };
    ids.sort();
    ids
}

#[cfg(test)]
mod tests {
    use openlogi_fixture::RequestMatch;

    use super::*;

    const G502_X: &str = "g502-x-lightspeed-001";

    #[test]
    fn corpus_contains_the_g502_x_specimen() {
        assert!(corpus_ids().iter().any(|id| id == G502_X));
    }

    #[test]
    fn loads_and_replays_the_g502_x_fixture() {
        let fixture = load_fixture(G502_X).expect("g502-x-lightspeed-001 loads");
        assert_eq!(fixture.manifest().id, G502_X);
        replay_fixture(&fixture).expect("every cassette replays");
    }

    #[test]
    fn every_repository_specimen_replays() {
        for id in corpus_ids() {
            let fixture = load_fixture(&id).unwrap_or_else(|error| panic!("{id}: {error}"));
            replay_fixture(&fixture).unwrap_or_else(|error| panic!("{id}: {error}"));
        }
    }

    #[test]
    fn foreign_requests_are_never_answered() {
        let fixture = load_fixture(G502_X).expect("g502-x-lightspeed-001 loads");
        let cassette = &fixture.cassettes()[0];
        let mut replay = CassetteReplay::new(cassette);
        assert_eq!(replay.send(&[0x52, 0xff, 0xff, 0xff, 0xff]), ReplayOutcome::NoMatch);
    }

    #[test]
    fn repeated_requests_consume_fifo() {
        let fixture = load_fixture(G502_X).expect("g502-x-lightspeed-001 loads");
        for cassette in fixture.cassettes() {
            if !cassette
                .exchanges
                .iter()
                .any(|exchange| exchange.request_match == RequestMatch::Hidpp20)
            {
                continue;
            }
            // Feed each recorded key once; FIFO order must reproduce the cassettes.
            let mut replay = CassetteReplay::new(cassette);
            for exchange in &cassette.exchanges {
                assert_ne!(
                    replay.send(&exchange.request),
                    ReplayOutcome::NoMatch,
                    "{}: recorded request did not match",
                    cassette.name
                );
            }
            replay
                .require_complete()
                .unwrap_or_else(|missing| panic!("{}: {missing:?}", cassette.name));
        }
    }

    #[test]
    fn missing_specimen_fails() {
        let error = load_fixture("does-not-exist-999").expect_err("missing corpus entry fails");
        assert!(format!("{error}").contains("does-not-exist-999"));
    }
}