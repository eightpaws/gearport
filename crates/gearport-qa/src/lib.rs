//! Gearport QA stand.
//!
//! Loads reviewed device fixtures from the repository corpus and replays their
//! HID++ cassettes against the recorded request/response exchanges. This crate
//! is test infrastructure: it holds no host, async, or production decoder code
//! of its own, so a QA failure points at the fixture or replay contract rather
//! than at a live device.
//!
//! # Features
//!
//! - `corpus` (default) — strict loading of the repository fixture corpus
//!   under `fixtures/devices`, through the `gearport-fixture` `fs` feature.
//! - Without `corpus`, only the schema-only replay contracts remain: the
//!   crate builds `gearport-fixture` without file I/O, and the corpus-facing
//!   API disappears. The replay core (request matching, completion checks)
//!   stays available for pure property tests.
//!
//! Replay consumes cassettes directly through [`gearport_fixture`], matching
//! requests by their own [`RequestMatch`](gearport_fixture::RequestMatch) key.
//! It never reconstructs the production operation graph; that lives in
//! `gearport-cli` and `gearport-agent-core` with their own gates.

#![deny(missing_docs)]

pub mod differential;

// Randomized (fuzz) fixture/config parser checks: compiled only under
// `cargo test`, where the fixed-seed runner replays bounded cases.
#[cfg(test)]
mod fuzz;

use gearport_fixture::HidCassette;

/// Repository root, located from this crate's manifest directory.
#[cfg(feature = "corpus")]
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
#[cfg(feature = "corpus")]
#[must_use]
pub fn corpus_dir() -> PathBuf {
    workspace_root().join("fixtures").join("devices")
}

/// Absolute path of one fixture specimen directory by corpus id.
#[cfg(feature = "corpus")]
#[must_use]
pub fn fixture_dir(id: &str) -> PathBuf {
    corpus_dir().join(id)
}

/// Load and strictly verify one repository fixture, e.g. `g502-x-lightspeed-001`
/// or `g512-001`.
///
/// # Errors
///
/// Returns [`LoadError`] when the directory is missing, unreadable, or fails
/// schema, privacy, or relationship verification.
#[cfg(feature = "corpus")]
pub fn load_fixture(id: &str) -> Result<Fixture, LoadError> {
    Fixture::load(&fixture_dir(id))
}

/// Replays one cassette's recorded exchanges against requests.
///
/// Every outgoing request is matched against the recorded exchanges by
/// [`RequestMatch::request_key`](gearport_fixture::RequestMatch::request_key);
/// repeated requests consume the earliest unused exchange first, so a
/// FIFO-ordered replay reproduces the recorded exchanges byte-for-byte.
pub struct CassetteReplay<'a> {
    cassette: &'a HidCassette,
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
    pub fn new(cassette: &'a HidCassette) -> Self {
        Self {
            cassette,
            used: vec![false; cassette.exchanges.len()],
        }
    }

    /// The cassette under replay.
    #[must_use]
    pub fn cassette(&self) -> &'a HidCassette {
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

/// Replays one cassette against exactly its recorded requests and verifies
/// every response byte-for-byte.
///
/// This is the shared QA contract every contributed specimen must satisfy:
/// the cassette must be self-replaying without any production decoder, and no
/// required exchange may hang unused.
///
/// # Errors
///
/// Returns a description of the first failure: a response mismatch, an
/// unexpected `Response`/`NoMatch`, or an unconsumed required exchange.
pub fn replay_cassette(cassette: &HidCassette) -> Result<(), String> {
    let name = &cassette.name;
    let mut replay = CassetteReplay::new(cassette);
    for (index, exchange) in cassette.exchanges.iter().enumerate() {
        let outcome = replay.send(&exchange.request);
        match outcome {
            ReplayOutcome::Response(Some(response)) => {
                let expected = exchange.response.as_deref().ok_or_else(|| {
                    format!("{name}: exchange {index} expected a response payload")
                })?;
                if response != expected {
                    return Err(format!(
                        "{name}: exchange {index} response mismatch: got {response:02x?}, expected {expected:02x?}"
                    ));
                }
            }
            ReplayOutcome::Response(None) => {
                if exchange.response.is_none() {
                    // A recorded write: correct to answer with no payload.
                } else {
                    return Err(format!(
                        "{name}: exchange {index} expected a response, got none"
                    ));
                }
            }
            ReplayOutcome::NoMatch => {
                return Err(format!(
                    "{name}: exchange {index} request did not match its own cassette entry"
                ));
            }
        }
    }
    replay
        .require_complete()
        .map_err(|missing| format!("{name}: unconsumed required exchanges {missing:?}"))
}

/// Replays every cassette of a fixture, in declared order.
///
/// # Errors
///
/// Propagates the first [`replay_cassette`] failure.
#[cfg(feature = "corpus")]
pub fn replay_fixture(fixture: &Fixture) -> Result<(), String> {
    for cassette in fixture.cassettes() {
        replay_cassette(cassette)?;
    }
    Ok(())
}

/// Directory names of every specimen shipped in the repository corpus,
/// sorted by reading order; callers verify each id individually.
#[cfg(feature = "corpus")]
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

#[cfg(feature = "corpus")]
pub use gearport_fixture::fs::LoadError;

#[cfg(feature = "corpus")]
use gearport_fixture::fs::Fixture;

#[cfg(feature = "corpus")]
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use proptest::test_runner::TestRunner;

    use gearport_fixture::{
        CassetteExchange, FIXTURE_SCHEMA_VERSION, FixtureManifest, HidCassette, ReportSupport,
        ReportValidationError, RequestMatch, format_hex,
    };

    use super::*;

    #[cfg(feature = "corpus")]
    const G502_X: &str = "g502-x-lightspeed-001";
    #[cfg(feature = "corpus")]
    const G512: &str = "g512-001";

    /// One deterministic, reproducible runner: every property test sees the
    /// same generated cases on every run.
    fn runner() -> TestRunner {
        TestRunner::deterministic()
    }

    /// One synthetic exchange cassette for corpus-free replay checks.
    fn synthetic_cassette() -> HidCassette {
        HidCassette {
            schema_version: FIXTURE_SCHEMA_VERSION,
            name: "synthetic-replay".to_string(),
            channel: "target".to_string(),
            report_support: ReportSupport::ShortAndLong,
            exchanges: vec![CassetteExchange {
                request_match: RequestMatch::Exact,
                request: vec![0x10, 0xff, 0x01],
                response: Some(vec![0x11, 0xff, 0x01, 0x00]),
                required: true,
            }],
        }
    }

    /// Feeds one request through the replay and requires the recorded response.
    fn assert_reply(replay: &mut CassetteReplay<'_>, request: &[u8], expected: &[u8]) {
        match replay.send(request) {
            ReplayOutcome::Response(Some(response)) => assert_eq!(response, expected),
            other => panic!("recorded exchange not answered as expected: {other:?}"),
        }
    }

    #[cfg(feature = "corpus")]
    #[test]
    fn corpus_contains_the_g502_x_specimen() {
        assert!(corpus_ids().iter().any(|id| id == G502_X));
    }

    #[cfg(feature = "corpus")]
    #[test]
    fn loads_and_replays_the_g502_x_fixture() {
        let fixture = load_fixture(G502_X).expect("g502-x-lightspeed-001 loads");
        assert_eq!(fixture.manifest().id, G502_X);
        replay_fixture(&fixture).expect("every cassette replays");
    }

    #[cfg(feature = "corpus")]
    #[test]
    fn corpus_contains_the_g512_specimen() {
        assert!(corpus_ids().iter().any(|id| id == G512));
    }

    #[cfg(feature = "corpus")]
    #[test]
    fn loads_and_replays_the_g512_fixture() {
        let fixture = load_fixture(G512).expect("g512-001 loads");
        assert_eq!(fixture.manifest().id, G512);
        replay_fixture(&fixture).expect("every g512 cassette replays");
    }

    #[cfg(feature = "corpus")]
    #[test]
    fn g512_cassettes_declare_long_only_hidpp20_exchanges() {
        let fixture = load_fixture(G512).expect("g512-001 loads");
        let cassettes = fixture.cassettes();
        assert!(!cassettes.is_empty());
        for cassette in cassettes {
            assert_eq!(
                cassette.report_support,
                ReportSupport::LongOnly,
                "{}: g512 records long-only reports",
                cassette.name
            );
            assert!(!cassette.exchanges.is_empty());
            for exchange in &cassette.exchanges {
                assert_eq!(
                    exchange.request_match,
                    RequestMatch::Hidpp20,
                    "{}: every g512 exchange is keyed by HID++ 2.0",
                    cassette.name
                );
                assert!(
                    matches!(exchange.request.first(), Some(0x11)),
                    "{}: every g512 request is a 20-byte report",
                    cassette.name
                );
            }
        }
    }

    #[cfg(feature = "corpus")]
    #[test]
    fn every_repository_specimen_replays() {
        for id in corpus_ids() {
            let fixture = load_fixture(&id).unwrap_or_else(|error| panic!("{id}: {error}"));
            replay_fixture(&fixture).unwrap_or_else(|error| panic!("{id}: {error}"));
        }
    }

    #[cfg(feature = "corpus")]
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

    #[cfg(feature = "corpus")]
    #[test]
    fn missing_specimen_fails() {
        let error = load_fixture("does-not-exist-999").expect_err("missing corpus entry fails");
        assert!(format!("{error}").contains("does-not-exist-999"));
    }

    #[test]
    fn replay_answers_the_recorded_exchange() {
        let cassette = synthetic_cassette();
        let mut replay = CassetteReplay::new(&cassette);
        assert_reply(&mut replay, &[0x10, 0xff, 0x01], &[0x11, 0xff, 0x01, 0x00]);
        match replay.require_complete() {
            Ok(()) => {}
            Err(missing) => panic!("consumed required exchange reported again: {missing:?}"),
        }
    }

    #[test]
    fn foreign_requests_are_never_answered() {
        let cassette = synthetic_cassette();
        let mut replay = CassetteReplay::new(&cassette);
        assert_eq!(
            replay.send(&[0x52, 0xff, 0xff, 0xff, 0xff]),
            ReplayOutcome::NoMatch
        );
        match replay.require_complete() {
            Err(missing) => assert!(!missing.is_empty()),
            Ok(()) => panic!("unanswered required exchange must fail completion"),
        }
    }

    #[test]
    fn unconsumed_required_exchange_fails_completion() {
        let cassette = synthetic_cassette();
        let replay = CassetteReplay::new(&cassette);
        match replay.require_complete() {
            Ok(()) => panic!("required exchange left unconsumed must fail completion"),
            Err(missing) => assert_eq!(missing.len(), 1),
        }
    }

    #[test]
    fn replay_cassette_replays_a_synthetic_cassette() {
        let cassette = synthetic_cassette();
        match replay_cassette(&cassette) {
            Ok(()) => {}
            Err(error) => panic!("synthetic cassette must self-replay: {error}"),
        }
    }

    #[test]
    fn property_cassette_exchange_hex_roundtrips_through_the_parser() {
        let strategy = (
            proptest::collection::vec(any::<u8>(), 0..=64),
            proptest::option::of(proptest::collection::vec(any::<u8>(), 0..=64)),
        );
        let outcome = runner().run(&strategy, |(request, response)| {
            let response_field = match &response {
                Some(bytes) => format!("\"response\":\"{}\"", format_hex(bytes)),
                None => "\"response\":null".to_string(),
            };
            let encoded = format!(
                "{{\"request_match\":\"hidpp20\",\"request\":\"{}\",{response_field},\"required\":true}}",
                format_hex(&request)
            );
            let parsed: CassetteExchange = serde_json::from_str(&encoded)
                .map_err(|error| TestCaseError::fail(error.to_string()))?;
            let expected = CassetteExchange {
                request_match: RequestMatch::Hidpp20,
                request,
                response,
                required: true,
            };
            if parsed != expected {
                return Err(TestCaseError::fail(format!(
                    "round-trip mismatch: decoded {parsed:?}, encoded from {expected:?}"
                )));
            }
            Ok(())
        });
        if let Err(error) = outcome {
            panic!("{error}");
        }
    }

    #[test]
    fn property_hex_parser_rejects_noncanonical_reports() {
        let strategy = (
            proptest::collection::vec(any::<u8>(), 1..=64),
            any::<usize>(),
            any::<u8>(),
        );
        let outcome = runner().run(&strategy, |(bytes, offset, byte)| {
            let canonical = format_hex(&bytes);
            // Odd digit count: dropping one digit breaks the pair framing.
            reject_request_hex(&canonical[..canonical.len() - 1]);
            // A substitution outside the lowercase-hex-digit set must fail.
            let mut mutated: Vec<char> = canonical.chars().collect();
            let position = offset % mutated.len();
            let mut candidate = byte;
            while candidate.is_ascii_hexdigit() || candidate == b'"' || candidate == b'\\' {
                candidate = candidate.wrapping_add(1);
            }
            mutated[position] = char::from(candidate);
            reject_request_hex(&mutated.into_iter().collect::<String>());
            // Uppercase hex is only a violation when it differs at all.
            let upper = canonical.to_uppercase();
            if upper != canonical {
                reject_request_hex(&upper);
            }
            Ok(())
        });
        if let Err(error) = outcome {
            panic!("{error}");
        }
    }

    /// One request field that must not parse as a cassette report.
    fn reject_request_hex(request_hex: &str) {
        let document = format!(
            "{{\"request_match\":\"hidpp20\",\"request\":\"{request_hex}\",\"response\":null,\"required\":true}}"
        );
        match serde_json::from_str::<CassetteExchange>(&document) {
            Err(_) => {}
            Ok(parsed) => panic!("non-canonical hex accepted: {parsed:?}"),
        }
    }

    #[test]
    fn property_hidpp20_key_masks_only_byte3_low_nibble() {
        let outcome = runner().run(&any::<Vec<u8>>(), |request| {
            let masked = RequestMatch::Hidpp20.request_key(&request);
            let expected = if request.len() >= 4 && matches!(request[0], 0x10 | 0x11) {
                let mut masked = request.clone();
                masked[3] &= 0xf0;
                masked
            } else {
                request.clone()
            };
            if masked != expected {
                return Err(TestCaseError::fail(format!(
                    "key changed beyond byte 3 low nibble: {request:02x?} -> {masked:02x?}"
                )));
            }
            if RequestMatch::Hidpp20.request_key(&masked) != masked {
                return Err(TestCaseError::fail("normalization is not idempotent"));
            }
            if RequestMatch::Exact.request_key(&request) != request {
                return Err(TestCaseError::fail("exact match key is not identity"));
            }
            Ok(())
        });
        if let Err(error) = outcome {
            panic!("{error}");
        }
    }

    #[test]
    fn property_report_validation_enforces_id_width_rules() {
        let outcome = runner().run(&(any::<bool>(), any::<Vec<u8>>()), |(long_only, report)| {
            let support = if long_only {
                ReportSupport::LongOnly
            } else {
                ReportSupport::ShortAndLong
            };
            let expected = match report.first() {
                None => Err(ReportValidationError::Empty),
                Some(0x10) => {
                    if report.len() == 7 {
                        if long_only {
                            Err(ReportValidationError::ShortOnLongOnly)
                        } else {
                            Ok(())
                        }
                    } else {
                        Err(ReportValidationError::InvalidLength {
                            id: 0x10,
                            actual: report.len(),
                            expected: 7,
                        })
                    }
                }
                Some(0x11) => {
                    if report.len() == 20 {
                        Ok(())
                    } else {
                        Err(ReportValidationError::InvalidLength {
                            id: 0x11,
                            actual: report.len(),
                            expected: 20,
                        })
                    }
                }
                Some(0x12) => {
                    if report.len() == 64 {
                        Ok(())
                    } else {
                        Err(ReportValidationError::InvalidLength {
                            id: 0x12,
                            actual: report.len(),
                            expected: 64,
                        })
                    }
                }
                Some(id) => Err(ReportValidationError::UnsupportedId { id: *id }),
            };
            let actual = support.validate_report(&report);
            if actual != expected {
                return Err(TestCaseError::fail(format!(
                    "{support:?} on {report:02x?}: expected {expected:?}, got {actual:?}"
                )));
            }
            Ok(())
        });
        if let Err(error) = outcome {
            panic!("{error}");
        }
    }

    #[test]
    fn property_manifest_roundtrips_and_rejects_unknown_fields() {
        let outcome = runner().run(&(any::<String>(), any::<String>()), |(id, profile_id)| {
            let manifest = FixtureManifest {
                schema_version: FIXTURE_SCHEMA_VERSION,
                id,
                profile_id,
                cases: vec![],
                identity_ledger: vec![],
            };
            let encoded = serde_json::to_string(&manifest)
                .map_err(|error| TestCaseError::fail(error.to_string()))?;
            let parsed: FixtureManifest = serde_json::from_str(&encoded)
                .map_err(|error| TestCaseError::fail(error.to_string()))?;
            if parsed != manifest {
                return Err(TestCaseError::fail(format!(
                    "{parsed:?} differs from {manifest:?}"
                )));
            }
            let mut extended = serde_json::to_value(&manifest)
                .map_err(|error| TestCaseError::fail(error.to_string()))?;
            let fields = extended
                .as_object_mut()
                .ok_or_else(|| TestCaseError::fail("manifest is not a JSON object"))?;
            fields.insert(
                "qa_unknown_field".to_string(),
                serde_json::Value::Bool(true),
            );
            match serde_json::from_value::<FixtureManifest>(extended) {
                Err(_) => {}
                Ok(accepted) => panic!("unknown field accepted: {accepted:?}"),
            }
            Ok(())
        });
        if let Err(error) = outcome {
            panic!("{error}");
        }
    }
}
