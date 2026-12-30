#!/usr/bin/env python3
"""WP1 (wave5) - differential runner prototype (Gearport).

Compares two traces of outgoing records taken from fixture cassettes
(every exchange.request is a report the host writes to the device) and
prints a divergence report. Outgoing records are grouped per device, so
each fixture is compared inside its own device scope.

Key rules mirror the Rust owners:

- Request keys: gearport-fixture::RequestMatch::request_key
  (crates/gearport-fixture/src/schema.rs):
    exact   -> raw bytes
    hidpp20 -> byte[3] &= 0xF0 when len >= 4 and the request starts with
               0x10 or 0x11 (normalize_hidpp20, schema.rs:1001)
- Frame widths: ReportSupport::validate_report (schema.rs:798):
    0x10 -> 7 bytes, 0x11 -> 20 bytes, 0x12 -> 64 bytes;
    0x10 on a long_only channel is an error.
- Divergence comparison is byte-exact, never masked (docs/specs/
  fixtures-replay.md section 5.3): a record that matches under the
  hidpp20 key but differs in the sw_id nibble is reported separately,
  because require_complete() would pass while the written bytes differ.
- Cross-device comparison is flagged, never trusted: cassettes of two
  different devices are not one trace (section 5.2.4). The projected
  view (feature byte + report arguments, device index and sw_id nibble
  removed) is the only meaningful cross-device projection.

Usage:
    python tools/differential_runner.py trace  <fixture-dir> [--json] [--markdown] [--out FILE]
    python tools/differential_runner.py diff <fixture-dir-a> <fixture-dir-b> [--json] [--markdown]
    python tools/differential_runner.py raw <records.json> [--json] [--markdown] [--out FILE]
    python tools/differential_runner.py selftest [--fixture-a DIR] [--fixture-b DIR] [--json]

Raw-hid records (`fixtures/raw-hid/<specimen>/records.json`, report ids
3/5/6/8/9, G710+ second-interface layout per docs/specs/g710-protocol.md
sections 4-6) are loaded by the `raw` subcommand; they never enter the
HID++ fixture corpus (ReportSupport knows only 0x10/0x11/0x12). Every
command renders as plain text, `--json` (structured) or `--markdown`
(the same contract as `DiffReport::render_markdown()` in
crates/gearport-qa/src/differential.rs: scope, totals, `## Case`
sections, verdict).

Exit codes:
    0  converged (no divergence inside the comparable scope; same device)
    1  divergence found (cross-device comparisons always diverge by design)
    2  input or schema error
"""

from __future__ import annotations

import argparse
import contextlib
import io
import json
import sys
from collections import Counter
from pathlib import Path

REPORT_WIDTHS = {0x10: 7, 0x11: 20, 0x12: 64}
REPO_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_FIXTURES = REPO_ROOT / "fixtures" / "devices"


class RunnerError(Exception):
    """Input or schema problem; the runner exits with code 2."""


# --------------------------------------------------------------------------
# key rules (prototype copy of the decision owned by gearport-fixture)
# --------------------------------------------------------------------------


def normalize_hidpp20(request: bytes) -> bytes:
    """Mirror of gearport-fixture normalize_hidpp20 (schema.rs:1001)."""
    out = bytearray(request)
    if len(out) >= 4 and out[0] in (0x10, 0x11):
        out[3] &= 0xF0
    return bytes(out)


def request_key(match_mode: str, request: bytes) -> bytes:
    if match_mode == "exact":
        return request
    if match_mode == "hidpp20":
        return normalize_hidpp20(request)
    raise RunnerError(f"unknown request_match '{match_mode}'")


def decode_hex(text: str) -> bytes:
    lowered = text.strip().lower()
    try:
        raw = bytes.fromhex(lowered)
    except ValueError as exc:
        raise RunnerError(f"not a hex string: {text!r}") from exc
    if lowered != text:
        raise RunnerError(f"hex must be lowercase: {text!r}")
    return raw


def validate_width(request: bytes, report_support: str) -> list[str]:
    """Mirror of ReportSupport::validate_report (schema.rs:798)."""
    if not request:
        return ["request is empty"]
    issues = []
    rid = request[0]
    expected = REPORT_WIDTHS.get(rid)
    if expected is None:
        return [f"unsupported report id 0x{rid:02x}"]
    if len(request) != expected:
        issues.append(
            f"has length {len(request)}, expected {expected} "
            f"for report id 0x{rid:02x}"
        )
    if report_support == "long_only" and rid == 0x10:
        issues.append("uses a short report on a long-only channel")
    return issues


# --------------------------------------------------------------------------
# fixture loading and trace building
# --------------------------------------------------------------------------


def route_label(profile: dict) -> str:
    for inv in profile.get("inventories") or []:
        rec = inv.get("receiver")
        if rec:
            return (
                f"receiver {rec.get('name') or '?'} "
                f"vid=0x{rec.get('vendor_id') or 0:04x} "
                f"pid=0x{rec.get('product_id') or 0:04x}"
            )
    if profile.get("standalone"):
        return "direct (standalone)"
    return "route unknown"


def load_fixture(path: Path) -> dict:
    path = Path(path)
    for name in ("manifest.json", "profile.json", "cases"):
        if not (path / name).exists():
            raise RunnerError(f"{path}: not a fixture directory (missing {name})")
    manifest = json.loads((path / "manifest.json").read_text(encoding="utf-8"))
    profile = json.loads((path / "profile.json").read_text(encoding="utf-8"))
    if manifest.get("schema_version") != 1:
        raise RunnerError(f"{path}: unsupported manifest schema_version")
    cases = {}
    for entry in manifest["cases"]:
        name = entry["name"]
        cpath = path / "cases" / f"{name}.json"
        if not cpath.exists():
            raise RunnerError(f"{path}: case '{name}' has no cassette file")
        data = json.loads(cpath.read_text(encoding="utf-8"))
        if data.get("schema_version") != 1:
            raise RunnerError(f"{cpath}: unsupported cassette schema_version")
        if data.get("name") != name:
            raise RunnerError(f"{cpath}: name does not match manifest")
        if data.get("channel") != entry["channel"]:
            raise RunnerError(f"{cpath}: channel does not match manifest")
        cases[name] = {"meta": entry, "data": data}
    extra = sorted(p.stem for p in (path / "cases").glob("*.json"))
    extra = [n for n in extra if n not in cases]
    if extra:
        raise RunnerError(f"{path}: cassette files not in manifest: {extra}")
    return {"manifest": manifest, "profile": profile, "cases": cases}


def build_trace(fixture: dict) -> dict:
    """Outgoing records of one fixture, grouped per device node."""
    manifest = fixture["manifest"]
    trace = {
        "kind": "trace",
        "device": manifest["id"],
        "profile_id": manifest.get("profile_id"),
        "route": route_label(fixture["profile"]),
        "records": [],
        "issues": [],
    }
    for entry in manifest["cases"]:
        cdata = fixture["cases"][entry["name"]]["data"]
        support = cdata["report_support"]
        for idx, ex in enumerate(cdata["exchanges"]):
            req = decode_hex(ex["request"])
            mode = ex["request_match"]
            issues = validate_width(req, support)
            key = request_key(mode, req)
            trace["issues"].extend(
                f"{entry['name']}#{idx}: {issue}" for issue in issues
            )
            trace["records"].append({
                "case": entry["name"],
                "idx": idx,
                "node": entry["relationship"]["device"],
                "report_id": f"0x{req[0]:02x}",
                "match": mode,
                "req_hex": req.hex(),
                "req_len": len(req),
                "key_hex": key.hex(),
                "required": bool(ex.get("required", True)),
                "issues": issues,
            })
    return trace


# --------------------------------------------------------------------------
# raw-hid records (fixtures/raw-hid/<specimen>/records.json)
#
# Second-interface reports of the G710+ stand (docs/specs/g710-protocol.md
# sections 4-6). Layout is a documented hypothesis until the USBPcap
# capture (g710-hidpp10-ids.md section 5), so validation here is advisory:
# payload-width problems become issues on the record, never hard errors.
# These records never enter the HID++ corpus (ReportSupport knows only
# 0x10/0x11/0x12), so they are compared as exact raw byte keys only.
# --------------------------------------------------------------------------

RAW_REPORT_IDS = {3, 5, 6, 8, 9}
# report id -> allowed payload lengths (g710-protocol.md sections 4-6):
#   3: 4-byte key event (KEY_MACRO* / KEY_MACRO_RECORD_START)
#   5: 0x0305 game-mode frame, report byte INCLUDED (7 bytes)
#   6: LED nibble (leds << 4)
#   8: backlight brightness
#   9: 12 bytes = 6 keys x 2 bytes, or 13 zero bytes = mirroring off
RAW_PAYLOAD_LENGTHS = {
    3: (4,),
    5: (7,),
    6: (1,),
    8: (1,),
    9: (12, 13),
}


def load_raw_records(path: Path) -> dict:
    """Load fixtures/raw-hid/<specimen>/records.json (schema_version 1)."""
    path = Path(path)
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except FileNotFoundError as exc:
        raise RunnerError(f"{path}: no such file") from exc
    if data.get("schema_version") != 1:
        raise RunnerError(f"{path}: unsupported schema_version")
    specimen = data.get("specimen")
    if not specimen or not isinstance(specimen, str):
        raise RunnerError(f"{path}: 'specimen' is required")
    cases = data.get("cases")
    if not isinstance(cases, list) or not cases:
        raise RunnerError(f"{path}: 'cases' must be a non-empty list")
    for case in cases:
        name = case.get("name")
        if not name or not isinstance(name, str):
            raise RunnerError(f"{path}: case without 'name'")
        steps = case.get("steps")
        if not isinstance(steps, list) or not steps:
            raise RunnerError(f"{path}: case '{name}' has no steps")
        for idx, step in enumerate(steps):
            report = step.get("report")
            if not isinstance(report, int) or report < 1:
                raise RunnerError(
                    f"{path}: {name}#{idx}: 'report' must be a positive int")
            payload = step.get("payload")
            if not isinstance(payload, str):
                raise RunnerError(
                    f"{path}: {name}#{idx}: 'payload' must be a hex string")
            decode_hex(payload)  # validates lowercase hex
            expect = step.get("expect")
            if not isinstance(expect, dict) or "kind" not in expect:
                raise RunnerError(
                    f"{path}: {name}#{idx}: 'expect' with 'kind' is required")
    return data


def raw_payload_issues(report: int, payload: bytes) -> list[str]:
    """Advisory layout checks for one raw-hid record (spec sections 4-6)."""
    issues = []
    if report not in RAW_REPORT_IDS:
        issues.append(f"unknown raw-HID report id {report}")
        return issues
    allowed = RAW_PAYLOAD_LENGTHS[report]
    if len(payload) not in allowed:
        variants = "|".join(str(n) for n in allowed)
        issues.append(
            f"payload has {len(payload)} bytes, expected {variants} "
            f"for report id {report}"
        )
    return issues


def build_raw_trace(records: dict) -> dict:
    """Outgoing records of one raw-hid specimen, grouped per case."""
    specimen = records["specimen"]
    trace = {
        "kind": "raw-trace",
        "device": f"raw-hid/{specimen}",
        "profile_id": None,
        "route": "raw-hid (second interface)"
                 + (f" via {', '.join(records['source'])}"
                    if records.get("source") else ""),
        "source_file": None,
        "note": records.get("note"),
        "records": [],
        "issues": [],
    }
    for case in records["cases"]:
        for idx, step in enumerate(case["steps"]):
            report = step["report"]
            payload = decode_hex(step["payload"])
            issues = raw_payload_issues(report, payload)
            trace["issues"].extend(
                f"{case['name']}#{idx}: {issue}" for issue in issues
            )
            trace["records"].append({
                "case": case["name"],
                "idx": idx,
                "node": "device-1",
                "report_id": f"0x{report:02x}",
                "match": "raw",
                "req_hex": payload.hex(),
                "req_len": len(payload),
                "key_hex": payload.hex(),  # exact raw bytes, never masked
                "required": True,
                "issues": issues,
                "expect": step["expect"],
            })
    return trace


# --------------------------------------------------------------------------
# divergence comparison
# --------------------------------------------------------------------------


def projected_key(record: dict) -> tuple | None:
    """Cross-device projection: feature byte + report arguments.

    The device index (byte[1]) and the sw_id nibble are device-local by
    construction, so the projected key drops both. A 7-byte short frame
    carries its 3 data bytes; the 20-byte long frame carries the same
    data zero-padded (see production channel widening in schema.rs,
    ReportSupport::LongOnly). The projected args are therefore padded
    to 16 bytes with 0x00.

    Frames without an argument section (fewer than 5 bytes - raw-hid
    feature writes like a bare LED byte) carry nothing to project and
    are skipped.
    """
    raw = bytes.fromhex(record["req_hex"])
    if len(raw) < 5:
        return None
    args = raw[4:].ljust(16, b"\x00")
    return (raw[2], args)


def compare_traces(left: dict, right: dict) -> dict:
    cross = left["device"] != right["device"]
    result = {
        "kind": "diff",
        "left_device": left["device"],
        "right_device": right["device"],
        "cross_device": cross,
        "left_total": len(left["records"]),
        "right_total": len(right["records"]),
        "cases": [],
        "only_left": [],
        "only_right": [],
        "order_different": False,
        "swid_nibble_divergences": [],
    }

    left_cases = {r["case"] for r in left["records"]}
    right_cases = {r["case"] for r in right["records"]}
    for case in sorted(left_cases | right_cases):
        lrec = [r for r in left["records"] if r["case"] == case]
        rrec = [r for r in right["records"] if r["case"] == case]
        lcount, rcount = Counter(r["key_hex"] for r in lrec), Counter(
            r["key_hex"] for r in rrec
        )
        l_excess, r_excess = lcount - rcount, rcount - lcount

        entry = {
            "case": case,
            "left_total": len(lrec),
            "right_total": len(rrec),
            "left_only": [],
            "right_only": [],
            "projection_shared": [],
        }

        used = Counter()
        for r in lrec:
            k = r["key_hex"]
            if l_excess[k] > used[k]:
                used[k] += 1
                entry["left_only"].append(r["req_hex"])
                result["only_left"].append({"case": case, "req_hex": r["req_hex"]})
        used = Counter()
        for r in rrec:
            k = r["key_hex"]
            if r_excess[k] > used[k]:
                used[k] += 1
                entry["right_only"].append(r["req_hex"])
                result["only_right"].append({"case": case, "req_hex": r["req_hex"]})

        shared_l = [r["key_hex"] for r in lrec
                    if l_excess[r["key_hex"]] == 0]
        shared_r = [r["key_hex"] for r in rrec
                    if r_excess[r["key_hex"]] == 0]
        if lcount == rcount and shared_l != shared_r:
            entry["order_different"] = True
            result["order_different"] = True

        lproj: dict[tuple, dict] = {}
        for r in lrec:
            k = projected_key(r)
            if k is not None:
                lproj.setdefault(k, r)
        rproj: dict[tuple, dict] = {}
        for r in rrec:
            k = projected_key(r)
            if k is not None:
                rproj.setdefault(k, r)
        for k in sorted(set(lproj) & set(rproj), key=repr):
            l_side, r_side = lproj[k], rproj[k]
            item = {
                "feature": f"0x{k[0]:02x}",
                "args_hex": k[1].hex(),
                "left_req": l_side["req_hex"],
                "right_req": r_side["req_hex"],
                "bytes_identical": l_side["req_hex"] == r_side["req_hex"],
            }
            if not item["bytes_identical"]:
                nib_l = bytes.fromhex(l_side["req_hex"])[3] & 0x0F
                nib_r = bytes.fromhex(r_side["req_hex"])[3] & 0x0F
                item["swid_nibble_diverges"] = nib_l != nib_r
                if item["swid_nibble_diverges"]:
                    marker = {
                        "case": case,
                        "feature": item["feature"],
                        "left_req": l_side["req_hex"],
                        "right_req": r_side["req_hex"],
                    }
                    result["swid_nibble_divergences"].append(marker)
            entry["projection_shared"].append(item)

        result["cases"].append(entry)

    result["converged"] = (
        not result["only_left"]
        and not result["only_right"]
        and not result["order_different"]
        and not result["swid_nibble_divergences"]
    )
    return result


# --------------------------------------------------------------------------
# rendering
# --------------------------------------------------------------------------


def render_trace(trace: dict, out) -> None:
    out(f"== TRACE {trace['device']} ({trace['route']})")
    for rec in trace["records"]:
        flag = "" if not rec["issues"] else " [" + "; ".join(rec["issues"]) + "]"
        out(
            f"  {rec['case']:24s} #{rec['idx']:02d} "
            f"{rec['report_id']} {rec['match']:8s} "
            f"req={rec['req_hex']} key=***{flag}"
        )
    for issue in trace["issues"]:
        out(f"  ! validation: {issue}")


def render_diff(diff: dict, out) -> None:
    tag = "CROSS-DEVICE" if diff["cross_device"] else "SAME-DEVICE"
    out(f"== DIFF {diff['left_device']} <-> {diff['right_device']} [{tag}]")
    if diff["cross_device"]:
        out(
            "  note: cassettes of different devices are not one trace "
            "(fixtures-replay.md 5.2.4); byte-level keys below differ by "
            "construction, the projected view is the comparable one"
        )
    for case in diff["cases"]:
        interesting = (
            case["left_only"]
            or case["right_only"]
            or case.get("order_different")
            or case["projection_shared"]
        )
        if not interesting:
            continue
        out(
            f"  case {case['case']}: left={case['left_total']} "
            f"right={case['right_total']}"
        )
        for hex_ in case["left_only"]:
            out(f"    LEFT-ONLY   {hex_}")
        for hex_ in case["right_only"]:
            out(f"    RIGHT-ONLY  {hex_}")
        for item in case["projection_shared"]:
            note = " [sw_id nibble diverges]" if item.get("swid_nibble_diverges") else ""
            same = " bytes==" if item.get("bytes_identical") else " bytes!="
            out(
                f"    PROJECTED{same} feature={item['feature']} "
                f"args={item['args_hex']}{note}"
            )
    verdict = "CONVERGED" if diff["converged"] else "DIVERGENCE"
    if diff["cross_device"] and diff["converged"]:
        verdict += " (projection only)"
    out(
        f"  verdict: {verdict} (left_total={diff['left_total']}, "
        f"right_total={diff['right_total']})"
    )


def render_trace_markdown(trace: dict) -> str:
    lines = [
        f"# Trace: `{trace['device']}`",
        "",
        f"- Route: {trace['route']}",
        f"- Records: {len(trace['records'])}",
    ]
    if trace.get("note"):
        lines.append(f"- Note: {trace['note']}")
    if trace["issues"]:
        lines.append("")
        lines.append("## Validation issues")
        lines.append("")
        for issue in trace["issues"]:
            lines.append(f"- {issue}")
    lines.append("")
    lines.append("## Records")
    lines.append("")
    lines.append("| Case | # | Report | Match | Request | Key |")
    lines.append("|---|---|---|---|---|---|")
    for rec in trace["records"]:
        flag = " \\*" if rec["issues"] else ""
        lines.append(
            f"| {rec['case']} | {rec['idx']} | {rec['report_id']} "
            f"| {rec['match']} | `{rec['req_hex']}`{flag} "
            f"| `{rec['key_hex']}` |"
        )
    if any(rec["issues"] for rec in trace["records"]):
        lines.append("")
        lines.append("\\* record carries validation issues; see the "
                     "issues column in the JSON output")
    lines.append("")
    return "\n".join(lines)


def render_diff_markdown(diff: dict) -> str:
    tag = "CROSS-DEVICE" if diff["cross_device"] else "SAME-DEVICE"
    lines = [
        f"# Diff: `{diff['left_device']}` vs `{diff['right_device']}`",
        "",
        f"- Scope: **{tag}**",
    ]
    if diff["cross_device"]:
        lines.append("- Note: cassettes of different devices are not one "
                     "trace; byte-level keys differ by construction")
    lines.append(f"- Left `{diff['left_device']}`: {diff['left_total']} records")
    lines.append(f"- Right `{diff['right_device']}`: {diff['right_total']} records")
    verdict = "CONVERGED" if diff["converged"] else "DIVERGENCE"
    if diff["cross_device"] and diff["converged"]:
        verdict += " (projection only)"
    lines.append(f"- Verdict: **{verdict}**")
    for case in diff["cases"]:
        if not (case["left_only"] or case["right_only"]
                or case.get("order_different")):
            continue
        lines.append("")
        lines.append(f"## Case `{case['case']}`")
        lines.append("")
        if case["left_only"]:
            lines.append("Left-only records:")
            lines.append("")
            for hex_ in case["left_only"]:
                lines.append(f"- `{hex_}`")
            lines.append("")
        if case["right_only"]:
            lines.append("Right-only records:")
            lines.append("")
            for hex_ in case["right_only"]:
                lines.append(f"- `{hex_}`")
            lines.append("")
        if case.get("order_different"):
            lines.append("- Order differs under equal key multiset")
            lines.append("")
    lines.append("")
    return "\n".join(lines)


# --------------------------------------------------------------------------
# commands
# --------------------------------------------------------------------------


def cmd_trace(args: argparse.Namespace) -> int:
    trace = build_trace(load_fixture(Path(args.fixture)))
    payload = dict(trace)
    payload["source_dir"] = str(Path(args.fixture).resolve())
    if args.out_file:
        Path(args.out_file).write_text(
            json.dumps(payload, indent=2, ensure_ascii=False) + "\n",
            encoding="utf-8",
        )
        print(f"wrote {args.out_file}")
        return 0
    if args.as_json:
        print(json.dumps(payload, indent=2, ensure_ascii=False))
    elif args.as_markdown:
        print(render_trace_markdown(trace))
    else:
        render_trace(trace, print)
    return 0 if not trace["issues"] else 1


def cmd_diff(args: argparse.Namespace) -> int:
    left = build_trace(load_fixture(Path(args.left)))
    right = build_trace(load_fixture(Path(args.right)))
    for issue in left["issues"] + right["issues"]:
        print(f"  validation: {issue}", file=sys.stderr)
    diff = compare_traces(left, right)
    exit_code = 0 if diff["converged"] and not diff["cross_device"] else 1
    if args.as_json:
        print(json.dumps({
            "kind": "diff",
            "left": left,
            "right": right,
            "comparison": diff,
        }, indent=2, ensure_ascii=False))
    elif args.as_markdown:
        print(render_diff_markdown(diff))
    else:
        render_diff(diff, print)
    return exit_code


def cmd_raw(args: argparse.Namespace) -> int:
    records = load_raw_records(Path(args.records))
    trace = build_raw_trace(records)
    payload = dict(trace)
    payload["source_file"] = str(Path(args.records).resolve())
    if args.out_file:
        Path(args.out_file).write_text(
            json.dumps(payload, indent=2, ensure_ascii=False) + "\n",
            encoding="utf-8",
        )
        print(f"wrote {args.out_file}")
        return 0
    if args.as_json:
        print(json.dumps(payload, indent=2, ensure_ascii=False))
    elif args.as_markdown:
        print(render_trace_markdown(trace))
    else:
        render_trace(trace, print)
    return 0 if not trace["issues"] else 1


def make_synthetic_traces() -> tuple[dict, dict]:
    """Two one-record traces that diverge only in the sw_id nibble."""

    def trace(device: str, req_hex: str) -> dict:
        raw = bytes.fromhex(req_hex)
        return {
            "kind": "trace",
            "device": device,
            "route": "synthetic",
            "issues": [],
            "records": [{
                "case": "synthetic", "idx": 0, "node": "device-1",
                "report_id": "0x10", "match": "hidpp20",
                "req_hex": raw.hex(), "req_len": len(raw),
                "key_hex": normalize_hidpp20(raw).hex(),
                "required": True, "issues": [],
            }],
        }

    # Same sw_id byte word (0x10) and same key after masking, but the
    # software-ID nibble differs: 0x10 -> 0 vs 0x11 -> 1. A replay armed
    # with the hidpp20 key consumes both; the written bytes differ.
    return (
        trace("synthetic-a", "10010010000000"),
        trace("synthetic-a", "10010011000000"),
    )


def cmd_selftest(args: argparse.Namespace) -> int:
    checks = []

    def check(name: str, ok: bool, detail: str = "") -> None:
        checks.append({"name": name, "ok": bool(ok), "detail": detail})

    dir_a = Path(args.fixture_a) if args.fixture_a else DEFAULT_FIXTURES / "g502-x-lightspeed-001"
    dir_b = Path(args.fixture_b) if args.fixture_b else DEFAULT_FIXTURES / "g512-001"
    t_a = build_trace(load_fixture(dir_a))
    t_b = build_trace(load_fixture(dir_b))

    # 1. both fixtures build a clean trace on device-1
    check("trace-loads",
          t_a["records"] and t_b["records"] and not t_a["issues"] and not t_b["issues"],
          f"{len(t_a['records'])} + {len(t_b['records'])} records, no issues")
    check("cases-count-7",
          len({r["case"] for r in t_a["records"]}) == 7
          and len({r["case"] for r in t_b["records"]}) == 7)
    check("node-device-1",
          all(r["node"] == "device-1" for r in t_a["records"] + t_b["records"]))

    # 2. section 5.2.2 fact: every g502 cassette opens with the exact key
    #    '10ff83b5030000' (feature 0x1b04 via 0xff), which is NOT
    #    invariant under hidpp20 masking: require_complete() would pass
    #    on the masked key while the written bytes differ.
    exact = [r for r in t_a["records"] if r["match"] == "exact"]
    check("g502-exact-1b04-key",
          len(exact) == 7
          and all(r["req_hex"] == "10ff83b5030000" for r in exact)
          and len({r["case"] for r in exact}) == 7,
          "one exact 0x1b04 line per cassette (7 cases)")
    mask = normalize_hidpp20(bytes.fromhex("10ff83b5030000"))
    check("mask-is-not-invariant", mask.hex() == "10ff83b0030000",
          "masked key differs from raw bytes")

    # 3. g512 is long_only: every record is a 20-byte 0x11 frame
    check("long-only-frames",
          all(r["report_id"] == "0x11" and r["req_len"] == 20
              for r in t_b["records"]))

    # 4. cross-device diff: byte scope never converges, projection does
    x = compare_traces(t_a, t_b)
    check("diff-flags-cross-device", x["cross_device"])
    total_shared = sum(len(c["projection_shared"]) for c in x["cases"])
    check("projection-shared-found", total_shared > 0,
          f"{total_shared} shared projected keys")

    # independent recollection: a record is either a matched pair key or
    # surplus on the writing side (only_left / only_right).
    exp_lo = exp_ro = 0
    for entry in x["cases"]:
        lrec = [r for r in t_a["records"] if r["case"] == entry["case"]]
        rrec = [r for r in t_b["records"] if r["case"] == entry["case"]]
        lc = Counter(r["key_hex"] for r in lrec)
        rc = Counter(r["key_hex"] for r in rrec)
        common = set(lc) & set(rc)
        exp_lo += len(lrec) - sum(min(lc[k], rc[k]) for k in common)
        exp_ro += len(rrec) - sum(min(lc[k], rc[k]) for k in common)
    check("partition-conservation",
          len(x["only_left"]) == exp_lo and len(x["only_right"]) == exp_ro,
          f"left {len(x['only_left'])}/{exp_lo}, "
          f"right {len(x['only_right'])}/{exp_ro}")

    # 5. synthetic sw_id divergence detection (same device, masked keys
    #    equal, raw bytes differ in byte[3] nibble only)
    syn_a, syn_b = make_synthetic_traces()
    syn = compare_traces(syn_a, syn_b)
    check("synthetic-swid-detected",
          len(syn["swid_nibble_divergences"]) == 1
          and syn["swid_nibble_divergences"][0]["left_req"] == "10010010000000"
          and syn["swid_nibble_divergences"][0]["right_req"] == "10010011000000")

    # 6. same-device self-comparison converges
    selfdiff = compare_traces(t_a, build_trace(load_fixture(dir_a)))
    check("self-comparison-converges", selfdiff["converged"])

    # 7. raw-hid records (fixtures/raw-hid/g710-001/records.json): 4 cases,
    #    19 steps, reports 3/5/6/8/9, layout per g710-protocol.md sections 4-6
    raw_path = REPO_ROOT / "fixtures" / "raw-hid" / "g710-001" / "records.json"
    try:
        raw_records = load_raw_records(raw_path)
        raw_trace = build_raw_trace(raw_records)
        check("raw-records-load",
              len(raw_trace["records"]) == 19
              and len({r["case"] for r in raw_trace["records"]}) == 4
              and not raw_trace["issues"],
              "19 records in 4 cases, no layout issues")
        check("raw-records-md-render",
              "m1-m3" in render_trace_markdown(raw_trace)
              and "## Records" in render_trace_markdown(raw_trace))
    except (RunnerError, OSError) as exc:
        check("raw-records-load", False, str(exc))

    # render the live reports while running the real commands
    buf = io.StringIO()
    with contextlib.redirect_stdout(buf):
        cmd_trace(argparse.Namespace(
            fixture=str(dir_a), as_json=False, as_markdown=False,
            out_file=None))
        cmd_trace(argparse.Namespace(
            fixture=str(dir_b), as_json=False, as_markdown=False,
            out_file=None))
        cmd_diff(argparse.Namespace(
            left=str(dir_a), right=str(dir_b), as_json=False,
            as_markdown=False))
    rendered = buf.getvalue()

    if args.as_json:
        print(json.dumps({"checks": checks, "rendered": rendered},
                         indent=2, ensure_ascii=False))
    else:
        print(rendered)
        print("== SELFTEST")
        for c in checks:
            status = "PASS" if c["ok"] else "FAIL"
            suffix = f" ({c['detail']})" if c["detail"] else ""
            print(f"  [{status}] {c['name']}{suffix}")
    failed = [c for c in checks if not c["ok"]]
    return 0 if not failed else 1


# --------------------------------------------------------------------------
# entry point
# --------------------------------------------------------------------------


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Differential runner prototype: compare outgoing "
                    "fixture records by device.",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_trace = sub.add_parser("trace", help="build one device's outgoing trace")
    p_trace.add_argument("fixture", help="fixture directory")
    p_trace.add_argument("--json", dest="as_json", action="store_true")
    p_trace.add_argument("--markdown", dest="as_markdown", action="store_true")
    p_trace.add_argument("--out", dest="out_file", help="write trace JSON here")
    p_trace.set_defaults(func=cmd_trace)

    p_diff = sub.add_parser("diff", help="compare two fixture traces")
    p_diff.add_argument("left", help="fixture directory A")
    p_diff.add_argument("right", help="fixture directory B")
    p_diff.add_argument("--json", dest="as_json", action="store_true")
    p_diff.add_argument("--markdown", dest="as_markdown", action="store_true")
    p_diff.set_defaults(func=cmd_diff)

    p_raw = sub.add_parser(
        "raw",
        help="trace fixtures/raw-hid/<specimen>/records.json",
    )
    p_raw.add_argument("records", help="raw-hid records.json path")
    p_raw.add_argument("--json", dest="as_json", action="store_true")
    p_raw.add_argument("--markdown", dest="as_markdown", action="store_true")
    p_raw.add_argument("--out", dest="out_file", help="write trace JSON here")
    p_raw.set_defaults(func=cmd_raw)

    p_st = sub.add_parser("selftest", help="run the built-in checks")
    p_st.add_argument("--fixture-a", help="override fixture A directory")
    p_st.add_argument("--fixture-b", help="override fixture B directory")
    p_st.add_argument("--json", dest="as_json", action="store_true")
    p_st.set_defaults(func=cmd_selftest)

    args = parser.parse_args(argv)
    if not hasattr(args, "as_markdown"):
        args.as_markdown = False
    try:
        return args.func(args)
    except (RunnerError, OSError, KeyError, json.JSONDecodeError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())