#!/usr/bin/env python3
"""WP2 (72h-C-w2e) · read-only аудит настроек Windows против каналов
автоустановки софта производителя (Logitech).

Контракт политик и имён служб - `docs/specs/vendor-autoinstall-block.md`
(§3-§7). Инструмент НИЧЕГО не меняет: только чтение реестра
(HKLM/HKCU) и `schtasks /query`. Рекомендации и откат - текст в отчёте.

Проверяемые области:
  1. Device Metadata: HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\Device
     Metadata\\PreventDeviceMetadataFromNetwork (спека §4);
  2. WU-драйверы: HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate\\
     ExcludeWUDriversInQualityUpdate и DriverSearching\\SearchOrderConfig
     (спека §3);
  3. DeviceInstall Restrictions: DenyDeviceIDs, DenyDeviceIDsRetroactive
     (спека §5); жёсткая граница - HWID `USB\\VID_046D&PID_...` в
     запрет-списке не допускается (ломает железо);
  4. Вендорские службы (спека §7): LGHUBUpdaterService, LogiRegistryService,
     OptionsPlusUpdaterService - наличие, Start, ImagePath;
  5. Автозапуск: HKCU/HKLM ...\\Run и StartupApproved\\Run с именем/командой,
     содержащей logi|ghub;
  6. Плановые задачи: `schtasks /query` с фильтром по имени/команде.

Usage:
    python tools/vendor_autostart_audit.py [--json OUT.json]
                                          [--markdown OUT.md]
                                          [--skip-tasks]
                                          [--plan [OUT.json]]

Режим `--plan` формирует план блокировки автоустановки софта
производителя (политики/ключи §3-§7 + команды и EXACT-откат по §9)
и НИЧЕГО не применяет: команды - текст в плане.

Коды выхода:
    0 - аудит выполнен, findings нет или только info/ok;
    1 - аудит выполнен, есть находки уровня warn/fail;
    2 - ошибка сбора данных (реестр/schtasks недоступен).

Python 3.10+, без сторонних зависимостей.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import platform
import re
import sys
from dataclasses import asdict, dataclass, field
from pathlib import Path

TOOL_NAME = "vendor_autostart_audit"
TOOL_VERSION = "1.0"
SPEC_REF = "docs/specs/vendor-autoinstall-block.md"

# --- контракт политик (спека §3-§7) -----------------------------------------

HKLM = "HKEY_LOCAL_MACHINE"

POLICY_PATHS = {
    "device_metadata_policies": r"SOFTWARE\Policies\Microsoft\Windows\Device Metadata",
    "windowsupdate": r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
    "driver_searching": r"SOFTWARE\Policies\Microsoft\Windows\DriverSearching",
    "deviceinstall_restrictions": r"SOFTWARE\Policies\Microsoft\Windows\DeviceInstall\Restrictions",
}

# путь -> (имя значения, целевое значение по спеке)
POLICY_VALUES = {
    "device_metadata_policies": ("PreventDeviceMetadataFromNetwork", 1),
    "windowsupdate": ("ExcludeWUDriversInQualityUpdate", 1),
    "driver_searching": ("SearchOrderConfig", 0),  # "не искать в WU"; фиксирует чистая ВМ (спека §3, §10)
    "deviceinstall_restrictions": ("DenyDeviceIDs", 1),
    "deviceinstall_retroactive": ("DenyDeviceIDsRetroactive", 1),
}

# Службы и процессы (спека §7): имя -> (ImagePath, продукты)
VENDOR_SERVICES = {
    "LGHUBUpdaterService": "lghub.exe, lghub_agent.exe, lghub_updater.exe",
    "LogiRegistryService": "LCore.exe",
    "OptionsPlusUpdaterService": "logioptionsplus* (_agent, _appbroker, _updater)",
}

# авторан: имена/команды вендора. Ложные срабатывания типа "atlog-in"
# (Yandex --atlogin) отсекает негативный lookahead: logi без 'n' хвоста.
VENDOR_NAME_RE = re.compile(r"(logi(?!n)|ghub)", re.IGNORECASE)

# жёсткая граница (спека §5 п.1): HWID железа Logitech в запрете недопустим
HARDWARE_VID = "USB\\VID_046D"

SERVICE_REGISTRY_ROOT = r"SYSTEM\CurrentControlSet\Services"

SEVERITY_ORDER = {"ok": 0, "info": 1, "warn": 2, "fail": 3}


# --- модель ------------------------------------------------------------------

@dataclass
class Finding:
    id: str
    severity: str          # ok | info | warn | fail
    area: str              # metadata | windowsupdate | deviceinstall | services | autorun | tasks | errors
    subject: str
    detail: str
    recommendation: str | None = None


@dataclass
class Recommendation:
    id: str
    area: str
    action: str
    command: str
    rollback_command: str
    rollback_to: str       # EXACT-значение/состояние для откат (спека §9)
    requires: str = "elevated prompt; чистой-machine-проверка (спека §10)"


@dataclass
class AuditReport:
    tool: str = TOOL_NAME
    version: str = TOOL_VERSION
    generated_at: str = ""
    host: dict = field(default_factory=dict)
    sections: dict = field(default_factory=dict)
    findings: list = field(default_factory=list)
    recommendations: list = field(default_factory=list)
    errors: list = field(default_factory=list)

    def add(self, finding: Finding, recommendation: Recommendation | None = None):
        self.findings.append(finding)
        if recommendation is not None:
            self.recommendations.append(recommendation)

    def worst_severity(self) -> str:
        return max((f.severity for f in self.findings),
                   key=lambda s: SEVERITY_ORDER.get(s, 0),
                   default="ok")

    def to_dict(self) -> dict:
        d = asdict(self)
        d["summary"] = {
            "verdict": self.worst_severity(),
            "findings_total": len(self.findings),
            "findings_by_severity": {
                s: sum(1 for f in self.findings if f.severity == s)
                for s in ("fail", "warn", "info", "ok")
            },
            "recommendations_total": len(self.recommendations),
            "errors_total": len(self.errors),
        }
        return d


# --- 1-3. реестровые политики (только чтение) -------------------------------

def audit_registry_policies(
    read_dword,                       # (hive_path, value_name) -> int | str | None
    read_key_values,                  # (hive_path, subkey) -> list[str]
    report: AuditReport,
):
    """Читает политики §3-§5; ничего не пишет."""
    checks = [
        ("device_metadata_policies", "PreventDeviceMetadataFromNetwork",
         "metadata", "Канал Device Metadata (спека §4)"),
        ("windowsupdate", "ExcludeWUDriversInQualityUpdate",
         "windowsupdate", "WU-драйверы (спека §3)"),
        ("driver_searching", "SearchOrderConfig",
         "windowsupdate", "поиск драйверов в WU (спека §3)"),
        ("deviceinstall_restrictions", "DenyDeviceIDs",
         "deviceinstall", "стоп-кран установки (спека §5)"),
        ("deviceinstall_retroactive", "DenyDeviceIDsRetroactive",
         "deviceinstall", "ретроактивный стоп-кран (спека §5)"),
    ]
    for path_key, value_name, area, label in checks:
        reg_key = ("deviceinstall_restrictions"
                   if path_key == "deviceinstall_retroactive" else path_key)
        path = POLICY_PATHS[reg_key]
        got = read_dword(path, value_name)
        want = POLICY_VALUES[path_key][1]
        fid = f"reg.{value_name.lower()}"
        if got is None:
            report.add(Finding(
                id=fid, severity="warn", area=area, subject=value_name,
                detail=f"{label}: значение отсутствует "
                       f"(HKLM\\{path}\\{value_name})"))
        elif got != want:
            report.add(Finding(
                id=fid, severity="info", area=area, subject=value_name,
                detail=f"{label}: {value_name}={got}, целевое по спеке {want}"))
        else:
            report.add(Finding(
                id=fid, severity="ok", area=area, subject=value_name,
                detail=f"{label}: {value_name}={got}"))

    # жёсткая граница (§5 п.1): HWID железа Logitech в запрет-списке
    deny_sub = r"DenyDeviceIDs"
    try:
        deny_list = read_key_values(
            POLICY_PATHS["deviceinstall_restrictions"], deny_sub)
    except Exception as exc:  # noqa: BLE001
        deny_list = []
        report.add(Finding(
            id="reg.denydeviceids.read", severity="info", area="deviceinstall",
            subject="DenyDeviceIDs",
            detail=f"подраздел {deny_sub} не читается: {exc}"))
    violators = [v for v in deny_list
                 if v.upper().startswith(HARDWARE_VID)]
    if deny_list:
        report.add(Finding(
            id="reg.denydeviceids.list", severity="info", area="deviceinstall",
            subject="DenyDeviceIDs",
            detail=f"{len(deny_list)} HWID в запрет-списке"))
    if violators:
        report.add(Finding(
            id="reg.denydeviceids.hardware", severity="fail",
            area="deviceinstall", subject="DenyDeviceIDs",
            detail=f"запрет-список содержит HWID железа Logitech: {violators} "
                   f"(спека §5 п.1: ломает инбоксовый драйвер)"))


# --- 4. вендорские службы ----------------------------------------------------

def audit_vendor_services(read_dword, report: AuditReport,
                          services_registry_root: str = SERVICE_REGISTRY_ROOT):
    """Наличие/Start вендорских служб (спека §7). Только чтение."""
    for svc, products in VENDOR_SERVICES.items():
        path = f"{services_registry_root}\\{svc}"
        fid = f"svc.{svc.lower()}"
        try:
            start = read_dword(path, "Start")
        except Exception as exc:  # noqa: BLE001
            report.add(Finding(
                id=fid + ".read", severity="info", area="services",
                subject=svc, detail=f"не читается: {exc}"))
            continue
        if start is None:
            report.add(Finding(
                id=fid, severity="ok", area="services", subject=svc,
                detail=f"служба не установлена ({products})"))
            continue
        if start == 4:
            report.add(Finding(
                id=fid, severity="ok", area="services", subject=svc,
                detail=f"установлена, Start=4 (отключена)"))
        else:
            start_names = {0: "boot", 1: "system", 2: "auto", 3: "manual"}
            report.add(Finding(
                id=fid, severity="warn", area="services", subject=svc,
                detail=f"установлена, Start={start} "
                       f"({start_names.get(start, '?')}) - автозапуск возможен",
                recommendation=f"отключить: sc config {svc} start= disabled"))
            report.recommendations.append(Recommendation(
                id=fid, area="services",
                action=f"отключить службу {svc}",
                command=f'sc config "{svc}" start= disabled',
                rollback_command=f'sc config "{svc}" start= {start}',
                rollback_to=f"EXACT: Start={start}"))


# --- 5. автозапуск -----------------------------------------------------------

def audit_autorun(entries, report: AuditReport):
    """entries: list[(place, name, command)] - уже прочитанные записи."""
    found = [e for e in entries if VENDOR_NAME_RE.search(e[1] + " " + e[2])]
    if not found:
        report.add(Finding(
            id="autorun.logi", severity="ok", area="autorun",
            subject="Run/StartupApproved",
            detail="записей автозапуска Logitech/G HUB не найдено"))
        return
    for place, name, command in found:
        report.add(Finding(
            id=f'autorun.{name.lower()}', severity="warn", area="autorun",
            subject=name,
            detail=f"{place}\\{name} = {command}"))
    report.recommendations.append(Recommendation(
        id="autorun.remove", area="autorun",
        action=f"удалить {len(found)} запис(ей) автозапуска Logitech/G HUB",
        command="reg delete \"<Run ключ>\" /v \"<имя>\" /f",
        rollback_command="reg add \"<Run ключ>\" /v \"<имя>\" /t REG_SZ /d \"<orig>\" /f",
        rollback_to="EXACT: исходные значения из снимка до удаления (спека §9)"))


# --- 6. плановые задачи (только чтение) --------------------------------------

def audit_scheduled_tasks(tasks, report: AuditReport):
    """tasks: list[{task_name, run_as, status, next_run_time, task_to_run}]."""
    matched = [t for t in tasks
               if VENDOR_NAME_RE.search(t.get("task_name", "") + " "
                                       + t.get("task_to_run", ""))]
    if not matched:
        report.add(Finding(
            id="tasks.logi", severity="ok", area="tasks", subject="schtasks",
            detail="задач планировщика с Logitech/G HUB не найдено"))
        return
    for t in matched:
        report.add(Finding(
            id=f'task.{t.get("task_name", "?").lower().replace(" ", "_")}',
            severity="info", area="tasks", subject=t["task_name"],
            detail=f"задача: {t.get('task_to_run', '?')} "
                   f"(статус: {t.get('status', '?')})"))
    report.recommendations.append(Recommendation(
        id="tasks.disable", area="tasks",
        action=f"отключить {len(matched)} задач(у) Logitech/G HUB",
        command="schtasks /change /tn \"<имя задачи>\" /disable",
        rollback_command="schtasks /change /tn \"<имя задачи>\" /enable",
        rollback_to="EXACT: исходное состояние задачи (справка /v)"))


def collect_scheduled_tasks() -> list[dict]:
    """Реальный сбор: `schtasks /query /fo CSV /v`, только чтение."""
    import csv
    import io
    import locale
    import subprocess
    encoding = locale.getpreferredencoding(False) or "utf-8"
    proc = subprocess.run(
        ["schtasks", "/query", "/fo", "CSV", "/v"],
        capture_output=True, text=True, timeout=120,
        encoding=encoding, errors="replace")
    if proc.returncode != 0:
        raise RuntimeError(
            f"schtasks /query failed (rc={proc.returncode}): {proc.stderr[:300]}")
    rows = list(csv.reader(io.StringIO(proc.stdout)))
    if not rows:
        return []
    header = [h.strip().strip('"') for h in rows[0]]
    out = []
    for row in rows[1:]:
        item = dict(zip(header, [c.strip().strip('"') for c in row]))
        out.append({
            "task_name": item.get("TaskName", ""),
            "next_run_time": item.get("Next Run Time", ""),
            "status": item.get("Status", ""),
            "logon_mode": item.get("Logon Mode", ""),
            "last_run_time": item.get("Last Run Time", ""),
            "run_as": item.get("Run As User", ""),
            "task_to_run": item.get("Task To Run", ""),
        })
    return out


# --- реестровые ридеры (реальный бэкенд, только чтение) ----------------------

def make_registry_readers():
    import winreg

    HIVES = {
        "HKLM": (winreg.HKEY_LOCAL_MACHINE, "HKLM"),
        "HKCU": (winreg.HKEY_CURRENT_USER, "HKCU"),
    }

    def _open(hive_path: str):
        parts = hive_path.split("\\", 1)
        if parts[0].upper() not in HIVES:
            parts = ["HKLM", hive_path]
        hive, rest = parts[0].upper(), parts[1]
        h, label = HIVES[hive]
        key = winreg.OpenKey(h, rest, 0, winreg.KEY_READ)
        return hive, key

    def read_dword(hive_path: str, value_name: str):
        try:
            _, key = _open(hive_path)
        except OSError:
            return None
        try:
            val, vtype = winreg.QueryValueEx(key, value_name)
            return int(val) if vtype == winreg.REG_DWORD else val
        except OSError:
            return None
        finally:
            winreg.CloseKey(key)

    def read_key_exists(hive_path: str, subkey: str) -> bool:
        try:
            _, key = _open(hive_path + "\\" + subkey)
            winreg.CloseKey(key)
            return True
        except OSError:
            return False

    def read_key_values(hive_path: str, subkey: str) -> list[str]:
        try:
            _, key = _open(hive_path + "\\" + subkey)
        except OSError:
            return []
        out = []
        try:
            i = 0
            while True:
                try:
                    out.append(winreg.EnumValue(key, i))
                except OSError:
                    break
                i += 1
        finally:
            winreg.CloseKey(key)
        return [v[0] for v in out]

    return read_dword, read_key_exists, read_key_values


def collect_autorun() -> list:
    """Читает HKCU/HKLM Run и StartupApproved\\Run (только чтение).

    Элемент: (полный путь ключа, имя, значение).
    """
    import winreg

    out = []
    hives = [("HKCU", winreg.HKEY_CURRENT_USER),
             ("HKLM", winreg.HKEY_LOCAL_MACHINE)]
    subs = [r"Software\Microsoft\Windows\CurrentVersion\Run",
            r"Software\Microsoft\Windows\CurrentVersion\Explorer"
            r"\StartupApproved\Run"]
    for hive_label, hive_handle in hives:
        for sub in subs:
            full = f"{hive_label}\\{sub}"
            try:
                key = winreg.OpenKey(hive_handle, sub, 0, winreg.KEY_READ)
            except OSError:
                continue
            try:
                i = 0
                while True:
                    try:
                        name, val, _ = winreg.EnumValue(key, i)
                    except OSError:
                        break
                    out.append((full, name, str(val)))
                    i += 1
            finally:
                winreg.CloseKey(key)
    return out


def collect_host_data() -> dict:
    """Реальный сбор (только чтение) в формате словаря build_plan:
    registry (ключи (hive, path, name)), deny_list, tasks.
    """
    read_dword, _read_key_exists, read_key_values = make_registry_readers()
    registry = {}
    for path_key, (value_name, _want) in POLICY_VALUES.items():
        reg_key = ("deviceinstall_restrictions"
                   if path_key == "deviceinstall_retroactive" else path_key)
        got = read_dword(POLICY_PATHS[reg_key], value_name)
        if got is not None:
            registry[(HKLM, POLICY_PATHS[reg_key], value_name)] = got
    for svc in VENDOR_SERVICES:
        got = read_dword(f"{SERVICE_REGISTRY_ROOT}\\{svc}", "Start")
        if got is not None:
            registry[(HKLM, f"{SERVICE_REGISTRY_ROOT}\\{svc}", "Start")] = got
    deny_list = []
    try:
        deny_list = read_key_values(
            POLICY_PATHS["deviceinstall_restrictions"], "DenyDeviceIDs")
    except Exception:  # noqa: BLE001
        pass
    tasks = []
    errors = []
    try:
        tasks = collect_scheduled_tasks()
    except Exception as exc:  # noqa: BLE001
        errors.append(f"schtasks: {exc}")
    try:
        for place, name, val in collect_autorun():
            registry[("HKCU", place, name)] = val
    except Exception as exc:  # noqa: BLE001
        errors.append(f"autorun: {exc}")
    return {"registry": registry, "deny_list": deny_list, "tasks": tasks,
            "errors": errors}


# --- рендер ------------------------------------------------------------------

def render_markdown(report: AuditReport) -> str:
    s = report.to_dict()
    lines = [
        f"# Аудит автозапуска/политик: {TOOL_NAME} v{TOOL_VERSION}",
        "",
        f"Дата: {report.generated_at}. Хост: {s['host'].get('os', '?')}.",
        f"Контракт: `{SPEC_REF}`. Вердикт: **{s['summary']['verdict']}**.",
        "",
        "## Находки",
        "",
        "| Severity | Область | Объект | Что |",
        "|---|---|---|---|",
    ]
    for f in report.findings:
        lines.append(f"| {f.severity} | {f.area} | {f.subject} | {f.detail} |")
    lines += ["", "## Рекомендации (с откатом)", ""]
    for r in report.recommendations:
        lines += [
            f"### {r.action}","",
            f"- Применение: `{r.command}`",
            f"- Откат: `{r.rollback_command}`",
            f"- Откат к: {r.rollback_to}",
            f"- Требуется: {r.requires}",
            "",
        ]
    if not report.recommendations:
        lines += ["Рекомендаций нет - состояние соответствует спеке.", ""]
    if report.errors:
        lines += ["", "## Ошибки сбора", ""]
        lines += [f"- {e}" for e in report.errors]
    lines += ["", "Инструмент read-only: ни одна команда выше не выполнена "
                  "им (только текст рекомендаций).", ""]
    return "\n".join(lines)


def mock_data():
    """Фиктивные данные для --mock и для тестов (реальный хост не трогает)."""
    reg_path = lambda k: POLICY_PATHS[k]  # noqa: E731
    registry = {
        (HKLM, reg_path("device_metadata_policies"),
         "PreventDeviceMetadataFromNetwork"): 1,
        (HKLM, reg_path("windowsupdate"),
         "ExcludeWUDriversInQualityUpdate"): 0,
        (HKLM, reg_path("driver_searching"), "SearchOrderConfig"): 0,
        (HKLM, reg_path("deviceinstall_restrictions"), "DenyDeviceIDs"): 1,
        (HKLM, reg_path("deviceinstall_restrictions"),
         "DenyDeviceIDsRetroactive"): 1,
        (HKLM, f"{SERVICE_REGISTRY_ROOT}\\OptionsPlusUpdaterService", "Start"): 2,
        (HKLM, f"{SERVICE_REGISTRY_ROOT}\\LogiRegistryService", "Start"): 3,
        ("HKCU", "HKCU_RUN", "GHUB"): r"C:\Program Files\LGHUB\lghub_launcher.exe",
        ("HKCU", "HKCU_RUN", "LogiOverlay"): r"C:\Program Files\Logitech\logioverlay.exe",
    }
    deny_list = ["USB\\VID_046D&PID_C52B"]  # намеренное нарушение (§5 п.1)
    tasks = [
        {"task_name": "LGS10", "next_run_time": "28.12.2026 10:00:00",
         "status": "Ready", "logon_mode": "Interactive",
         "last_run_time": "27.12.2026 10:00:00", "run_as": "SYSTEM",
         "task_to_run": r"C:\Program Files\Logitech\LGS\lgscheduler.exe"},
        {"task_name": "MicrosoftEdgeUpdateTask", "next_run_time": "",
         "status": "Ready", "logon_mode": "", "last_run_time": "",
         "run_as": "", "task_to_run": r"C:\Program Files\edge.exe"},
    ]
    return {"registry": registry, "deny_list": deny_list, "tasks": tasks}


def build_audit(data: dict, *, skip_tasks: bool = False) -> AuditReport:
    """Собирает отчёт из словаря данных (реестр/задачи - снаружи)."""
    report = AuditReport(
        generated_at=dt.datetime.now().isoformat(timespec="seconds"),
        host={"python": platform.python_version(),
              "os": platform.platform(),
              "machine": platform.machine(),
              "source": "real" if "registry" not in data else "mock-only"},
    )
    reg = data["registry"]
    read_dword = lambda path, name: reg.get((HKLM, path, name))  # noqa: E731
    audit_registry_policies(read_dword, lambda p, s: data["deny_list"],
                            report)
    audit_vendor_services(read_dword, report)
    entries = [(k[1], k[2], v) for k, v in reg.items()
               if k[0] == "HKCU"]
    audit_autorun(entries, report)
    if not skip_tasks:
        audit_scheduled_tasks(data["tasks"], report)
    return report


@dataclass
class PlanItem:
    id: str
    area: str                  # registry | services | autorun | tasks
    target: str                # путь/имя ключа реестра, службы или задачи
    current: str
    action: str                # set | remove | disable | freeze | fix
    command: str               # ТЕКСТ применения (никогда не выполняется)
    rollback_command: str      # ТЕКСТ отката (EXACT, спека §9)
    rollback_to: str           # EXACT-состояние для отката


@dataclass
class BlockPlan:
    kind: str = "gearport-autostart-block-plan"
    version: str = TOOL_VERSION
    generated_at: str = ""
    spec: str = SPEC_REF
    applied: bool = False      # план - НИКОГДА не применялся
    items: list = field(default_factory=list)
    notes: list = field(default_factory=list)

    def add(self, item: PlanItem):
        self.items.append(item)

    def to_dict(self) -> dict:
        d = asdict(self)
        counts = {}
        for it in self.items:
            counts[it.action] = counts.get(it.action, 0) + 1
        d["summary"] = {"items_total": len(self.items),
                        "by_action": counts}
        return d


def plan_registry_policies(read_dword, deny_list, plan: BlockPlan):
    """Политики §3-§5: команды reg add + EXACT-откат; ничего не пишет."""
    for path_key, (value_name, want) in POLICY_VALUES.items():
        reg_key = ("deviceinstall_restrictions"
                   if path_key == "deviceinstall_retroactive" else path_key)
        path = POLICY_PATHS[reg_key]
        got = read_dword(path, value_name)
        fid = f"plan.reg.{value_name.lower()}"
        key = f"HKLM\\{path}\\{value_name}"
        if got == want:
            plan.add(PlanItem(
                fid, "registry", key, f"= {got}", "freeze",
                f"# не требуется: {value_name} уже целевое",
                "# не требуется: изменений нет",
                "EXACT: без изменений (спека §9)"))
            continue
        if got is None:
            rollback_cmd = f'reg delete "HKLM\\{path}" /v {value_name} /f'
            rollback_to = "EXACT: значение отсутствовало"
            current = "отсутствует"
        else:
            rollback_cmd = (f'reg add "HKLM\\{path}" /v {value_name} '
                           f'/t REG_DWORD /d {got} /f')
            rollback_to = f"EXACT: {value_name}={got}"
            current = f"= {got}"
        plan.add(PlanItem(
            fid, "registry", key, current, "set",
            f'reg add "HKLM\\{path}" /v {value_name} '
            f'/t REG_DWORD /d {want} /f',
            rollback_cmd, rollback_to))
    # жёсткая граница (§5 п.1): HWID железа Logitech в запрет-списке -
    # план предлагает удалить нарушение, не трогая остальное
    for hwid in deny_list:
        if not hwid.upper().startswith(HARDWARE_VID):
            continue
        sub = r"DenyDeviceIDs"
        base = (f'HKLM\\{POLICY_PATHS["deviceinstall_restrictions"]}'
                f'\\{sub}')
        plan.add(PlanItem(
            "plan.denylist.remove_hwid", "deviceinstall",
            f"{base}\\{hwid}", "HWID железа в запрет-списке", "fix",
            f'reg delete "{base}" /v "{hwid}" /f',
            f'reg add "{base}" /v "{hwid}" /t REG_SZ /d "{hwid}" /f',
            "EXACT: HWID присутствует в списке до плана (спека §5 п.1)"))


def plan_vendor_services(read_dword, plan: BlockPlan):
    """Службы §7: sc config ... start= disabled + EXACT-откат."""
    for svc in VENDOR_SERVICES:
        path = f"{SERVICE_REGISTRY_ROOT}\\{svc}"
        fid = f"plan.svc.{svc.lower()}"
        start = read_dword(path, "Start")
        if start in (None, 4):
            plan.add(PlanItem(
                fid, "services", f"HKLM\\{path}",
                "не установлена" if start is None else f"Start={4}",
                "freeze",
                "# не требуется: служба отключена или не установлена",
                "# не требуется: изменений нет",
                "EXACT: без изменений (спека §9)"))
            continue
        plan.add(PlanItem(
            fid, "services", f"HKLM\\{path}", f"Start={start}", "disable",
            f'sc config "{svc}" start= disabled',
            f'sc config "{svc}" start= {start}',
            f"EXACT: Start={start} (спека §7, §9)"))


def plan_autorun(entries, plan: BlockPlan):
    """Авторан §7: reg delete + EXACT-откат исходным значением."""
    found = [e for e in entries if VENDOR_NAME_RE.search(e[1] + " " + e[2])]
    for place, name, command in found:
        plan.add(PlanItem(
            f"plan.autorun.{name.lower()}", "autorun",
            f"{place}\\{name}", command, "remove",
            f'reg delete "{place}" /v "{name}" /f',
            f'reg add "{place}" /v "{name}" /t REG_SZ /d "{command}" /f',
            "EXACT: исходные значения из снимка до удаления (спека §9)"))
    if found:
        plan.notes.append(
            "StartupApproved\\Run - удалять только вместе с Run-записью "
            "по снимку (спека §9).")


def plan_tasks(tasks, plan: BlockPlan):
    """Задачи планировщика: /disable + /enable-откат."""
    for t in tasks:
        name = t.get("task_name", "")
        blob = (name + " " + t.get("task_to_run", ""))
        if not VENDOR_NAME_RE.search(blob):
            continue
        plan.add(PlanItem(
            f"plan.task.{name.lower().replace(' ', '_')}", "tasks", name,
            t.get("task_to_run", "?"), "disable",
            f'schtasks /change /tn "{name}" /disable',
            f'schtasks /change /tn "{name}" /enable',
            "EXACT: исходное состояние задачи (справка /v)"))


def build_plan(data: dict, *, skip_tasks: bool = False) -> BlockPlan:
    """Собирает BlockPlan из словаря данных (реестр/задачи - снаружи)."""
    plan = BlockPlan(
        generated_at=dt.datetime.now().isoformat(timespec="seconds"),
        notes=["План - только текст: ни одна команда не выполнена "
               "(применение - отдельный шаг по спеке §9: бэкап -> "
               "применить -> проверить -> откат по журналу)."])
    reg = data["registry"]
    read_dword = lambda path, name: reg.get((HKLM, path, name))  # noqa: E731
    deny_list = data.get("deny_list", [])
    plan_registry_policies(read_dword, deny_list, plan)
    plan_vendor_services(read_dword, plan)
    entries = [(k[1], k[2], v) for k, v in reg.items()
               if k[0] == "HKCU"]
    plan_autorun(entries, plan)
    if not skip_tasks:
        plan_tasks(data.get("tasks", []), plan)
    return plan


def render_plan_markdown(plan: BlockPlan) -> str:
    lines = [
        f"# План блокировки автоустановки: {TOOL_NAME} v{TOOL_VERSION}",
        "",
        f"Дата: {plan.generated_at}. Контракт: `{plan.spec}`. "
        f"Применён: **нет** (только план).",
        "",
        "| Действие | Область | Объект | Что сейчас |",
        "|---|---|---|---|",
    ]
    for it in plan.items:
        lines.append(f"| {it.action} | {it.area} | {it.target} "
                     f"| {it.current} |")
    lines += ["", "## Команды и откат (EXACT, спека §9)", ""]
    for it in plan.items:
        lines += [
            f"### {it.id} ({it.action})", "",
            f"- Применение (текст): `{it.command}`",
            f"- Откат (текст): `{it.rollback_command}`",
            f"- Откат к: {it.rollback_to}",
            "",
        ]
    if plan.notes:
        lines += ["", "## Заметки", ""]
        lines += [f"- {n}" for n in plan.notes]
    lines += ["", "План не применён: инструмент не пишет в реестр и не "
                  "запускает службы/задачи (read-only).", ""]
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--json", metavar="OUT", help="записать JSON-отчёт")
    ap.add_argument("--markdown", metavar="OUT", help="записать markdown")
    ap.add_argument("--skip-tasks", action="store_true",
                    help="не опрашивать планировщик задач")
    ap.add_argument("--mock", action="store_true",
                    help="аудит фиктивных данных из mock_data() (демо/тесты)")
    ap.add_argument("--plan", nargs="?", const="__STDOUT__", metavar="OUT",
                    help="сформировать план блокировки (JSON, без применения)")
    args = ap.parse_args(argv)

    if args.plan is not None:
        data = mock_data() if args.mock else None
        if data is None:
            data = collect_host_data()
        plan = build_plan(data, skip_tasks=args.skip_tasks)
        for e in data.get("errors", []):
            plan.notes.append(f"ошибка сбора (план неполон): {e}")
        blob = json.dumps(plan.to_dict(), indent=2, ensure_ascii=False)
        if args.plan == "__STDOUT__":
            print(blob)
        else:
            Path(args.plan).write_text(blob, encoding="utf-8")
        return 0

    if args.mock:
        report = build_audit(mock_data())
        md = render_markdown(report)
        if args.markdown:
            Path(args.markdown).write_text(md, encoding="utf-8")
        else:
            print(md)
        if args.json:
            Path(args.json).write_text(
                json.dumps(report.to_dict(), indent=2, ensure_ascii=False),
                encoding="utf-8")
        return 1 if report.worst_severity() in ("warn", "fail") else 0

    report = AuditReport(
        generated_at=dt.datetime.now().isoformat(timespec="seconds"),
        host={"python": platform.python_version(),
              "os": platform.platform(),
              "machine": platform.machine()},
    )

    read_dword, read_key_exists, read_key_values = make_registry_readers()

    audit_registry_policies(read_dword, read_key_values, report)
    audit_vendor_services(read_dword, report)

    try:
        autorun = collect_autorun()
        audit_autorun(autorun, report)
    except Exception as exc:  # noqa: BLE001
        report.errors.append(f"autorun: {exc}")

    if not args.skip_tasks:
        try:
            tasks = collect_scheduled_tasks()
            report.sections["scheduled_tasks_total"] = len(tasks)
            audit_scheduled_tasks(tasks, report)
        except Exception as exc:  # noqa: BLE001
            report.errors.append(f"schtasks: {exc}")

    md = render_markdown(report)
    if args.markdown:
        Path(args.markdown).write_text(md, encoding="utf-8")
    else:
        print(md)
    if args.json:
        Path(args.json).write_text(
            json.dumps(report.to_dict(), indent=2, ensure_ascii=False),
            encoding="utf-8")

    verdict = report.worst_severity()
    return 1 if verdict in ("warn", "fail") else 0


if __name__ == "__main__":
    sys.exit(main())