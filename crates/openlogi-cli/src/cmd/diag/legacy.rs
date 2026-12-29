//! `openlogi diag legacy` — read-only review of a recorded G710+ raw-HID
//! fixture.
//!
//! The command never touches a device: it decodes every recorded step of a
//! `records.json` fixture (repository corpus, schema 1) through the
//! production `gearport-legacy` decoders and prints a per-step summary.
//! Each step is also checked against the reviewed `expect.kind` recorded
//! beside it — a mismatch is a failure, not a silent pass. The authoritative
//! full-field replay contract stays in `gearport-qa`; this command exists to
//! spot corrupted or drifting fixtures without running the test suite.

use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::Args;
use gearport_legacy::{G710Record, GameModeState, Key3Event, decode_record};
use serde::Deserialize;
use serde_json::Value;

/// The fixture's reviewed expectation vocabulary, in spec order.
const EXPECT_KINDS: [&str; 8] = [
    "m-key",
    "g-key",
    "record-start",
    "leds",
    "backlight",
    "gkey-mapping",
    "mirror-disabled",
    "game-mode",
];

#[derive(Debug, Args)]
pub struct LegacyArgs {
    /// Path to a `records.json` fixture to decode read-only.
    #[arg(long, value_name = "PATH")]
    pub fixture: PathBuf,
}

/// A whole `records.json` document, reduced to what the summary needs.
#[derive(Deserialize)]
struct RecordsFixture {
    schema_version: u32,
    specimen: String,
    cases: Vec<FixtureCase>,
}

/// One named case of the fixture, with its recorded steps in order.
#[derive(Deserialize)]
struct FixtureCase {
    name: String,
    steps: Vec<FixtureStep>,
}

/// One recorded step: report id, payload hex, and the reviewed expectation.
#[derive(Deserialize)]
struct FixtureStep {
    report: u8,
    payload: String,
    #[serde(default)]
    expect: Option<Value>,
}

/// What one decoded step means for the summary.
#[derive(Debug, PartialEq)]
pub enum StepStatus {
    /// The step decoded, and its `expect.kind` (when present) agrees.
    Ok,
    /// The wire decode failed; the message is the underling error.
    DecodeFailed(String),
    /// The step decoded, but its `expect.kind` names a different record.
    KindMismatch,
    /// The step decoded, but its `expect.kind` is not a documented kind.
    UnknownExpectKind,
}

/// One step of one case, after decoding.
#[derive(Debug)]
pub struct StepLine {
    /// Name of the case this step belongs to.
    case_name: String,
    /// One-based position of the step inside its case.
    number: usize,
    report: u8,
    payload: String,
    decoded: Option<String>,
    expect_kind: Option<String>,
    status: StepStatus,
}

/// One case of the fixture, with its decoded steps.
#[derive(Debug)]
pub struct CaseSummary {
    name: String,
    lines: Vec<StepLine>,
}

/// The whole decoded fixture.
#[derive(Debug)]
pub struct FixtureSummary {
    schema_version: u32,
    specimen: String,
    cases: Vec<CaseSummary>,
}

impl FixtureSummary {
    /// Every step of every case, in fixture order.
    fn lines(&self) -> impl Iterator<Item = &StepLine> {
        self.cases.iter().flat_map(|case| &case.lines)
    }

    /// Total number of recorded steps.
    pub fn step_count(&self) -> usize {
        self.lines().count()
    }

    /// Steps that failed: decode errors and expectation mismatches.
    pub fn failures(&self) -> impl Iterator<Item = &StepLine> {
        self.lines().filter(|line| line.status != StepStatus::Ok)
    }
}

/// Read and decode a `records.json` fixture without touching any device.
///
/// # Errors
///
/// [`anyhow::Error`] when the document is not valid JSON, declares an
/// unsupported schema version, or omits a required field. Individual step
/// failures are *not* errors here: they are reported per line in the
/// returned [`FixtureSummary`] so the caller can show a complete picture.
pub fn summarize(text: &str) -> Result<FixtureSummary> {
    let fixture: RecordsFixture = serde_json::from_str(text).context("not a valid records.json")?;
    if fixture.schema_version != 1 {
        bail!(
            "unsupported schema_version {}, expected 1",
            fixture.schema_version
        );
    }
    if fixture.specimen.is_empty() {
        bail!("the fixture declares no specimen id");
    }
    if fixture.cases.is_empty() {
        bail!("the fixture declares no cases");
    }
    let mut cases = Vec::with_capacity(fixture.cases.len());
    for case in &fixture.cases {
        if case.name.is_empty() {
            bail!("a fixture case has no name");
        }
        if case.steps.is_empty() {
            bail!("case {}: no recorded steps", case.name);
        }
        let lines = case
            .steps
            .iter()
            .enumerate()
            .map(|(index, step)| decode_step(&case.name, index + 1, step))
            .collect();
        cases.push(CaseSummary {
            name: case.name.clone(),
            lines,
        });
    }
    Ok(FixtureSummary {
        schema_version: fixture.schema_version,
        specimen: fixture.specimen,
        cases,
    })
}

/// Decode one recorded step through the production `gearport-legacy`
/// decoders and check it against the reviewed `expect.kind`.
fn decode_step(case_name: &str, number: usize, step: &FixtureStep) -> StepLine {
    let expect_kind = step
        .expect
        .as_ref()
        .and_then(|expect| expect.get("kind"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let decoded = parse_hex(&step.payload)
        .and_then(|payload| decode_record(step.report, &payload).map_err(anyhow::Error::new));
    let status = match &decoded {
        Ok(record) => match expect_kind.as_deref() {
            Some(kind) if EXPECT_KINDS.contains(&kind) => {
                if canonical_kind_of(record) == kind {
                    StepStatus::Ok
                } else {
                    StepStatus::KindMismatch
                }
            }
            Some(_) => StepStatus::UnknownExpectKind,
            None => StepStatus::Ok,
        },
        Err(error) => StepStatus::DecodeFailed(error.to_string()),
    };
    StepLine {
        case_name: case_name.to_string(),
        number,
        report: step.report,
        payload: step.payload.clone(),
        decoded: decoded.ok().map(|record| describe(&record)),
        expect_kind,
        status,
    }
}

/// The fixture vocabulary word for one decoded record.
fn canonical_kind_of(record: &G710Record) -> &'static str {
    match record {
        G710Record::KeyEvent(report) => match report.event() {
            Key3Event::GKey(_) => "g-key",
            Key3Event::MKey(_) => "m-key",
            Key3Event::RecordStart => "record-start",
        },
        G710Record::Leds(_) => "leds",
        G710Record::Backlight(_) => "backlight",
        G710Record::GKeyMapping(_) => "gkey-mapping",
        G710Record::MirrorDisabled => "mirror-disabled",
        G710Record::GameMode(_) => "game-mode",
    }
}

/// Human-readable name of one decoded record for the summary.
fn describe(record: &G710Record) -> String {
    match record {
        G710Record::KeyEvent(report) => match report.event() {
            Key3Event::GKey(index) => format!("G{index} key press"),
            Key3Event::MKey(index) => format!("M{index} profile key"),
            Key3Event::RecordStart => "M-R record start".to_string(),
        },
        G710Record::Leds(leds) => format!("LEDs 0x{:02x}", leds.bits()),
        G710Record::Backlight(brightness) => format!("backlight {brightness}"),
        G710Record::GKeyMapping(entries) => format!("G-key mapping ({} entries)", entries.len()),
        G710Record::MirrorDisabled => "G-key mirroring disabled".to_string(),
        G710Record::GameMode(state) => match state {
            GameModeState::On => "game mode on".to_string(),
            GameModeState::Off => "game mode off".to_string(),
        },
    }
}

/// Parse an even-length hex payload, failing loudly on malformed input.
fn parse_hex(text: &str) -> Result<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        bail!("payload has odd length: {text:?}");
    }
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair).context("payload contains non-UTF-8 bytes")?;
            u8::from_str_radix(pair, 16).context("payload contains an invalid hex byte")
        })
        .collect()
}

/// Print the fixture summary and fail when any step failed.
pub fn run(LegacyArgs { fixture }: LegacyArgs) -> Result<()> {
    let text = fs::read_to_string(&fixture)
        .with_context(|| format!("cannot read {}", fixture.display()))?;
    let summary = summarize(&text)?;
    println!("fixture: {}", fixture.display());
    println!("schema_version: {}", summary.schema_version);
    println!("specimen: {}", summary.specimen);
    println!();
    for case in &summary.cases {
        let passed = case
            .lines
            .iter()
            .filter(|line| line.status == StepStatus::Ok)
            .count();
        println!(
            "case {}: {} of {} steps ok",
            case.name,
            passed,
            case.lines.len()
        );
        for line in &case.lines {
            print!(
                "  #{}  report {}  payload {}",
                line.number, line.report, line.payload
            );
            match &line.status {
                StepStatus::Ok => {
                    println!("  ->  {}", line.decoded.as_deref().unwrap_or("(undecoded)"));
                    if let Some(kind) = &line.expect_kind {
                        println!("      expect {kind}: ok");
                    }
                }
                StepStatus::KindMismatch => {
                    println!("  ->  {}", line.decoded.as_deref().unwrap_or("(undecoded)"));
                    if let Some(kind) = &line.expect_kind {
                        println!("      expect {kind}: MISMATCH");
                    }
                }
                StepStatus::UnknownExpectKind => {
                    println!("  ->  {}", line.decoded.as_deref().unwrap_or("(undecoded)"));
                    if let Some(kind) = &line.expect_kind {
                        println!("      expect {kind}: unknown kind");
                    }
                }
                StepStatus::DecodeFailed(message) => {
                    println!("  ->  ERROR: {message}");
                }
            }
        }
        println!();
    }
    let failures: Vec<String> = summary
        .failures()
        .map(|line| {
            format!(
                "case {}: step #{} report {}: {:?}",
                line.case_name, line.number, line.report, line.status
            )
        })
        .collect();
    let total = summary.step_count();
    if failures.is_empty() {
        println!("summary: {total} steps, all decoded and matched");
        return Ok(());
    }
    println!("summary: {} of {total} steps failed:", failures.len());
    for failure in &failures {
        println!("  {failure}");
    }
    bail!(
        "{} of {total} recorded steps failed; see the summary above",
        failures.len()
    );
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;

    use super::*;

    fn summary_with_step(report: u8, payload: &str, expect_json: &str) -> FixtureSummary {
        let text = format!(
            r#"{{"schema_version": 1, "specimen": "synthetic",
               "cases": [{{"name": "synthetic",
                          "steps": [{{"report": {report}, "payload": "{payload}",
                                     "expect": {expect_json}}}]}}]}}"#
        );
        summarize(&text).expect("the synthetic fixture parses")
    }

    #[test]
    fn repository_fixture_decodes_complete() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/raw-hid/g710-001/records.json");
        let text = fs::read_to_string(&path).expect("the repository fixture is readable");
        let summary = summarize(&text).expect("the repository fixture is valid");
        assert_eq!(summary.specimen, "g710-001");
        assert_eq!(summary.schema_version, 1);
        let names: Vec<&str> = summary
            .cases
            .iter()
            .map(|case| case.name.as_str())
            .collect();
        assert_eq!(names, ["m1-m3", "g-keys", "backlight", "game-mode"]);
        assert_eq!(summary.step_count(), 19);
        assert_eq!(summary.failures().count(), 0);
    }

    #[test]
    fn rejects_invalid_json() {
        summarize("not json").expect_err("invalid JSON must fail");
    }

    #[test]
    fn rejects_unsupported_schema_version() {
        let error = summarize(
            r#"{"schema_version": 2, "specimen": "x", "cases": [{"name": "c", "steps": []}]}"#,
        )
        .expect_err("schema_version 2 must fail");
        assert!(
            error.to_string().contains("schema_version"),
            "the error must name the schema version: {error}"
        );
    }

    #[test]
    fn rejects_empty_fixture() {
        summarize(r#"{"schema_version": 1, "specimen": "x", "cases": []}"#)
            .expect_err("a fixture without cases must fail");
    }

    #[test]
    fn rejects_empty_case() {
        let error = summarize(
            r#"{"schema_version": 1, "specimen": "x", "cases": [{"name": "c", "steps": []}]}"#,
        )
        .expect_err("a case without steps must fail");
        assert!(
            error.to_string().contains("no recorded steps"),
            "the error must name the case: {error}"
        );
    }

    #[test]
    fn unknown_report_id_is_reported_per_step() {
        let summary = summary_with_step(0x42, "00", "null");
        let line = summary.lines().next().expect("one step");
        assert!(
            matches!(line.status, StepStatus::DecodeFailed(_)),
            "an unknown report id must fail the step: {:?}",
            line.status
        );
    }

    #[test]
    fn wrong_expect_kind_is_reported_per_step() {
        let summary = summary_with_step(3, "11000000", r#"{"kind": "g-key", "index": 1}"#);
        assert_eq!(
            summary.lines().next().expect("one step").status,
            StepStatus::KindMismatch
        );
    }

    #[test]
    fn matching_expect_kind_passes() {
        let summary = summary_with_step(3, "11000000", r#"{"kind": "m-key", "index": 1}"#);
        assert_eq!(
            summary.lines().next().expect("one step").status,
            StepStatus::Ok
        );
    }

    #[test]
    fn unknown_expect_kind_is_reported_per_step() {
        let summary = summary_with_step(3, "11000000", r#"{"kind": "wat"}"#);
        assert_eq!(
            summary.lines().next().expect("one step").status,
            StepStatus::UnknownExpectKind
        );
    }

    #[test]
    fn odd_hex_payload_is_reported_per_step() {
        let summary = summary_with_step(3, "110", "null");
        assert!(matches!(
            summary.lines().next().expect("one step").status,
            StepStatus::DecodeFailed(_)
        ));
    }

    #[test]
    fn missing_file_is_an_error() {
        let error = run(LegacyArgs {
            fixture: Path::new("no-such-records.json").to_path_buf(),
        })
        .expect_err("a missing fixture must fail");
        assert!(
            error.to_string().contains("cannot read"),
            "the error must name the path: {error}"
        );
    }

    #[test]
    fn run_fails_on_a_step_failure() {
        let text = json!({
            "schema_version": 1,
            "specimen": "synthetic",
            "cases": [{
                "name": "synthetic",
                "steps": [{ "report": 0x42, "payload": "00", "expect": null }]
            }]
        })
        .to_string();
        let file = tempfile::NamedTempFile::new().expect("a temporary fixture is creatable");
        fs::write(file.path(), &text).expect("the temporary fixture is writable");
        let path = file.path().to_path_buf();
        let error = run(LegacyArgs { fixture: path }).expect_err("a failing step must fail");
        assert!(
            error.to_string().contains("recorded steps failed"),
            "the error must summarize the failure: {error}"
        );
        drop(file);
    }

    #[test]
    fn run_accepts_the_repository_fixture() {
        // The full command path (read file, decode, print, exit status) must
        // accept the checked-in fixture exactly as `gearport diag legacy
        // --fixture fixtures/raw-hid/g710-001/records.json` does.
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/raw-hid/g710-001/records.json");
        run(LegacyArgs { fixture: path })
            .expect("the repository fixture must pass the full command path");
    }

    #[test]
    fn empty_specimen_is_an_error() {
        let error = summarize(
            r#"{"schema_version": 1, "specimen": "",
                "cases": [{"name": "c", "steps": [{"report": 3, "payload": "00"}]}]}"#,
        )
        .expect_err("a fixture without a specimen id must fail");
        assert!(
            error.to_string().contains("specimen"),
            "the error must name the specimen: {error}"
        );
    }

    #[test]
    fn empty_case_name_is_an_error() {
        let error = summarize(
            r#"{"schema_version": 1, "specimen": "x",
                "cases": [{"name": "", "steps": [{"report": 3, "payload": "00"}]}]}"#,
        )
        .expect_err("an unnamed case must fail");
        assert!(
            error.to_string().contains("no name"),
            "the error must name the case: {error}"
        );
    }

    #[test]
    fn invalid_hex_bytes_are_reported_per_step() {
        let summary = summary_with_step(3, "zz000000", "null");
        assert!(matches!(
            summary.lines().next().expect("one step").status,
            StepStatus::DecodeFailed(_)
        ));
    }

    #[test]
    fn extra_expect_fields_beyond_kind_are_not_checked_here() {
        // The full-field replay contract lives in `gearport-qa`; this command
        // compares `expect.kind` only, so extra reviewed fields (index, bits,
        // usages, ...) neither fail the step nor need to match.
        let summary = summary_with_step(3, "11000000", r#"{"kind": "m-key", "index": 7}"#);
        assert_eq!(
            summary.lines().next().expect("one step").status,
            StepStatus::Ok
        );
    }

    #[test]
    fn decoded_descriptions_match_the_reviewed_types() {
        // Golden descriptions: the exact strings the summary prints per
        // record type, as verified against the live run on 28.12.2026.
        let expectations = [
            (3u8, "11000000", "M1 profile key"),
            (3, "12000000", "M2 profile key"),
            (3, "21000000", "M-R record start"),
            (3, "01000000", "G1 key press"),
            (6, "30", "LEDs 0x03"),
            (8, "02", "backlight 2"),
            (9, "3a003b003c003d003e003f00", "G-key mapping (6 entries)"),
            (9, "00000000000000000000000000", "G-key mirroring disabled"),
            (5, "0501194951ffffff", "game mode on"),
            (5, "0500194951ffffff", "game mode off"),
        ];
        for (report, payload, expected) in expectations {
            let summary = summary_with_step(report, payload, "null");
            let line = summary.lines().next().expect("one step");
            assert_eq!(
                line.decoded.as_deref(),
                Some(expected),
                "report {report} payload {payload} must describe as {expected:?}"
            );
        }
    }

    #[test]
    fn run_counts_failures_against_the_whole_fixture() {
        let text = json!({
            "schema_version": 1,
            "specimen": "synthetic",
            "cases": [{
                "name": "synthetic",
                "steps": [
                    { "report": 3, "payload": "11000000", "expect": null },
                    { "report": 0x42, "payload": "00", "expect": null }
                ]
            }]
        })
        .to_string();
        let file = tempfile::NamedTempFile::new().expect("a temporary fixture is creatable");
        fs::write(file.path(), &text).expect("the temporary fixture is writable");
        let path = file.path().to_path_buf();
        let error = run(LegacyArgs { fixture: path }).expect_err("a failing step must fail");
        assert!(
            error.to_string().contains("1 of 2 recorded steps failed"),
            "the error must count failures against the whole fixture: {error}"
        );
        drop(file);
    }
}
