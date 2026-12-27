//! Differential runner prototype: compare two traces of outgoing records
//! taken from fixture cassettes and report where they diverge.
//!
//! Every `CassetteExchange::request` is a report the host writes to the
//! device, so the union of all cassette exchanges of one fixture is that
//! fixture's outgoing trace. This module compares two such traces:
//!
//! - key derivation is owned by `RequestMatch::request_key`, frame widths
//!   by `ReportSupport::validate_report` — neither is re-derived here;
//! - comparison is byte-exact, never masked: a record pair whose keys
//!   match under HID++ 2.0 normalization but whose bytes differ in the
//!   `sw_id` nibble is flagged separately, because replay completion
//!   would pass while the written bytes differ (spec 5.3);
//! - records of two device fixtures are not one trace: the report tags
//!   the comparison `CROSS-DEVICE` and the byte-level keys differ by
//!   construction (spec 5.2.4).
//!
//! Open prototype edges, shared with `tools/differential_runner.py`:
//! no live `ReplaySession`/`written_reports()` pair (fixture-to-fixture
//! only), no projected cross-device view, no JSON output.

use std::collections::{BTreeMap, BTreeSet};

use openlogi_fixture::{HidCassette, format_hex};

/// One outgoing record of a fixture trace: a report the host writes to
/// the device, together with its replay key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutgoingRecord {
    /// Cassette (case) name that produced the record.
    pub case: String,
    /// Exchange position inside the cassette.
    pub index: usize,
    /// Report bytes as written to the device.
    pub request: Vec<u8>,
    /// Replay key, owned by `RequestMatch::request_key`.
    pub key: Vec<u8>,
}

/// The outgoing record trace of one fixture.
#[derive(Clone, Debug)]
pub struct Trace {
    /// Fixture manifest id: the device scope of this trace.
    pub device: String,
    /// Records in cassette order.
    pub records: Vec<OutgoingRecord>,
    /// Frame-width issues collected while building the trace.
    pub issues: Vec<String>,
}

impl Trace {
    /// Build the outgoing trace from one fixture's cassettes.
    #[must_use]
    pub fn from_cassettes(device: &str, cassettes: &[HidCassette]) -> Self {
        let mut records = Vec::new();
        let mut issues = Vec::new();
        for cassette in cassettes {
            for (index, exchange) in cassette.exchanges.iter().enumerate() {
                if let Err(error) = cassette.report_support.validate_report(&exchange.request) {
                    issues.push(format!("{}#{index}: {error}", cassette.name));
                }
                records.push(OutgoingRecord {
                    case: cassette.name.clone(),
                    index,
                    request: exchange.request.clone(),
                    key: exchange.request_match.request_key(&exchange.request),
                });
            }
        }
        Self {
            device: device.to_owned(),
            records,
            issues,
        }
    }
}

/// Load two repository fixtures by corpus id and diff their traces.
///
/// # Errors
///
/// Propagates [`crate::load_fixture`] failures for either specimen.
#[cfg(feature = "corpus")]
pub fn diff_fixtures(left_id: &str, right_id: &str) -> Result<DiffReport, crate::LoadError> {
    let left = trace_fixture(left_id)?;
    let right = trace_fixture(right_id)?;
    Ok(diff_traces(&left, &right))
}

/// Load one repository fixture's outgoing trace by corpus id.
///
/// # Errors
///
/// Propagates [`crate::load_fixture`] failures for a missing or invalid
/// specimen.
#[cfg(feature = "corpus")]
pub fn trace_fixture(id: &str) -> Result<Trace, crate::LoadError> {
    let fixture = crate::load_fixture(id)?;
    Ok(Trace::from_cassettes(
        &fixture.manifest().id,
        fixture.cassettes(),
    ))
}

/// Divergence of one case between two traces.
#[derive(Clone, Debug)]
pub struct CaseDivergence {
    /// Case (cassette) name both traces reference.
    pub case: String,
    /// Records only on the left side, in trace order.
    pub left_only: Vec<String>,
    /// Records only on the right side, in trace order.
    pub right_only: Vec<String>,
    /// Identical key multisets in different order.
    pub order_different: bool,
    /// Request hex pairs whose keys matched but bytes differ. Entries
    /// whose byte 3 `sw_id` nibble diverges are tagged `sw_id`.
    pub byte_divergences: Vec<String>,
}

impl CaseDivergence {
    /// Whether this case shows no divergence at all.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.left_only.is_empty()
            && self.right_only.is_empty()
            && !self.order_different
            && self.byte_divergences.is_empty()
    }
}

/// The divergence report of two outgoing traces.
#[derive(Clone, Debug)]
pub struct DiffReport {
    /// Left trace device id.
    pub left_device: String,
    /// Right trace device id.
    pub right_device: String,
    /// Whether the two traces belong to different devices, and their
    /// byte-level keys therefore differ by construction.
    pub cross_device: bool,
    /// Record count of the left trace.
    pub left_total: usize,
    /// Record count of the right trace.
    pub right_total: usize,
    /// Per-case divergences, in case-name order, including clean cases.
    pub cases: Vec<CaseDivergence>,
}

impl DiffReport {
    /// Whether every case is clean.
    #[must_use]
    pub fn converged(&self) -> bool {
        self.cases.iter().all(CaseDivergence::is_clean)
    }

    /// Render the human-readable divergence report.
    #[must_use]
    pub fn render(&self) -> String {
        use std::fmt::Write as _;

        let scope = if self.cross_device {
            "CROSS-DEVICE"
        } else {
            "SAME-DEVICE"
        };
        let mut out = format!(
            "== DIFF {} <-> {} [{scope}]\n",
            self.left_device, self.right_device
        );
        if self.cross_device {
            out.push_str(
                "  note: cassettes of different devices are not one trace; \
                 byte-level keys below differ by construction\n",
            );
        }
        for case in &self.cases {
            if case.is_clean() {
                continue;
            }
            let _ = writeln!(
                out,
                "  case {}: only-left={}, only-right={}",
                case.case,
                case.left_only.len(),
                case.right_only.len()
            );
            for hex in &case.left_only {
                let _ = writeln!(out, "    LEFT-ONLY   {hex}");
            }
            for hex in &case.right_only {
                let _ = writeln!(out, "    RIGHT-ONLY  {hex}");
            }
            if case.order_different {
                out.push_str("    ORDER DIFFERS\n");
            }
            for divergence in &case.byte_divergences {
                let _ = writeln!(out, "    BYTE DIVERGENCE {divergence}");
            }
        }
        let verdict = if self.converged() {
            "CONVERGED"
        } else {
            "DIVERGENCE"
        };
        let _ = writeln!(
            out,
            "  verdict: {verdict} (left_total={}, right_total={})",
            self.left_total, self.right_total
        );
        out
    }

    /// Render the divergence report as markdown.
    ///
    /// Same content contract as [`DiffReport::render`], in markdown form:
    /// a heading, the comparison scope (same-device or cross-device),
    /// record totals, the verdict, and one section per diverging case
    /// with hex lists.
    #[must_use]
    pub fn render_markdown(&self) -> String {
        use std::fmt::Write as _;

        let scope = if self.cross_device {
            "CROSS-DEVICE"
        } else {
            "SAME-DEVICE"
        };
        let verdict = if self.converged() {
            "CONVERGED"
        } else {
            "DIVERGENCE"
        };
        let mut out = String::new();
        let _ = writeln!(
            out,
            "# Diff: `{}` vs `{}`",
            self.left_device, self.right_device
        );
        out.push('\n');
        let _ = writeln!(out, "- Scope: **{scope}**");
        if self.cross_device {
            out.push_str(
                "- Note: cassettes of different devices are not one trace; \
                 byte-level keys differ by construction\n",
            );
        }
        let _ = writeln!(
            out,
            "- Left `{}`: {} records\n- Right `{}`: {} records\n- Verdict: **{verdict}**",
            self.left_device, self.left_total, self.right_device, self.right_total
        );
        for case in &self.cases {
            if case.is_clean() {
                continue;
            }
            out.push('\n');
            let _ = writeln!(out, "## Case `{}`", case.case);
            if !case.left_only.is_empty() {
                out.push_str("\nLeft-only records:\n\n");
                for hex in &case.left_only {
                    let _ = writeln!(out, "- `{hex}`");
                }
            }
            if !case.right_only.is_empty() {
                out.push_str("\nRight-only records:\n\n");
                for hex in &case.right_only {
                    let _ = writeln!(out, "- `{hex}`");
                }
            }
            if case.order_different {
                out.push_str("\n- Order differs within the case\n");
            }
            if !case.byte_divergences.is_empty() {
                out.push_str("\nKeys match, bytes differ:\n\n");
                for divergence in &case.byte_divergences {
                    let _ = writeln!(out, "- `{divergence}`");
                }
            }
        }
        out
    }
}

/// Compare two outgoing traces, grouped by case name.
#[must_use]
pub fn diff_traces(left: &Trace, right: &Trace) -> DiffReport {
    let cross_device = left.device != right.device;
    let left_cases = group_by_case(left);
    let right_cases = group_by_case(right);
    let mut names: BTreeSet<&str> = left_cases.keys().copied().collect();
    names.extend(right_cases.keys().copied());
    let cases = names
        .into_iter()
        .map(|name| {
            let lrec: Vec<&OutgoingRecord> = left_cases.get(name).cloned().unwrap_or_default();
            let rrec: Vec<&OutgoingRecord> = right_cases.get(name).cloned().unwrap_or_default();
            compare_case(name, &lrec, &rrec)
        })
        .collect();
    DiffReport {
        left_device: left.device.clone(),
        right_device: right.device.clone(),
        cross_device,
        left_total: left.records.len(),
        right_total: right.records.len(),
        cases,
    }
}

fn group_by_case(trace: &Trace) -> BTreeMap<&str, Vec<&OutgoingRecord>> {
    let mut grouped: BTreeMap<&str, Vec<&OutgoingRecord>> = BTreeMap::new();
    for record in &trace.records {
        grouped
            .entry(record.case.as_str())
            .or_default()
            .push(record);
    }
    grouped
}

fn compare_case(name: &str, lrec: &[&OutgoingRecord], rrec: &[&OutgoingRecord]) -> CaseDivergence {
    let mut used_right = vec![false; rrec.len()];
    let mut left_only = Vec::new();
    let mut matched: Vec<(usize, usize)> = Vec::new();
    for (li, left) in lrec.iter().enumerate() {
        match rrec
            .iter()
            .enumerate()
            .position(|(ri, right)| !used_right[ri] && right.key == left.key)
        {
            Some(ri) => {
                used_right[ri] = true;
                matched.push((li, ri));
            }
            None => left_only.push(format_hex(&left.request)),
        }
    }
    let right_only: Vec<String> = rrec
        .iter()
        .enumerate()
        .filter(|&(ri, _)| !used_right[ri])
        .map(|(_, r)| format_hex(&r.request))
        .collect();
    let order_different = left_only.is_empty() && right_only.is_empty() && {
        let left_keys: Vec<&[u8]> = matched
            .iter()
            .map(|&(li, _)| lrec[li].key.as_slice())
            .collect();
        let right_keys: Vec<&[u8]> = rrec
            .iter()
            .enumerate()
            .filter(|&(ri, _)| used_right[ri])
            .map(|(_, r)| r.key.as_slice())
            .collect();
        left_keys != right_keys
    };
    let byte_divergences: Vec<String> = matched
        .iter()
        .filter(|&&(li, ri)| lrec[li].request != rrec[ri].request)
        .map(|&(li, ri)| {
            let nibble =
                |record: &OutgoingRecord| record.request.get(3).map_or(0, |byte| byte & 0x0f);
            let tag = if nibble(lrec[li]) == nibble(rrec[ri]) {
                ""
            } else {
                " sw_id"
            };
            format!(
                "{} vs {}{}",
                format_hex(&lrec[li].request),
                format_hex(&rrec[ri].request),
                tag
            )
        })
        .collect();
    CaseDivergence {
        case: name.to_owned(),
        left_only,
        right_only,
        order_different,
        byte_divergences,
    }
}

#[cfg(test)]
mod tests {
    use openlogi_fixture::RequestMatch;

    use super::*;

    fn record(case: &str, request: &[u8]) -> OutgoingRecord {
        OutgoingRecord {
            case: case.to_owned(),
            index: 0,
            request: request.to_vec(),
            key: RequestMatch::Hidpp20.request_key(request),
        }
    }

    fn synth(device: &str, requests: &[&[u8]]) -> Trace {
        Trace {
            device: device.to_owned(),
            records: requests
                .iter()
                .map(|request| record("synthetic", request))
                .collect(),
            issues: Vec::new(),
        }
    }

    #[test]
    fn identical_traces_converge() {
        let requests = [
            [0x11u8, 0x01, 0x00, 0x10, 0x00, 0x00, 0x00],
            [0x11, 0x01, 0x01, 0x02, 0x00, 0x00, 0x00],
        ];
        let borrowed: [&[u8]; 2] = [&requests[0], &requests[1]];
        let report = diff_traces(&synth("a", &borrowed), &synth("a", &borrowed));
        assert!(report.converged());
        assert!(report.render().contains("CONVERGED"));
        assert!(!report.cross_device);
    }

    #[test]
    fn extra_record_is_reported_on_its_side() {
        let left = synth("a", &[&[0x11u8, 1, 0, 0x10][..]]);
        let right = synth("a", &[&[0x11u8, 1, 0, 0x10][..], &[0x11, 1, 1, 0x20]]);
        let report = diff_traces(&left, &right);
        assert_eq!(report.cases[0].left_only.len(), 0);
        assert_eq!(report.cases[0].right_only.len(), 1);
        assert!(!report.converged());
    }

    #[test]
    fn order_difference_is_detected() {
        let first = [0x11u8, 1, 0, 0x10];
        let second = [0x11, 1, 1, 0x20];
        let left = synth("a", &[&first, &second]);
        let right = synth("a", &[&second, &first]);
        let report = diff_traces(&left, &right);
        assert!(report.cases[0].order_different);
        assert!(!report.converged());
    }

    #[test]
    fn sw_id_nibble_divergence_is_flagged() {
        let left = synth("a", &[&[0x10u8, 0x01, 0x00, 0x10, 0x00, 0x00, 0x00][..]]);
        let right = synth("a", &[&[0x10u8, 0x01, 0x00, 0x11, 0x00, 0x00, 0x00][..]]);
        let report = diff_traces(&left, &right);
        assert!(!report.converged());
        assert_eq!(report.cases[0].byte_divergences.len(), 1);
        assert!(report.cases[0].byte_divergences[0].contains("sw_id"));
    }

    #[test]
    fn different_devices_are_flagged_cross_device() {
        let request = [0x11, 1, 0, 0x10];
        let left = synth("device-a", &[&request]);
        let right = synth("device-b", &[&request]);
        let report = diff_traces(&left, &right);
        assert!(report.cross_device);
        assert!(report.render().contains("CROSS-DEVICE"));
    }

    #[test]
    fn markdown_report_follows_the_same_contract_as_plain_render() {
        let request = [0x11u8, 1, 0, 0x10];
        let left = synth("device-a", &[&request]);
        let right = synth("device-b", &[&request, &[0x11, 1, 1, 0x20]]);
        let report = diff_traces(&left, &right);
        let markdown = report.render_markdown();
        assert!(markdown.starts_with("# Diff: `device-a` vs `device-b`"));
        assert!(markdown.contains("- Scope: **CROSS-DEVICE**"));
        assert!(markdown.contains("- Verdict: **DIVERGENCE**"));
        assert!(markdown.contains("Right `device-b`: 2 records"));
        assert!(markdown.contains("Right-only records:"));
        // The plain render and the markdown report must agree on the facts.
        for fact in ["CROSS-DEVICE", "DIVERGENCE", "device-a", "device-b"] {
            assert!(report.render().contains(fact), "plain render lost {fact}");
        }
    }

    #[test]
    fn markdown_converged_report_has_no_case_sections() {
        let request = [0x11u8, 1, 0, 0x10];
        let trace = synth("device-a", &[&request]);
        let report = diff_traces(&trace, &trace);
        let markdown = report.render_markdown();
        assert!(markdown.contains("- Verdict: **CONVERGED**"));
        assert!(!markdown.contains("## Case"));
    }

    #[cfg(feature = "corpus")]
    #[test]
    fn diff_fixtures_compares_the_two_canonical_specimens() {
        let report =
            diff_fixtures("g502-x-lightspeed-001", "g512-001").expect("both fixtures load");
        // Printed under `--nocapture`: the canonical markdown divergence
        // report of the two repository specimens.
        println!("{}", report.render_markdown());
        assert!(report.cross_device);
        assert_eq!(report.left_total, 63);
        assert_eq!(report.right_total, 46);
        assert!(!report.converged());
        let markdown = report.render_markdown();
        assert!(markdown.contains("# Diff: `g502-x-lightspeed-001` vs `g512-001`"));
        assert!(markdown.contains("- Scope: **CROSS-DEVICE**"));
        assert!(markdown.contains("- Verdict: **DIVERGENCE**"));
        assert!(markdown.contains("g502-x-lightspeed-001"));
        assert!(markdown.contains("g512-001"));
    }

    #[cfg(feature = "corpus")]
    #[test]
    fn diff_fixtures_of_the_same_specimen_converges_in_markdown_too() {
        let report = diff_fixtures("g502-x-lightspeed-001", "g502-x-lightspeed-001")
            .expect("g502-x-lightspeed-001 loads");
        assert!(report.converged());
        let markdown = report.render_markdown();
        assert!(markdown.contains("- Verdict: **CONVERGED**"));
        assert!(markdown.contains("- Scope: **SAME-DEVICE**"));
        assert!(!markdown.contains("## Case"));
    }

    #[test]
    fn hidpp20_key_masking_is_not_byte_invariant() {
        let request = [0x10, 0xff, 0x83, 0xb5, 0x03, 0x00, 0x00];
        let key = RequestMatch::Hidpp20.request_key(&request);
        assert_eq!(RequestMatch::Exact.request_key(&request), request);
        assert_ne!(key, request);
        assert_eq!(
            key,
            [0x10, 0xff, 0x83, 0xb0, 0x03, 0x00, 0x00],
            "byte 3 low nibble must be masked out of the key"
        );
    }

    #[cfg(feature = "corpus")]
    #[test]
    fn corpus_traces_validate_clean() {
        let g502 = trace_fixture("g502-x-lightspeed-001").expect("g502 loads");
        let g512 = trace_fixture("g512-001").expect("g512 loads");
        assert!(g502.issues.is_empty(), "{:?}", g502.issues);
        assert!(g512.issues.is_empty(), "{:?}", g512.issues);
        assert_eq!(g502.records.len(), 63);
        assert_eq!(g512.records.len(), 46);
    }

    #[cfg(feature = "corpus")]
    #[test]
    fn corpus_cross_device_diff_diverges_byte_level() {
        let g502 = trace_fixture("g502-x-lightspeed-001").expect("g502 loads");
        let g512 = trace_fixture("g512-001").expect("g512 loads");
        let report = diff_traces(&g502, &g512);
        assert!(report.cross_device);
        assert_eq!(report.left_total, 63);
        assert_eq!(report.right_total, 46);
        assert!(!report.converged());
        let rendered = report.render();
        assert!(rendered.contains("DIVERGENCE"), "{rendered}");
        assert!(rendered.contains("CROSS-DEVICE"));
    }

    #[cfg(feature = "corpus")]
    #[test]
    fn self_comparison_of_a_fixture_converges() {
        let g502 = trace_fixture("g502-x-lightspeed-001").expect("g502 loads");
        let report = diff_traces(&g502, &g502);
        assert!(report.converged(), "{}", report.render());
    }
}
