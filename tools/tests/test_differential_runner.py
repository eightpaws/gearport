#!/usr/bin/env python3
"""WP1 (wave8) · тесты расширения tools/differential_runner.py:
raw-hid records + markdown/json-вывод.

Запуск: python tools/tests/test_differential_runner.py -v
Все временные файлы - в tempfile, вне реальных фикстур.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
REPO_ROOT = TOOLS.parent
sys.path.insert(0, str(TOOLS))

import differential_runner as dr  # noqa: E402

RAW_RECORDS = REPO_ROOT / "fixtures" / "raw-hid" / "g710-001" / "records.json"
FIXTURE_A = REPO_ROOT / "fixtures" / "devices" / "g502-x-lightspeed-001"
FIXTURE_B = REPO_ROOT / "fixtures" / "devices" / "g512-001"


def minimal_records(**overrides) -> dict:
    data = {
        "schema_version": 1,
        "specimen": "test-001",
        "note": "unit test",
        "source": ["docs/specs/g710-protocol.md"],
        "cases": [{
            "name": "single",
            "description": "one step",
            "steps": [{
                "report": 3,
                "payload": "11000000",
                "expect": {"kind": "m-key", "index": 1},
            }],
        }],
    }
    data.update(overrides)
    return data


def write_records(tmp: Path, data: dict) -> Path:
    path = tmp / "records.json"
    path.write_text(json.dumps(data), encoding="utf-8")
    return path


class TestRawRecordsLoading(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="w6f-"))

    def tearDown(self):
        import shutil
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_real_fixture_loads(self):
        data = dr.load_raw_records(RAW_RECORDS)
        self.assertEqual(data["schema_version"], 1)
        self.assertEqual(data["specimen"], "g710-001")
        self.assertEqual(len(data["cases"]), 4)
        steps = [s for c in data["cases"] for s in c["steps"]]
        self.assertEqual(len(steps), 19)
        self.assertEqual({s["report"] for s in steps}, {3, 5, 6, 8, 9})

    def test_missing_file(self):
        with self.assertRaises(dr.RunnerError):
            dr.load_raw_records(self.tmp / "nope.json")

    def test_bad_schema_version(self):
        path = write_records(self.tmp, minimal_records(schema_version=2))
        with self.assertRaises(dr.RunnerError):
            dr.load_raw_records(path)

    def test_missing_specimen(self):
        path = write_records(self.tmp, minimal_records(specimen=None))
        with self.assertRaises(dr.RunnerError):
            dr.load_raw_records(path)

    def test_empty_cases(self):
        path = write_records(self.tmp, minimal_records(cases=[]))
        with self.assertRaises(dr.RunnerError):
            dr.load_raw_records(path)

    def test_bad_report(self):
        data = minimal_records()
        data["cases"][0]["steps"][0]["report"] = "3"
        path = write_records(self.tmp, data)
        with self.assertRaises(dr.RunnerError):
            dr.load_raw_records(path)

    def test_bad_payload_hex(self):
        data = minimal_records()
        data["cases"][0]["steps"][0]["payload"] = "110000zz"
        path = write_records(self.tmp, data)
        with self.assertRaises(dr.RunnerError):
            dr.load_raw_records(path)

    def test_missing_expect_kind(self):
        data = minimal_records()
        data["cases"][0]["steps"][0]["expect"] = {"no_kind": 1}
        path = write_records(self.tmp, data)
        with self.assertRaises(dr.RunnerError):
            dr.load_raw_records(path)


class TestRawPayloadIssues(unittest.TestCase):
    def test_report_3_needs_four_bytes(self):
        self.assertEqual(dr.raw_payload_issues(3, b"\x11\x00\x00\x00"), [])
        self.assertNotEqual(dr.raw_payload_issues(3, b"\x11\x00\x00"), [])

    def test_report_5_needs_seven_bytes(self):
        frame = bytes.fromhex("0501194951ffff")
        self.assertEqual(len(frame), 7)
        self.assertEqual(dr.raw_payload_issues(5, frame), [])

    def test_report_9_allows_12_or_13(self):
        self.assertEqual(dr.raw_payload_issues(9, b"\x00" * 12), [])
        self.assertEqual(dr.raw_payload_issues(9, b"\x00" * 13), [])
        self.assertNotEqual(dr.raw_payload_issues(9, b"\x00" * 11), [])

    def test_unknown_report(self):
        issues = dr.raw_payload_issues(7, b"\x01")
        self.assertTrue(any("unknown" in i.lower() for i in issues))


class TestRawTrace(unittest.TestCase):
    def setUp(self):
        self.trace = dr.build_raw_trace(dr.load_raw_records(RAW_RECORDS))

    def test_grouping_and_keys(self):
        self.assertEqual(self.trace["kind"], "raw-trace")
        self.assertEqual(self.trace["device"], "raw-hid/g710-001")
        self.assertEqual(len(self.trace["records"]), 19)
        cases = sorted({r["case"] for r in self.trace["records"]})
        self.assertEqual(cases, ["backlight", "g-keys", "game-mode", "m1-m3"])
        self.assertEqual(self.trace["issues"], [])
        for rec in self.trace["records"]:
            self.assertEqual(rec["key_hex"], rec["req_hex"])  # never masked
            self.assertEqual(rec["match"], "raw")
            self.assertIn("expect", rec)

    def test_trace_vs_trace_converges(self):
        diff = dr.compare_traces(self.trace, dr.build_raw_trace(
            dr.load_raw_records(RAW_RECORDS)))
        self.assertTrue(diff["converged"])
        self.assertFalse(diff["cross_device"])

    def test_one_changed_byte_diverges(self):
        data = dr.load_raw_records(RAW_RECORDS)
        data["cases"][0]["steps"][0]["payload"] = "12000000"
        other = dr.build_raw_trace(data)
        diff = dr.compare_traces(self.trace, other)
        self.assertFalse(diff["converged"])
        self.assertTrue(diff["only_left"] and diff["only_right"])


class TestMarkdownRendering(unittest.TestCase):
    def test_trace_markdown_structure(self):
        trace = dr.build_raw_trace(dr.load_raw_records(RAW_RECORDS))
        md = dr.render_trace_markdown(trace)
        self.assertIn("# Trace: `raw-hid/g710-001`", md)
        self.assertIn("## Records", md)
        for case in ("m1-m3", "g-keys", "backlight", "game-mode"):
            self.assertIn(case, md)
        self.assertIn("| 3 |", md)  # report id column rendered

    def test_trace_markdown_flags_issues(self):
        trace = dr.build_raw_trace(dr.load_raw_records(RAW_RECORDS))
        trace["records"][0]["issues"] = ["payload has 3 bytes, expected 4"]
        md = dr.render_trace_markdown(trace)
        self.assertIn("\\*", md)  # issue marker on the record row

    def test_diff_markdown_converged_has_no_case_sections(self):
        left = dr.build_trace(dr.load_fixture(FIXTURE_A))
        right = dr.build_trace(dr.load_fixture(FIXTURE_A))
        diff = dr.compare_traces(left, right)
        self.assertTrue(diff["converged"])
        md = dr.render_diff_markdown(diff)
        self.assertEqual(md.count("## Case "), 0)
        self.assertIn("**CONVERGED**", md)
        self.assertIn("**SAME-DEVICE**", md)

    def test_diff_markdown_cross_device_contract(self):
        left = dr.build_trace(dr.load_fixture(FIXTURE_A))
        right = dr.build_trace(dr.load_fixture(FIXTURE_B))
        md = dr.render_diff_markdown(dr.compare_traces(left, right))
        self.assertIn("**CROSS-DEVICE**", md)
        self.assertIn("**DIVERGENCE**", md)
        self.assertIn("Left-only records:", md)
        self.assertIn("Right-only records:", md)
        self.assertIn("## Case `", md)


class TestCliEndToEnd(unittest.TestCase):
    """Прогон подкоманд как их видит пользователь: возвращаемый код и вывод."""

    def run_cli(self, *args: str) -> subprocess.CompletedProcess:
        return subprocess.run(
            [sys.executable, str(TOOLS / "differential_runner.py"), *args],
            capture_output=True, text=True, cwd=str(TOOLS.parent))

    def test_raw_json(self):
        proc = self.run_cli("raw", str(RAW_RECORDS), "--json")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        payload = json.loads(proc.stdout)
        self.assertEqual(payload["kind"], "raw-trace")
        self.assertEqual(len(payload["records"]), 19)
        self.assertEqual(len({r["case"] for r in payload["records"]}), 4)
        self.assertTrue(payload["records"][0]["expect"])

    def test_raw_markdown(self):
        proc = self.run_cli("raw", str(RAW_RECORDS), "--markdown")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("# Trace: `raw-hid/g710-001`", proc.stdout)
        self.assertIn("Records:", proc.stdout)

    def test_raw_default_text(self):
        proc = self.run_cli("raw", str(RAW_RECORDS))
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("== TRACE", proc.stdout)
        self.assertIn("m1-m3", proc.stdout)

    def test_raw_bad_path_exit_2(self):
        proc = self.run_cli("raw", "no/such/records.json")
        self.assertEqual(proc.returncode, 2)
        self.assertIn("error:", proc.stderr)

    def test_raw_out_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "trace.json"
            proc = self.run_cli("raw", str(RAW_RECORDS), "--out", str(out))
            self.assertEqual(proc.returncode, 0, proc.stderr)
            payload = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual(len(payload["records"]), 19)

    def test_trace_markdown_flag(self):
        proc = self.run_cli("trace", str(FIXTURE_A), "--markdown")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("# Trace: `", proc.stdout)

    def test_diff_markdown_flag(self):
        proc = self.run_cli("diff", str(FIXTURE_A), str(FIXTURE_B),
                            "--markdown")
        self.assertEqual(proc.returncode, 1)  # cross-device -> divergence
        self.assertIn("**DIVERGENCE**", proc.stdout)

    def test_selftest_still_green(self):
        proc = self.run_cli("selftest")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("[PASS] raw-records-load", proc.stdout)


if __name__ == "__main__":
    unittest.main(verbosity=2)