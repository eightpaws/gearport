#!/usr/bin/env python3
"""WP7 · тесты LGS-разбора в tools/migrate_plan.py.

Запуск: python tools/tests/test_migrate_plan.py -v
Все операции - в временных каталогах (tempfile), вне реальных конфигов.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(TOOLS))

import migrate_plan as mp  # noqa: E402
import sandbox_apply as sa  # noqa: E402

MINIMAL_XML = """<?xml version="1.0" encoding="utf-8"?>
<profiles xmlns="http://www.logitech.com/Cassandra/2010.7/Profile">
  <profile name="Test" gkeysdk="0" guid="{TESTGUID}">
    <macros>
      <macro name="m1" guid="{MAC1}">
        <keystroke xmlns="http://www.logitech.com/Cassandra/2010.1/Macros/Keystroke">
          <key value="A"/>
        </keystroke>
      </macro>
      <macro name="m2" guid="{MAC2}">
        <mousefunction xmlns="http://www.logitech.com/Cassandra/2010.1/Macros/MouseFunction">
          <task value="dpiup"/>
        </mousefunction>
      </macro>
      <macro name="m3" guid="{MAC3}">
        <multikey xmlns="http://www.logitech.com/Cassandra/2010.1/Macros/MultiKey">
          <mousebutton value="1"/>
        </multikey>
      </macro>
    </macros>
    <assignments>
      <assignment shiftstate="1" backup="false" original="false" contextid="G6" macroguid="{MAC1}"/>
      <assignment shiftstate="2" backup="false" original="false" contextid="G6" macroguid="{MAC1}"/>
      <assignment shiftstate="4" backup="false" original="false" contextid="G7" macroguid="{MAC2}"/>
    </assignments>
    <pointers>
      <pointer devicemodel="Logitech.Gaming.Mouse.Test">
        <mode shiftstate="1">
          <reportrate rate="500"/>
          <dpitable syncxy="1">
            <dpi x="800" y="800" enabled="1"/>
            <dpi x="1600" y="1600" enabled="0"/>
          </dpitable>
          <movement speed="-1" acceleration="1"/>
        </mode>
      </pointer>
    </pointers>
    <backlight devicemodel="Logitech.Gaming.Mouse.Test">
      <mode shiftstate="1" color="#ff0000"/>
    </backlight>
    <script>return 1</script>
  </profile>
</profiles>
"""

MINIMAL_SETTINGS = {
    "current_profile_id": "{TESTGUID}",
    "profiler": {"defaultProfile": "{TESTGUID}", "lastProfile": "{TESTGUID}"},
    "mainapp": {"autostart": True},
    "mainwindow": {"lastUsedDevice": "Logitech.Gaming.Mouse.Test"},
    "mobile": {"service_guid": "{MOBILE_GUID}"},
    "analytics": {"enabled": False},
}


class LgsFixtures(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="wp7-lgs-"))
        (self.root / "profiles").mkdir()
        (self.root / "profiles" / "{TESTGUID}.xml").write_text(
            MINIMAL_XML, encoding="utf-8")
        (self.root / "settings.json").write_text(
            json.dumps(MINIMAL_SETTINGS), encoding="utf-8")

    def tearDown(self):
        import shutil
        shutil.rmtree(self.root, ignore_errors=True)


class TestLgsParseXml(LgsFixtures):
    def test_macros_types(self):
        p = mp.lgs_parse_xml(self.root / "profiles" / "{TESTGUID}.xml")
        types = {m["name"]: m["type"] for m in p["macros"]}
        self.assertEqual(types, {"m1": "keystroke", "m2": "mousefunction",
                                 "m3": "multikey"})

    def test_assignments_grouped_by_contextid(self):
        p = mp.lgs_parse_xml(self.root / "profiles" / "{TESTGUID}.xml")
        by_cid = {a["contextid"]: a for a in p["assignments"]}
        self.assertEqual(by_cid["G6"]["shift_states"], [1, 2])
        self.assertEqual(by_cid["G7"]["shift_states"], [4])

    def test_pointers_and_backlight(self):
        p = mp.lgs_parse_xml(self.root / "profiles" / "{TESTGUID}.xml")
        mode = p["pointers"][0]["modes"][0]
        self.assertEqual(mode["reportrate"], "500")
        self.assertEqual(len(mode["dpi_levels"]), 2)
        self.assertEqual(p["backlight"][0]["modes"][0]["color"], "#ff0000")

    def test_script_length_only(self):
        p = mp.lgs_parse_xml(self.root / "profiles" / "{TESTGUID}.xml")
        self.assertEqual(p["script_bytes"], len(b"return 1"))

    def test_invalid_xml(self):
        bad = self.root / "bad.xml"
        bad.write_text("<profiles><unclosed>", encoding="utf-8")
        p = mp.lgs_parse_xml(bad)
        self.assertIn("error", p)


class TestLgsPlan(LgsFixtures):
    def test_contract_valid(self):
        plan, errors, notes, n = mp._lgs_build(self.root, self.root)
        self.assertEqual(sa.validate_plan(plan), [])
        self.assertEqual(errors, [])
        self.assertGreater(n, 0)
        kinds = {it["target"]["kind"] for it in plan["items"]}
        self.assertTrue({"gearport-macro", "gearport-binding",
                         "gearport-dpi", "gearport-backlight",
                         "gearport-autostart", "gearport-profile"} <= kinds)

    def test_no_secrets_in_plan(self):
        plan, _, _, _ = mp._lgs_build(self.root, self.root)
        blob = json.dumps(plan, ensure_ascii=False)
        self.assertNotIn(MINIMAL_SETTINGS["mobile"]["service_guid"], blob)
        self.assertNotIn("service_guid", blob)

    def test_unlisted_settings_ignored(self):
        # 'analytics' не в белом списке -> не должен попасть в план.
        plan, _, _, _ = mp._lgs_build(self.root, self.root)
        blob = json.dumps(plan, ensure_ascii=False)
        self.assertNotIn("analytics", blob)
        ids = {it["id"] for it in plan["items"]}
        self.assertIn("lgs-autostart", ids)
        self.assertIn("lgs-setting-current_profile_id", ids)

    def test_shiftstates_contract_enum(self):
        plan, _errors, notes, _n = mp._lgs_build(self.root, self.root)
        g7 = next(it for it in plan["items"] if it["id"] == "lgs-binding-G7")
        # shiftstate=4 вне контракта §3 (enum 1/2/3) -> пустой список + note
        self.assertEqual(g7["shift_states"], [])
        self.assertTrue(any("G7" in n for n in notes))

    def test_unique_ids(self):
        plan, _, _, _ = mp._lgs_build(self.root, self.root)
        ids = [it["id"] for it in plan["items"]]
        self.assertEqual(len(ids), len(set(ids)))

    def test_deterministic(self):
        p1, _, _, _ = mp._lgs_build(self.root, self.root)
        p2, _, _, _ = mp._lgs_build(self.root, self.root)
        p1.pop("built_at")
        p2.pop("built_at")
        p1.pop("source")
        p2.pop("source")
        self.assertEqual(p1, p2)

    def test_missing_dir_error(self):
        _, errors, _, n = mp._lgs_build(self.root / "nope", self.root)
        self.assertTrue(errors)
        self.assertEqual(n, 0)

    def test_readonly_no_modification(self):
        import hashlib

        def digests():
            out = {}
            for f in sorted(self.root.rglob("*")):
                if f.is_file():
                    out[f.name] = hashlib.sha256(f.read_bytes()).hexdigest()
            return out

        before = digests()
        mp._lgs_build(self.root, self.root)
        self.assertEqual(before, digests())

    def test_cli_json(self):
        r = subprocess.run(
            [sys.executable, str(TOOLS / "migrate_plan.py"),
             "--lgs", "--json", "--lgs-dir", str(self.root)],
            capture_output=True, text=True, cwd=str(TOOLS))
        self.assertEqual(r.returncode, 0, r.stderr)
        plan = json.loads(r.stdout)
        self.assertEqual(sa.validate_plan(plan), [])

    def test_cli_markdown(self):
        r = subprocess.run(
            [sys.executable, str(TOOLS / "migrate_plan.py"),
             "--lgs", "--lgs-dir", str(self.root)],
            capture_output=True, text=True, cwd=str(TOOLS))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("LGS 9.04", r.stdout)
        self.assertIn("Элементов плана:", r.stdout)


class TestGhubCompat(unittest.TestCase):
    """Существующий G HUB-план не сломан переработкой CLI."""

    def test_missing_db(self):
        plan = mp.plan_for_db(Path("Z:/nonexistent/settings.db"))
        self.assertFalse(plan["ok"])
        self.assertTrue(plan["errors"])

    def test_slot_map_intact(self):
        self.assertEqual(mp.SLOT_BUTTON_MAP["g6"][0], "ButtonId::G6")
        self.assertEqual(mp.SLOT_BUTTON_MAP["g10"][0], "UNMAPPED")


if __name__ == "__main__":
    unittest.main(verbosity=2)