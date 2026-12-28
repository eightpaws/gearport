#!/usr/bin/env python3
"""WP2 (72h-C-w2e) · тесты tools/vendor_autostart_audit.py на mock-данных.

Запуск: python tools/tests/test_vendor_autostart_audit.py -v
Реальный реестр и планировщик не трогаются: все проверки - на фиктивных
данных (dict/списки), плюс один прогон CLI --mock в подпроцессе.
"""

from __future__ import annotations

import json
import subprocess
import sys
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(TOOLS))

import vendor_autostart_audit as vaa  # noqa: E402


def fake_read_dword(table):
    """read_dword(hive_path, name) поверх словаря; ключ - (путь, имя)."""
    return lambda path, name: table.get((path, name))


CLEAN = {
    (r"SOFTWARE\Policies\Microsoft\Windows\Device Metadata",
     "PreventDeviceMetadataFromNetwork"): 1,
    (r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
     "ExcludeWUDriversInQualityUpdate"): 1,
    (r"SOFTWARE\Policies\Microsoft\Windows\DriverSearching",
     "SearchOrderConfig"): 0,
    (r"SOFTWARE\Policies\Microsoft\Windows\DeviceInstall\Restrictions",
     "DenyDeviceIDs"): 1,
    (r"SOFTWARE\Policies\Microsoft\Windows\DeviceInstall\Restrictions",
     "DenyDeviceIDsRetroactive"): 1,
    (vaa.SERVICE_REGISTRY_ROOT + r"\LGHUBUpdaterService", "Start"): 4,
    (vaa.SERVICE_REGISTRY_ROOT + r"\LogiRegistryService", "Start"): 4,
    (vaa.SERVICE_REGISTRY_ROOT + r"\OptionsPlusUpdaterService", "Start"): 4,
}


def clean_registry() -> dict:
    """Фиктивный реестр без следов Logi-стека и с целевыми политиками."""
    reg = dict(CLEAN)
    return reg


def audit_with(table, deny_list=None, tasks=None, autorun=()):
    """Собирает отчёт на фиктивных данных; возвращает (report, ред.)"""
    report = vaa.AuditReport(generated_at="test")
    read_dword = fake_read_dword(table)
    read_key = lambda p, s: (deny_list or [])  # noqa: E731
    vaa.audit_registry_policies(read_dword, read_key, report)
    vaa.audit_vendor_services(read_dword, report)
    vaa.audit_autorun(list(autorun), report)
    vaa.audit_scheduled_tasks(tasks or [], report)
    return report


def sev(report, fid):
    return next(f.severity for f in report.findings if f.id == fid)


class TestRegistryPolicies(unittest.TestCase):
    def test_clean_policies_report_ok(self):
        report = audit_with(clean_registry())
        for fid in ("reg.preventdevicemetadatafromnetwork",
                    "reg.excludewudriversinqualityupdate",
                    "reg.searchorderconfig",
                    "reg.denydeviceids",
                    "reg.denydeviceidsretroactive"):
            self.assertEqual(sev(report, fid), "ok", fid)

    def test_missing_policy_is_warn(self):
        table = clean_registry()
        del table[(r"SOFTWARE\Policies\Microsoft\Windows\Device Metadata",
                   "PreventDeviceMetadataFromNetwork")]
        report = audit_with(table)
        self.assertEqual(
            sev(report, "reg.preventdevicemetadatafromnetwork"), "warn")

    def test_wrong_value_is_info(self):
        table = clean_registry()
        table[(r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
               "ExcludeWUDriversInQualityUpdate")] = 0
        report = audit_with(table)
        self.assertEqual(
            sev(report, "reg.excludewudriversinqualityupdate"), "info")

    def test_hardware_vid_in_deny_list_is_fail(self):
        # спека §5 п.1: HWID железа Logitech в запрете - самое опасное
        report = audit_with(
            clean_registry(),
            deny_list=["USB\\VID_046D&PID_C52B", "USB\\VID_1234&PID_5678"])
        self.assertEqual(
            sev(report, "reg.denydeviceids.hardware"), "fail")

    def test_deny_list_without_hardware_is_ok(self):
        report = audit_with(
            clean_registry(), deny_list=["USB\\VID_9999&PID_0001"])
        self.assertIsNone(next((f for f in report.findings
                                if f.id == "reg.denydeviceids.hardware"),
                               None))


class TestVendorServices(unittest.TestCase):
    def test_service_absent_is_ok(self):
        table = clean_registry()
        report = audit_with(table)
        self.assertEqual(sev(report, "svc.lghubupdaterservice"), "ok")

    def test_enabled_service_warns_and_offers_rollback(self):
        table = clean_registry()
        table[(vaa.SERVICE_REGISTRY_ROOT + r"\LGHUBUpdaterService",
               "Start")] = 2
        report = audit_with(table)
        self.assertEqual(sev(report, "svc.lghubupdaterservice"), "warn")
        rec = next(r for r in report.recommendations
                   if r.id == "svc.lghubupdaterservice")
        self.assertIn("sc config", rec.command)
        self.assertEqual(rec.rollback_command,
                         'sc config "LGHUBUpdaterService" start= 2')
        self.assertEqual(rec.rollback_to, "EXACT: Start=2")

    def test_disabled_service_is_ok(self):
        table = clean_registry()
        table[(vaa.SERVICE_REGISTRY_ROOT + r"\LGHUBUpdaterService",
               "Start")] = 4
        report = audit_with(table)
        self.assertEqual(sev(report, "svc.lghubupdaterservice"), "ok")

    def test_unreadable_service_is_info(self):
        def boom(path, name):
            raise OSError("denied")
        report = vaa.AuditReport(generated_at="test")
        vaa.audit_vendor_services(boom, report)
        self.assertEqual(sev(report, "svc.lghubupdaterservice.read"), "info")


class TestAutorun(unittest.TestCase):
    def test_no_logi_entries_ok(self):
        report = audit_with(clean_registry(),
                           autorun=[("HKCU:\\...\\Run", "OfficeClickToRun",
                                    "C:\\office.exe")])
        self.assertEqual(sev(report, "autorun.logi"), "ok")

    def test_yandex_atlogin_not_a_vendor_hit(self):
        # регресс: "--atlogin" содержит "logi" - не вендор
        report = audit_with(clean_registry(),
                           autorun=[("HKCU:\\...\\Run",
                                    "YandexBrowserAutoLaunch_A414E",
                                    "C:\\Yandex\\browser.exe --atlogin")])
        self.assertEqual(sev(report, "autorun.logi"), "ok")

    def test_logi_autorun_warns_with_rollback(self):
        report = audit_with(clean_registry(),
                           autorun=[("HKCU:\\...\\Run", "GHUB",
                                    "C:\\LGHUB\\lghub.exe")])
        self.assertEqual(sev(report, "autorun.ghub"), "warn")
        rec = next(r for r in report.recommendations
                   if r.id == "autorun.remove")
        self.assertIn("reg delete", rec.command)
        self.assertIn("reg add", rec.rollback_command)
        self.assertIn("EXACT", rec.rollback_to)


class TestScheduledTasks(unittest.TestCase):
    def test_vendor_task_detected(self):
        tasks = [{"task_name": "LGS10",
                  "task_to_run": r"C:\Program Files\Logitech\LGS\lgs.exe",
                  "status": "Ready"},
                 {"task_name": "EdgeTask", "task_to_run": "C:\\edge.exe",
                  "status": "Ready"}]
        report = vaa.AuditReport(generated_at="test")
        vaa.audit_scheduled_tasks(tasks, report)
        self.assertEqual(sev(report, "task.lgs10"), "info")
        self.assertIsNone(next((f for f in report.findings
                                    if f.subject == "EdgeTask"), None))
        rec = next(r for r in report.recommendations if r.id == "tasks.disable")
        self.assertIn("schtasks /change", rec.command)
        self.assertIn("/enable", rec.rollback_command)

    def test_no_vendor_tasks_ok(self):
        report = vaa.AuditReport(generated_at="test")
        vaa.audit_scheduled_tasks(
            [{"task_name": "EdgeTask", "task_to_run": "C:\\edge.exe"}],
            report)
        self.assertEqual(sev(report, "tasks.logi"), "ok")


class TestReportSerialization(unittest.TestCase):
    def test_report_is_json_serializable(self):
        report = audit_with(clean_registry())
        d = report.to_dict()
        blob = json.dumps(d, ensure_ascii=False)
        self.assertIn("summary", d)
        self.assertEqual(d["summary"]["verdict"], "ok")
        self.assertGreater(len(d["findings"]), 0)

    def test_mock_data_cli_run(self):
        # --mock не трогает реальный хост; код 1 = есть находки
        proc = subprocess.run(
            [sys.executable, str(TOOLS / "vendor_autostart_audit.py"),
             "--mock"],
            capture_output=True, text=True, cwd=str(TOOLS))
        self.assertEqual(proc.returncode, 1)
        self.assertIn("PreventDeviceMetadataFromNetwork", proc.stdout)
        self.assertIn("USB\\\\VID_046D", proc.stdout)

    def test_mock_data_markdown_has_rollback_section(self):
        report = vaa.build_audit(vaa.mock_data())
        md = vaa.render_markdown(report)
        self.assertIn("## Рекомендации (с откатом)", md)
        self.assertIn("Откат к:", md)

    def test_build_audit_skip_tasks(self):
        report = vaa.build_audit(vaa.mock_data(), skip_tasks=True)
        self.assertEqual(
            next((f.id for f in report.findings if f.area == "tasks"),
                 None), None)


class TestReadOnlyGuarantee(unittest.TestCase):
    """Инструмент не пишет: реестр открывается только на чтение,
    единственные команды - текст рекомендаций, schtasks - только /query."""

    def test_no_write_apis_in_module(self):
        src = (TOOLS / "vendor_autostart_audit.py").read_text(
            encoding="utf-8")
        for forbidden in ("winreg.SetValue", "winreg.SetValueEx",
                          "winreg.CreateKey", "winreg.DeleteKey",
                          "winreg.DeleteValue", "KEY_SET_VALUE",
                          "KEY_WRITE", "KEY_ALL_ACCESS",
                          "WriteFile", "shutil", "os.remove"):
            self.assertNotIn(forbidden, src,
                             f"запрещённый примитив записи: {forbidden}")

    def test_subprocess_only_query(self):
        src = (TOOLS / "vendor_autostart_audit.py").read_text(
            encoding="utf-8")
        call_lines = [ln for ln in src.splitlines()
                      if '"schtasks", "/query"' in ln]
        self.assertEqual(len(call_lines), 1)
        self.assertIn("/query", call_lines[0])
        self.assertNotIn("/change", call_lines[0])
        # в отчёте/рекомендациях только /change-текст, не вызов
        self.assertNotIn('chmod', src)

    def test_registry_open_read_only(self):
        src = (TOOLS / "vendor_autostart_audit.py").read_text(
            encoding="utf-8")
        self.assertIn("winreg.KEY_READ", src)
        self.assertNotIn("KEY_WRITE", src)


class TestPlanMode(unittest.TestCase):
    """--plan: политика/ключи блокировки + команды отката; ничего не
    применяет (только текст команд в плане)."""

    def build(self, table, deny_list=None, tasks=None, autorun=()):
        reg = {}
        for k, v in table.items():
            reg[k if len(k) == 3 else (vaa.HKLM,) + k] = v
        for place, name, command in autorun:
            reg[("HKCU", place, name)] = command
        data = {"registry": reg,
                "deny_list": deny_list or [],
                "tasks": tasks or []}
        return vaa.build_plan(data)

    def test_plan_is_json_serializable_and_not_applied(self):
        plan = self.build(clean_registry())
        d = plan.to_dict()
        blob = json.dumps(d, ensure_ascii=False)
        self.assertIn('"applied": false', blob)
        self.assertEqual(plan.applied, False)
        self.assertEqual(d["kind"], "gearport-autostart-block-plan")
        self.assertGreater(d["summary"]["items_total"], 0)

    def test_missing_policy_gets_set_command_and_delete_rollback(self):
        table = clean_registry()
        del table[(r"SOFTWARE\Policies\Microsoft\Windows\Device Metadata",
                   "PreventDeviceMetadataFromNetwork")]
        plan = self.build(table)
        item = next(i for i in plan.items
                    if i.id == "plan.reg.preventdevicemetadatafromnetwork")
        self.assertEqual(item.action, "set")
        self.assertIn("reg add", item.command)
        self.assertIn("PreventDeviceMetadataFromNetwork", item.command)
        self.assertEqual(item.rollback_command,
                         'reg delete "HKLM\\SOFTWARE\\Policies\\Microsoft'
                         '\\Windows\\Device Metadata" /v '
                         'PreventDeviceMetadataFromNetwork /f')
        self.assertIn("отсутствовало", item.rollback_to)

    def test_wrong_value_keeps_old_value_for_rollback(self):
        table = clean_registry()
        table[(r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
               "ExcludeWUDriversInQualityUpdate")] = 0
        plan = self.build(table)
        item = next(i for i in plan.items
                    if i.id == "plan.reg.excludewudriversinqualityupdate")
        self.assertEqual(item.action, "set")
        self.assertEqual(item.rollback_command,
                         'reg add "HKLM\\SOFTWARE\\Policies\\Microsoft'
                         '\\Windows\\WindowsUpdate" /v '
                         'ExcludeWUDriversInQualityUpdate /t REG_DWORD /d 0 /f')
        self.assertIn("EXACT: ExcludeWUDriversInQualityUpdate=0",
                      item.rollback_to)

    def test_matching_policy_is_freeze(self):
        plan = self.build(clean_registry())
        item = next(i for i in plan.items
                    if i.id == "plan.reg.searchorderconfig")
        self.assertEqual(item.action, "freeze")

    def test_enabled_service_plan_disables_with_exact_rollback(self):
        table = clean_registry()
        table[(vaa.SERVICE_REGISTRY_ROOT + r"\LGHUBUpdaterService",
               "Start")] = 2
        plan = self.build(table)
        item = next(i for i in plan.items
                    if i.id == "plan.svc.lghubupdaterservice")
        self.assertEqual(item.action, "disable")
        self.assertEqual(item.command,
                         'sc config "LGHUBUpdaterService" start= disabled')
        self.assertEqual(item.rollback_command,
                         'sc config "LGHUBUpdaterService" start= 2')
        self.assertIn("EXACT: Start=2", item.rollback_to)

    def test_hardware_vid_gets_fix_item(self):
        # спека §5 п.1: HWID железа удаляется из запрет-списка
        plan = self.build(clean_registry(),
                          deny_list=["USB\\VID_046D&PID_C52B"])
        item = next(i for i in plan.items
                    if i.id == "plan.denylist.remove_hwid")
        self.assertEqual(item.action, "fix")
        self.assertIn("USB\\VID_046D", item.command)
        self.assertIn("reg delete", item.command)

    def test_non_hardware_vid_not_in_fix_items(self):
        plan = self.build(clean_registry(),
                          deny_list=["USB\\VID_9999&PID_0001"])
        self.assertIsNone(next((i for i in plan.items
                                if i.id == "plan.denylist.remove_hwid"),
                               None))

    def test_autorun_entry_remove_command(self):
        plan = self.build(clean_registry(), autorun=[
            ("HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
             "GHUB", "C:\\LGHUB\\lghub.exe")])
        item = next(i for i in plan.items
                    if i.id == "plan.autorun.ghub")
        self.assertEqual(item.action, "remove")
        self.assertIn("reg delete", item.command)
        self.assertIn("reg add", item.rollback_command)
        self.assertIn("EXACT", item.rollback_to)

    def test_vendor_task_disable_command(self):
        plan = self.build(clean_registry(), tasks=[
            {"task_name": "LGS10",
             "task_to_run": r"C:\Program Files\Logitech\lgs.exe",
             "status": "Ready"}])
        item = next(i for i in plan.items
                    if i.id == "plan.task.lgs10")
        self.assertEqual(item.action, "disable")
        self.assertIn("/disable", item.command)
        self.assertIn("/enable", item.rollback_command)

    def test_skip_tasks_excludes_task_items(self):
        data = vaa.mock_data()
        plan = vaa.build_plan(data, skip_tasks=True)
        self.assertIsNone(next((i for i in plan.items
                                if i.area == "tasks"), None))

    def test_plan_mock_cli_exit_zero_and_json(self):
        proc = subprocess.run(
            [sys.executable, str(TOOLS / "vendor_autostart_audit.py"),
             "--mock", "--plan"],
            capture_output=True, text=True, cwd=str(TOOLS))
        self.assertEqual(proc.returncode, 0, proc.stderr)
        d = json.loads(proc.stdout)
        self.assertEqual(d["kind"], "gearport-autostart-block-plan")
        self.assertFalse(d["applied"])
        self.assertGreater(d["summary"]["items_total"], 0)

    def test_plan_markdown_shows_commands_not_executed(self):
        md = vaa.render_plan_markdown(self.build(clean_registry()))
        self.assertIn("План блокировки автоустановки", md)
        self.assertIn("Применение (текст)", md)
        self.assertIn("План не применён", md)

    def test_plan_writes_json_file(self):
        # --plan OUT.json: файл с валидным JSON, тот же состав, что stdout
        import tempfile
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "plan.json"
            proc = subprocess.run(
                [sys.executable, str(TOOLS / "vendor_autostart_audit.py"),
                 "--mock", "--plan", str(out)],
                capture_output=True, text=True, cwd=str(TOOLS))
            self.assertEqual(proc.returncode, 0, proc.stderr)
            d = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual(d["kind"], "gearport-autostart-block-plan")
            self.assertFalse(d["applied"])
            self.assertGreater(d["summary"]["items_total"], 0)

    def test_collect_errors_become_plan_notes(self):
        # ошибки сбора данных не валят план: фиксируются заметкой
        import tempfile
        import unittest.mock as mock
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "plan.json"
            with mock.patch.object(
                    vaa, "collect_host_data",
                    return_value={"registry": {}, "deny_list": [],
                                  "tasks": [],
                                  "errors": ["schtasks: доступ запрещён"]}):
                rc = vaa.main(["--plan", str(out)])
            self.assertEqual(rc, 0)
            blob = out.read_text(encoding="utf-8")
            self.assertIn("schtasks: доступ запрещён", blob)
            self.assertIn("ошибка сбора (план неполон)", blob)


if __name__ == "__main__":
    unittest.main()
