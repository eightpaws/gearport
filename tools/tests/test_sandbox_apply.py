#!/usr/bin/env python3
"""WP7 · тесты песочницы применения MigrationPlan (tools/sandbox_apply.py).

Запуск: python tools/tests/test_sandbox_apply.py -v
Все операции — в временных каталогах (tempfile), вне реальных конфигов.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

TOOLS = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(TOOLS))

import sandbox_apply as sa  # noqa: E402

TMP_ROOT = Path(tempfile.gettempdir()) / "gearport-wp7-tests"


def make_item(iid: str, kind: str, path: str, sha: str | None = None) -> dict:
    return {
        "id": iid,
        "source_ref": {"kind": "ghub-json-path", "path": "profiles.profiles[0]"},
        "target": {"kind": kind, "path": path},
        "sha256": sha or sa.sha256_bytes(iid.encode("utf-8")),
    }


class SandboxApplyTestBase(unittest.TestCase):
    def setUp(self):
        TMP_ROOT.mkdir(parents=True, exist_ok=True)
        self.root = Path(tempfile.mkdtemp(prefix="wp7-", dir=str(TMP_ROOT)))
        self.sandbox = self.root / "sandbox"
        self.plan_file = self.root / "plan.json"

    def tearDown(self):
        import shutil
        shutil.rmtree(self.root, ignore_errors=True)

    def write_plan(self, plan: dict):
        self.plan_file.write_text(json.dumps(plan, indent=2),
                                  encoding="utf-8")
        return self.plan_file

    def run_cli(self, *args: str) -> subprocess.CompletedProcess:
        return subprocess.run(
            [sys.executable, str(TOOLS / "sandbox_apply.py"), *args],
            capture_output=True, text=True, cwd=str(TOOLS))


class TestPlanValidation(SandboxApplyTestBase):
    def test_valid_demo_plan(self):
        errs = sa.validate_plan(sa.demo_plan())
        self.assertEqual(errs, [])

    def test_rejects_unknown_field(self):
        plan = sa.demo_plan()
        plan["status"] = "applied"
        self.assertTrue(sa.validate_plan(plan))

    def test_rejects_wrong_kind(self):
        plan = sa.demo_plan()
        plan["kind"] = "not-a-plan"
        self.assertTrue(sa.validate_plan(plan))

    def test_rejects_bad_source(self):
        plan = sa.demo_plan()
        plan["source"] = {"id": "whatever"}
        self.assertTrue(sa.validate_plan(plan))

    def test_rejects_bad_sha(self):
        plan = sa.demo_plan()
        plan["items"][0]["sha256"] = "XYZ"
        self.assertTrue(sa.validate_plan(plan))

    def test_rejects_duplicate_item_id(self):
        plan = sa.demo_plan()
        plan["items"].append(dict(plan["items"][0]))
        self.assertTrue(sa.validate_plan(plan))


class TestEscapes(SandboxApplyTestBase):
    def test_reloads_none_itemless(self):
        errs = sa.validate_plan(sa.demo_plan())
        self.assertEqual(errs, [])

    def test_absolute_target_rejected(self):
        with self.assertRaises(ValueError):
            sa.resolve_target(self.sandbox, "C:/evil/x.json")

    def test_dotdot_escape_rejected(self):
        self.sandbox.mkdir(parents=True)
        with self.assertRaises(ValueError):
            sa.resolve_target(self.sandbox, "../outside.json")

    def test_empty_path_rejected(self):
        with self.assertRaises(ValueError):
            sa.resolve_target(self.sandbox, "")


class TestSandboxGuard(SandboxApplyTestBase):
    def test_real_config_overlap_rejected(self):
        fake_cfg = self.root / "real-config"
        with patch.object(sa, "real_config_dirs", return_value=[fake_cfg]):
            with self.assertRaises(RuntimeError):
                sa.ensure_sandbox(str(fake_cfg / "sub"))
            with self.assertRaises(RuntimeError):
                # песочница не должна быть самими конфигами
                sa.ensure_sandbox(str(fake_cfg))


class TestApplyVerify(SandboxApplyTestBase):
    def setUp(self):
        super().setUp()
        self.plan = sa.demo_plan()
        self.plan_sha = sa.sha256_bytes(
            self.write_plan(self.plan).read_bytes())

    def _apply(self, **kw) -> tuple[dict, int]:
        sb = sa.ensure_sandbox(str(self.sandbox))
        return sa.cmd_apply(self.plan, self.plan_sha, sb, **kw)

    def test_apply_writes_targets(self):
        report, rc = self._apply()
        self.assertEqual(rc, 0)
        self.assertTrue(report["ok"])
        self.assertEqual(len(report["written"]), 3)
        self.assertEqual(report["skipped"], [])
        for w in report["written"]:
            p = self.sandbox / w["path"]
            self.assertTrue(p.is_file(), f"нет файла {p}")
        state = json.loads((self.sandbox / ".gearport" /
                            "apply-state.json").read_text(encoding="utf-8"))
        self.assertEqual(state["status"], "applied")

    def test_idempotent_second_apply(self):
        self._apply()
        report, rc = self._apply()
        self.assertEqual(rc, 0)
        self.assertEqual(len(report["written"]), 0)
        self.assertEqual(len(report["skipped"]), 3)
        # файлы не менялись
        for w in report["skipped"]:
            self.assertTrue((self.sandbox / w["path"]).is_file())

    def test_verify_ok_then_tamper_fails(self):
        self._apply()
        report, rc = sa.cmd_verify(self.sandbox)
        self.assertEqual(rc, 0, str(report))
        self.assertTrue(report["ok"])
        # портим один файл — verify должен падать
        p = self.sandbox / "profiles/main/profile.json"
        p.write_text("garbage", encoding="utf-8")
        report, rc = sa.cmd_verify(self.sandbox)
        self.assertEqual(rc, 6)
        self.assertFalse(report["ok"])
        self.assertEqual(len(report["mismatches"]), 1)

    def test_expired_plan_rejected_without_force(self):
        old = self.plan
        old["built_at"] = "2020-01-01T00:00:00Z"
        report, rc = self._apply()
        self.assertEqual(rc, 4)
        # с --force проходит и факт логируется
        report, rc = self._apply(force=True)
        self.assertEqual(rc, 0)
        self.assertTrue(report["forced"])

    def test_duplicate_target_paths_rejected(self):
        self.plan["items"].append(make_item(
            "dup", "gearport-profile", "profiles/main/profile.json"))
        self.plan_sha = sa.sha256_bytes(
            self.write_plan(self.plan).read_bytes())
        report, rc = self._apply()
        self.assertEqual(rc, 2)
        self.assertIn("дублирующаяся", report["error"])

    def test_backup_then_rollback_restores_bytes(self):
        # предзаполняем одну цель старым содержимым — она должна
        # восстановиться байт-в-байт; созданная — удалиться
        target = self.sandbox / "profiles/main/profile.json"
        target.parent.mkdir(parents=True, exist_ok=True)
        original = b'{"old": true}\n'
        target.write_bytes(original)
        self._apply()
        self.assertFalse(target.read_bytes() == original)  # перезаписан
        report, rc = sa.cmd_rollback(self.sandbox)
        self.assertEqual(rc, 0, str(report))
        self.assertTrue(report["ok"])
        self.assertEqual(target.read_bytes(), original)  # байт-в-байт
        # файлы, которых не было (was_absent), удалены
        self.assertFalse((self.sandbox / "profiles/main/dpi.json").exists())
        self.assertFalse((self.sandbox / "settings/autostart.json").exists())
        state = json.loads((self.sandbox / ".gearport" /
                            "apply-state.json").read_text(encoding="utf-8"))
        self.assertEqual(state["status"], "rolled_back")

    def test_rollback_without_apply_fails(self):
        with self.assertRaises(RuntimeError):
            sa.cmd_rollback(self.sandbox)

    def test_backup_files_created(self):
        self._apply()
        bdir = self.sandbox / ".gearport" / "backups" / self.plan_sha
        markers = list(bdir.glob("*.absent"))
        # 3 цели, все были отсутствовали -> 3 .absent-маркера
        self.assertEqual(len(markers), 3)


class TestCLIEndToEnd(SandboxApplyTestBase):
    def test_demo_apply_verify_rollback(self):
        plan_file = self.root / "demo-plan.json"
        r = self.run_cli("demo", "--plan", str(plan_file))
        self.assertEqual(r.returncode, 0, r.stderr)
        sandbox = str(self.root / "sb")
        r = self.run_cli("apply", "--plan", str(plan_file),
                         "--sandbox", sandbox, "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        applied = json.loads(r.stdout)
        self.assertTrue(applied["ok"])
        r = self.run_cli("verify", "--plan", str(plan_file),
                         "--sandbox", sandbox, "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        r = self.run_cli("rollback", "--plan", str(plan_file),
                         "--sandbox", sandbox, "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        # после rollback песочница пуста (все цели были absent)
        left = [p for p in (self.root / "sb").rglob("*")
                if p.is_file() and ".gearport" not in str(p)]
        self.assertEqual(left, [])

    def test_cli_rejects_bad_plan(self):
        bad = self.root / "bad.json"
        bad.write_text('{"kind": "wrong"}', encoding="utf-8")
        r = self.run_cli("apply", "--plan", str(bad))
        self.assertEqual(r.returncode, 2)

    def test_cli_missing_plan(self):
        r = self.run_cli("apply", "--plan", str(self.root / "nope.json"))
        self.assertEqual(r.returncode, 2)


if __name__ == "__main__":
    unittest.main(verbosity=2)