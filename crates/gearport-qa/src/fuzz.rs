//! Fixed-seed randomized (fuzz) checks for the fixture and config parsers.
//!
//! Every property here runs on a hard-coded seed with a bounded case count,
//! so every `cargo test` replays exactly the same generated inputs: a parser
//! regression is a red test, not a lucky draw. No `cargo-fuzz`, no unbounded
//! loops, no file I/O beyond the `corpus` feature's fixture load.
//!
//! Covered parsers:
//!
//! - the fixture report hex parser, through the `CassetteExchange` serde
//!   surface, against an independently stated acceptance oracle;
//! - the fixture JSON parsers (`HidCassette`, `CassetteExchange`,
//!   `FixtureManifest`, `DeviceProfile`) on arbitrary garbage input;
//! - the application TOML config parser (`openlogi_core::config::Config`),
//!   including byte mutations of a valid base document;
//! - the `KeyTrigger` string parser, including a `Display` round-trip;
//! - cassette replay under random mutations of recorded corpus cassettes
//!   (`corpus` feature only).

use std::fmt::Debug;

use proptest::test_runner::{Config as ProptestConfig, RngSeed, TestRunner};

/// Hard-coded seed: every run replays exactly the same generated cases.
const FUZZ_SEED: u64 = 0x4745_4152_504f_5254;

/// Bounded number of generated cases per property.
const FUZZ_CASES: u32 = 96;

/// One deterministic runner: fixed seed, bounded case count, and no
/// failure-persistence side files.
fn fuzz_runner() -> TestRunner {
    TestRunner::new(ProptestConfig {
        cases: FUZZ_CASES,
        rng_seed: RngSeed::Fixed(FUZZ_SEED),
        failure_persistence: None,
        ..ProptestConfig::default()
    })
}

/// Whether a parse or validation attempt succeeded, without naming the error
/// type: the properties compare verdicts, not messages.
fn succeeded<T, E: Debug>(attempt: &Result<T, E>) -> bool {
    attempt.is_ok()
}

/// Panic with the failure payload of a property run.
fn report_failure<E: Debug>(result: Result<(), E>) {
    if let Err(error) = result {
        panic!("{error:?}");
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use openlogi_core::config::{Config, KeyTrigger};
    use openlogi_fixture::{
        CassetteExchange, DeviceProfile, FixtureManifest, HidCassette, RequestMatch, format_hex,
    };

    use super::{fuzz_runner, report_failure, succeeded};

    /// The fixture hex parser's contract stated independently of its
    /// implementation: an even number of ASCII lowercase hex digits.
    fn is_canonical_report_hex(text: &str) -> bool {
        text.len() % 2 == 0
            && text
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    }

    /// One `CassetteExchange` document carrying `request_hex` as its request.
    fn request_document(request_hex: &str) -> String {
        format!(
            "{{\"request_match\":\"exact\",\"request\":\"{request_hex}\",\"response\":null,\"required\":true}}"
        )
    }

    /// The hex parser accepts exactly the canonical reports: random bytes
    /// round-trip through `format_hex`, and every mutation is accepted
    /// precisely when the mutated string is still canonical.
    #[test]
    fn fuzz_hex_parser_accepts_exactly_canonical_reports() {
        let outcome = fuzz_runner().run(&any::<Vec<u8>>(), |bytes| {
            let canonical = format_hex(&bytes);
            match serde_json::from_str::<CassetteExchange>(&request_document(&canonical)) {
                Ok(exchange) => prop_assert_eq!(exchange.request, bytes),
                Err(error) => panic!("canonical hex {canonical:?} rejected: {error}"),
            }
            let mut candidates = vec![canonical.clone()];
            if !canonical.is_empty() {
                // Dropped last digit: odd pair framing.
                candidates.push(canonical[..canonical.len() - 1].to_string());
            }
            // Case flip of the first character: uppercase hex is rejected
            // unless the string is already fully lowercase.
            if let Some(first) = canonical.chars().next() {
                let mut flipped = first.to_uppercase().collect::<String>();
                flipped.push_str(&canonical[first.len_utf8()..]);
                candidates.push(flipped);
            }
            for candidate in candidates {
                let accepted = succeeded(&serde_json::from_str::<CassetteExchange>(
                    &request_document(&candidate),
                ));
                assert!(
                    accepted == is_canonical_report_hex(&candidate),
                    "candidate {:?} accepted={} but canonical={}",
                    candidate,
                    accepted,
                    is_canonical_report_hex(&candidate)
                );
            }
            Ok(())
        });
        report_failure(outcome);
    }

    /// The fixture JSON parsers are total on arbitrary garbage: the same
    /// input always yields the same verdict, and validation of anything
    /// that parsed is deterministic.
    #[test]
    fn fuzz_fixture_json_parsers_are_total_and_deterministic() {
        let outcome = fuzz_runner().run(&(any::<String>(), any::<String>()), |(left, right)| {
            for json in [left, right] {
                let cassette = serde_json::from_str::<HidCassette>(&json);
                let exchange = serde_json::from_str::<CassetteExchange>(&json);
                let manifest = serde_json::from_str::<FixtureManifest>(&json);
                let profile = serde_json::from_str::<DeviceProfile>(&json);
                prop_assert_eq!(
                    succeeded(&cassette),
                    succeeded(&serde_json::from_str::<HidCassette>(&json))
                );
                prop_assert_eq!(
                    succeeded(&exchange),
                    succeeded(&serde_json::from_str::<CassetteExchange>(&json))
                );
                prop_assert_eq!(
                    succeeded(&manifest),
                    succeeded(&serde_json::from_str::<FixtureManifest>(&json))
                );
                prop_assert_eq!(
                    succeeded(&profile),
                    succeeded(&serde_json::from_str::<DeviceProfile>(&json))
                );
                if let Ok(cassette) = &cassette {
                    let first_pass = cassette.validate();
                    let second_pass = cassette.validate();
                    prop_assert_eq!(succeeded(&first_pass), succeeded(&second_pass));
                }
            }
            Ok(())
        });
        report_failure(outcome);
    }

    /// The TOML config parser is total and deterministic on garbage input
    /// and on byte mutations of a valid base document; anything it accepts
    /// survives a serialize/reparse round-trip unchanged.
    #[test]
    fn fuzz_config_toml_parser_is_total_and_roundtrips() {
        let base = toml::to_string(&Config::default()).expect("default config serializes");
        let outcome = fuzz_runner().run(
            &(
                any::<String>(),
                proptest::collection::vec(any::<u8>(), 1..=8),
            ),
            |(source, noise)| {
                let mut candidates = vec![source];
                // One guaranteed-nonzero byte mutation of the base document.
                if !base.is_empty() && !noise.is_empty() {
                    let mut bytes = base.as_bytes().to_vec();
                    let index = usize::from(noise[0]) % bytes.len();
                    bytes[index] ^= noise[0] | 0x01;
                    candidates.push(String::from_utf8_lossy(&bytes).into_owned());
                }
                for candidate in candidates {
                    let parsed = toml::from_str::<Config>(&candidate);
                    let again = toml::from_str::<Config>(&candidate);
                    prop_assert_eq!(succeeded(&parsed), succeeded(&again));
                    if let Ok(config) = &parsed {
                        let rendered = toml::to_string(config)
                            .map_err(|error| TestCaseError::fail(error.to_string()))?;
                        let reparsed: Config = toml::from_str(&rendered)
                            .map_err(|error| TestCaseError::fail(error.to_string()))?;
                        let rendered_again = toml::to_string(&reparsed)
                            .map_err(|error| TestCaseError::fail(error.to_string()))?;
                        prop_assert_eq!(rendered, rendered_again);
                    }
                }
                Ok(())
            },
        );
        report_failure(outcome);
    }

    /// The `KeyTrigger` parser is deterministic on arbitrary strings, and
    /// every trigger it accepts round-trips through its `Display` form.
    #[test]
    fn fuzz_key_trigger_parser_roundtrips_through_display() {
        let outcome = fuzz_runner().run(&any::<String>(), |text| {
            let parsed = text.parse::<KeyTrigger>();
            let again = text.parse::<KeyTrigger>();
            prop_assert_eq!(succeeded(&parsed), succeeded(&again));
            if let Ok(trigger) = &parsed {
                let rendered = trigger.to_string();
                prop_assert_eq!(rendered.parse::<KeyTrigger>().ok(), Some(trigger.clone()));
            }
            Ok(())
        });
        report_failure(outcome);
    }

    /// Replay of a corpus cassette stays total under random mutations of a
    /// recorded request: the same mutated cassette always yields the same
    /// replay verdict.
    #[cfg(feature = "corpus")]
    #[test]
    fn fuzz_mutated_corpus_cassettes_keep_replay_total() {
        let fixture =
            crate::load_fixture("g502-x-lightspeed-001").expect("g502-x-lightspeed-001 loads");
        let cassettes = fixture.cassettes();
        assert!(!cassettes.is_empty(), "corpus cassettes exist");
        let outcome = fuzz_runner().run(
            &(any::<Vec<u8>>(), any::<u8>(), any::<bool>()),
            |(payload, pick, flip_match_mode)| {
                let cassette = &cassettes[usize::from(pick) % cassettes.len()];
                let mut mutated = cassette.clone();
                if !mutated.exchanges.is_empty() {
                    let index = usize::from(pick) % mutated.exchanges.len();
                    mutated.exchanges[index].request = payload.clone();
                    mutated.exchanges[index].request_match = if flip_match_mode {
                        RequestMatch::Exact
                    } else {
                        RequestMatch::Hidpp20
                    };
                }
                let first = crate::replay_cassette(&mutated);
                let second = crate::replay_cassette(&mutated);
                prop_assert_eq!(succeeded(&first), succeeded(&second));
                Ok(())
            },
        );
        report_failure(outcome);
    }
}
