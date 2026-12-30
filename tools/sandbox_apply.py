#!/usr/bin/env python3
"""WP7 · песочница применения MigrationPlan (apply / verify / rollback).

Применяет `MigrationPlan` (JSON, схема - `docs/specs/migrate-contract.md`
§3) в тестовой песочнице (обычная папка):

- `apply`    материалит целевые файлы плана внутри песочницы, делает
             бэкапы по §5 и печатает ApplyReport
             (`written[]`/`skipped[]`/`failed[]`);
- `verify`   сверяет файлы песочницы с состоянием применения
             (VerifyReport `{ok, mismatches[]}`, §1.4);
- `rollback` восстанавливает файлы из бэкапов байт-в-байт, удаляет
             созданные файлы и сверяет sha256 бэкапов (§1.5);
- `demo`     пишет демонстрационный план в файл (для прогона).

Гарантии (почему ничего не уходит в реальные конфиги):

- все записи - строго внутри `--sandbox`
  (по умолчанию `%TEMP%\\gearport-sandbox-wp7`);
- пути целей разрешаются только внутри песочницы: абсолютный путь,
  `..`-выход или симлинк наружу - ошибка, без записи (§3: пути целей
  относительные);
- песочница не должен пересекаться с реальными местами конфигов
  (`%LOCALAPPDATA%\\LGHUB`, `%LOCALAPPDATA%\\Logitech`,
  `%USERPROFILE%\\.config\\gearport|gearport`, `~/.logitechGAME`);
  пересечение - ошибка до создания каталогов;
- источники (G HUB `settings.db`, LGS `profiles\\*.xml`) НЕ читаются:
  это работа `plan`; `apply` работает только с планом и песочницей.

Идемпотентность (§0.4): повторный `apply` с тем же планом не меняет
файлы (сравнение sha256; `skipped[]`). Откат - из бэкапов песочницы,
без обращения к источнику.

Коды выхода (§7):
- 0 - успех;
- 2 - план не найден/невалиден, путь вне песочницы, дубли цели,
  песочница пересекается с реальным конфигом;
- 4 - план истёк (`--max-age`, по умолчанию 24 ч; `--force` -
  игнорировать, факт логируется в отчёте);
- 5 - часть `items[]` упала при записи (частичная запись, нужен
  явный `rollback`);
- 6 - `verify`/`rollback`: sha256 не совпал.

Usage:
    python tools/sandbox_apply.py apply    --plan PLAN [--sandbox DIR]
                                          [--json] [--force]
                                          [--max-age HOURS]
    python tools/sandbox_apply.py verify   --plan PLAN [--sandbox DIR] [--json]
    python tools/sandbox_apply.py rollback --plan PLAN [--sandbox DIR] [--json]
    python tools/sandbox_apply.py demo     --plan-out FILE

Python 3.10+, без сторонних зависимостей.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import re
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from probe_common import sha256_bytes, sha256_file  # noqa: E402

PLAN_KIND = "gearport-migration-plan"
PLAN_SCHEMA_VERSION = 1
SHA_RE = re.compile(r"^[0-9a-f]{64}$")
TOP_KEYS = {"schema_version", "kind", "built_at", "source", "detection",
            "items", "backup", "crosschecks"}
REQUIRED_TOP = {"schema_version", "kind", "built_at", "source", "items",
                "backup"}
SOURCE_REF_KINDS = {"ghub-json-path", "lgs-xml-path", "lgs-json-path"}
TARGET_KINDS = {"gearport-profile", "gearport-dpi", "gearport-macro",
               "gearport-backlight", "gearport-autostart", "gearport-binding"}
CROSSCHECK_NAMES = {"no-assignment-duplicates", "autostart-matches",
                    "dpi-levels-within-limit", "no-unknown-targets"}
SANDBOX_SUBDIR = Path(".gearport")
BACKUPS_SUBDIR = "backups"


# --- валидация плана (§3) --------------------------------------------------


def validate_plan(plan: object) -> list[str]:
    """Возвращает список нарушений схемы §3 (пустой - план валиден)."""
    errs: list[str] = []
    if not isinstance(plan, dict):
        return ["план не JSON-объект"]
    extra = set(plan) - TOP_KEYS
    if extra:
        errs.append(f" Лишние поля плана (additionalProperties: false): "
                    f"{sorted(extra)}")
    missing = REQUIRED_TOP - set(plan)
    if missing:
        errs.append(f"Нет обязательных полей: {sorted(missing)}")
        return errs
    if plan["schema_version"] != PLAN_SCHEMA_VERSION:
        errs.append(f"schema_version != {PLAN_SCHEMA_VERSION}")
    if plan["kind"] != PLAN_KIND:
        errs.append(f"kind != '{PLAN_KIND}'")
    built_raw = str(plan["built_at"])
    try:
        parse_iso(built_raw)
    except ValueError:
        errs.append(f"built_at не ISO-8601: {built_raw!r}")
    src = plan["source"]
    if not isinstance(src, dict) or src.get("id") not in ("ghub", "lgs"):
        errs.append("source.id должен быть 'ghub' или 'lgs'")
    seen_ids: set[str] = set()
    for n, it in enumerate(plan["items"]):
        prefix = f"items[{n}]"
        if not isinstance(it, dict):
            errs.append(f"{prefix}: не объект")
            continue
        for key in ("id", "source_ref", "target", "sha256"):
            if key not in it:
                errs.append(f"{prefix}: нет поля {key}")
        iid = it.get("id")
        if not isinstance(iid, str) or not iid:
            errs.append(f"{prefix}: id - непустая строка")
        elif iid in seen_ids:
            errs.append(f"{prefix}: дублирующийся id {iid!r}")
        else:
            seen_ids.add(iid)
        sref = it.get("source_ref")
        if not isinstance(sref, dict) or sref.get("kind") not in SOURCE_REF_KINDS:
            errs.append(f"{prefix}: source_ref.kind - одно из "
                        f"{sorted(SOURCE_REF_KINDS)}")
        if not isinstance(sref, dict) or not isinstance(sref.get("path"), str):
            errs.append(f"{prefix}: source_ref.path - строка")
        tgt = it.get("target")
        if not isinstance(tgt, dict) or tgt.get("kind") not in TARGET_KINDS:
            errs.append(f"{prefix}: target.kind - одно из {sorted(TARGET_KINDS)}")
        if not isinstance(tgt, dict) or not isinstance(tgt.get("path"), str):
            errs.append(f"{prefix}: target.path - строка")
        sha = it.get("sha256")
        if not isinstance(sha, str) or not SHA_RE.match(sha):
            errs.append(f"{prefix}: sha256 - 64 символа [0-9a-f]")
    for n, b in enumerate(plan["backup"]):
        prefix = f"backup[{n}]"
        if not isinstance(b, dict):
            errs.append(f"{prefix}: не объект")
            continue
        for key in ("item_id", "path", "sha256"):
            if key not in b:
                errs.append(f"{prefix}: нет поля {key}")
        sha = b.get("sha256")
        if not isinstance(sha, str) or not SHA_RE.match(sha):
            errs.append(f"{prefix}: sha256 - 64 символа [0-9a-f]")
        if "was_absent" in b and not isinstance(b["was_absent"], bool):
            errs.append(f"{prefix}: was_absent - bool")
    for n, c in enumerate(plan.get("crosschecks", [])):
        if not isinstance(c, dict) or c.get("name") not in CROSSCHECK_NAMES:
            errs.append(f"crosschecks[{n}]: name - одно из "
                        f"{sorted(CROSSCHECK_NAMES)}")
    return errs


def parse_iso(s: str) -> dt.datetime:
    d = dt.datetime.fromisoformat(s.replace("Z", "+00:00"))
    if d.tzinfo is None:
        d = d.replace(tzinfo=dt.timezone.utc)
    return d


# --- песочница --------------------------------------------------------------


def real_config_dirs() -> list[Path]:
    """Каталоги реальных конфигов - песочница не должна их пересекать."""
    dirs: list[Path] = []
    local = os.environ.get("LOCALAPPDATA")
    if local:
        dirs += [Path(local) / "LGHUB", Path(local) / "Logitech"]
    for env in ("USERPROFILE", "HOME"):
        home = os.environ.get(env)
        if home:
            dirs += [Path(home) / ".config" / "gearport",
                     Path(home) / ".config" / "gearport",
                     Path(home) / ".logitechGamingSoftware",
                     Path(home) / ".logitechgame"]
    resolved = []
    for d in dirs:
        try:
            resolved.append(d.resolve())
        except OSError:
            continue
    return resolved


def ensure_sandbox(arg: str | None) -> Path:
    """Разрешает песочницу; проверяет, что она не внутри реальных
    конфигов, и создаёт каталог. Бросает RuntimeError при пересечении."""
    if arg:
        p = Path(arg).expanduser()
    else:
        base = os.environ.get("TEMP") or os.environ.get("TMP") \
            or str(Path.home())
        p = Path(base) / "gearport-sandbox-wp7"
    p = p.resolve()
    for cfg in real_config_dirs():
        try:
            cfg = cfg.resolve()
        except OSError:
            continue
        if p == cfg or cfg in p.parents:
            raise RuntimeError(
                f"песочница {p} пересекается с реальным конфиг-каталогом "
                f"{cfg} - запись запрещена")
    return p


def resolve_target(sandbox: Path, rel: str) -> Path:
    """Целевой путь внутри песочницы. Абсолютные пути и выходы через
    '..' наружу - ошибка."""
    if not rel:
        raise ValueError(f"пустой путь цели: {rel!r}")
    q = Path(rel)
    if q.is_absolute() or str(q).startswith("~"):
        raise ValueError(f"абсолютный путь цели запрещён: {rel!r}")
    joined = sandbox / rel
    resolved = joined.resolve()
    if resolved != sandbox and sandbox not in resolved.parents:
        raise ValueError(f"цель вне песочницы: {rel!r}")
    return resolved


# --- бэкапы и состояние (§5) -------------------------------------------------


def backups_dir(sandbox: Path, plan_sha: str) -> Path:
    d = sandbox / SANDBOX_SUBDIR / BACKUPS_SUBDIR / plan_sha
    d.mkdir(parents=True, exist_ok=True)
    return d


def state_path(sandbox: Path) -> Path:
    return sandbox / SANDBOX_SUBDIR / "apply-state.json"


def report_path(sandbox: Path) -> Path:
    return sandbox / SANDBOX_SUBDIR / "apply-report.json"


def item_content(item: dict, plan_sha: str) -> bytes:
    """Детерминированное содержимое целевого файла (по данным плана)."""
    doc = {
        "gearport-sandbox-target": {
            "item_id": item["id"],
            "source_ref": item["source_ref"],
            "target_kind": item["target"]["kind"],
            "source_sha256": item["sha256"],
            "plan_sha256": plan_sha,
        },
    }
    text = json.dumps(doc, indent=2, sort_keys=True, ensure_ascii=False)
    return (text + "\n").encode("utf-8")


def backup_existing(target: Path, bdir: Path, n: int) -> tuple[Path | None,
                                                                 bool]:
    """Бэкап существующего файла (байт-в-байт) или .absent-маркер.
    Возвращает (путь бэкапа или None, was_absent)."""
    if target.is_file():
        dst = bdir / f"{n}-{target.name}"
        shutil.copyfile(target, dst)
        return dst, False
    marker = bdir / f"{n}-{target.name}.absent"
    marker.touch()
    return None, True


# --- команды ----------------------------------------------------------------


def cmd_apply(plan: dict, plan_sha: str, sandbox: Path, *, force: bool = False,
              max_age_hours: float = 24.0) -> tuple[dict, int]:
    if not force:
        built = parse_iso(str(plan["built_at"]))
        now = dt.datetime.now(dt.timezone.utc)
        if now - built > dt.timedelta(hours=max_age_hours):
            return {"kind": "gearport-sandbox-apply-report", "ok": False,
                    "error": f"план истёк (built_at "
                             f"{plan['built_at']}, лимит {max_age_hours} ч) "
                             f"- нужен --refresh/--force"}, 4
    # повторное применение того же плана: файлы и состояние не трогаем
    # (идемпотентность §0.4). Переписывание состояния затирало базовый
    # was_absent, и rollback переставал удалять созданные файлы.
    st_file = state_path(sandbox)
    if st_file.is_file():
        try:
            prev = json.loads(st_file.read_text(encoding="utf-8"))
        except (json.JSONDecodeError, UnicodeDecodeError):
            prev = None
        if (isinstance(prev, dict)
                and prev.get("plan_sha256") == plan_sha
                and prev.get("status") == "applied"):
            return {
                "kind": "gearport-sandbox-apply-report",
                "schema_version": 1,
                "plan_sha256": plan_sha,
                "sandbox": str(sandbox),
                "ok": True,
                "written": [],
                "skipped": [{"id": k, "path": v.get("target")}
                            for k, v in prev.get("items", {}).items()],
                "failed": [],
                "note": "план уже применён; файлы и состояние без изменений",
                "forced": bool(force),
            }, 0

    bdir = backups_dir(sandbox, plan_sha)
    written: list[dict] = []
    skipped: list[dict] = []
    failed: list[dict] = []
    state_items: dict[str, dict] = {}
    seen_targets: dict[str, str] = {}

    # до записи - проверка всех путей (без частичных записей при
    # битом плане)
    try:
        for it in plan["items"]:
            p = resolve_target(sandbox, it["target"]["path"])
            key = str(p)
            if key in seen_targets:
                return {"kind": "gearport-sandbox-apply-report",
                        "ok": False, "error": f"дублирующаяся цель "
                        f"{it['target']['path']} (уже у {seen_targets[key]})"}, 2
            seen_targets[key] = it["id"]
    except ValueError as e:
        return {"kind": "gearport-sandbox-apply-report", "ok": False,
                "error": str(e)}, 2

    for n, it in enumerate(plan["items"], start=1):
        try:
            target = resolve_target(sandbox, it["target"]["path"])
            backup, was_absent = backup_existing(target, bdir, n)
            content = item_content(it, plan_sha)
            if target.is_file() and sha256_file(target) == sha256_bytes(content):
                skipped.append({"id": it["id"],
                                "path": it["target"]["path"]})
                action = "skipped"
            else:
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(content)
                written.append({"id": it["id"],
                                "path": it["target"]["path"],
                                "sha256": sha256_bytes(content)})
                action = "written"
            state_items[it["id"]] = {
                "status": action,
                "target": it["target"]["path"],
                "sha256": sha256_bytes(content),
                "was_absent": was_absent,
                "backup": str(backup) if backup else None,
                "backup_sha256": (sha256_file(backup) if backup else None),
            }
        except OSError as e:
            failed.append({"id": it.get("id", f"items[{n - 1}]"),
                           "reason": str(e)})
            state_items[it.get("id", f"items[{n - 1}]")] = {
                "status": "failed", "target": it.get("target", {}).get("path"),
                "was_absent": None, "backup": None, "backup_sha256": None,
            }

    rc = 0 if not failed else 5
    report = {
        "kind": "gearport-sandbox-apply-report",
        "schema_version": 1,
        "plan_sha256": plan_sha,
        "sandbox": str(sandbox),
        "forced": bool(force),
        "ok": rc == 0,
        "written": written,
        "skipped": skipped,
        "failed": failed,
    }
    state = {
        "kind": "gearport-sandbox-apply-state",
        "plan_sha256": plan_sha,
        "status": "applied" if rc == 0 else "partial",
        "sandbox": str(sandbox),
        "items": state_items,
    }
    sp = state_path(sandbox)
    rp = report_path(sandbox)
    sp.parent.mkdir(parents=True, exist_ok=True)
    rp.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n",
                  encoding="utf-8")
    sp.write_text(json.dumps(state, indent=2, ensure_ascii=False) + "\n",
                  encoding="utf-8")
    return report, rc


def load_state(sandbox: Path) -> dict:
    p = state_path(sandbox)
    if not p.is_file():
        raise RuntimeError(f"нет состояния применения: {p} (сначала apply)")
    return json.loads(p.read_text(encoding="utf-8"))


def cmd_verify(sandbox: Path) -> tuple[dict, int]:
    state = load_state(sandbox)
    sandbox_p = Path(state["sandbox"])
    mismatches: list[dict] = []
    checked = 0
    for iid, ent in state["items"].items():
        if ent["status"] == "failed":
            continue
        target = sandbox_p / ent["target"]
        checked += 1
        if not target.is_file():
            mismatches.append({"item_id": iid, "problem": "нет файла",
                               "path": ent["target"]})
            continue
        actual = sha256_file(target)
        if actual != ent["sha256"]:
            mismatches.append({"item_id": iid, "problem": "sha256 не совпал",
                               "expected": ent["sha256"], "actual": actual,
                               "path": ent["target"]})
            continue
        try:
            json.loads(target.read_text(encoding="utf-8"))
        except (json.JSONDecodeError, UnicodeDecodeError) as e:
            mismatches.append({"item_id": iid, "problem": f"JSON невалиден: {e}",
                               "path": ent["target"]})
    report = {
        "kind": "gearport-sandbox-verify-report",
        "schema_version": 1,
        "ok": not mismatches,
        "checked": checked,
        "mismatches": mismatches,
    }
    return report, (0 if not mismatches else 6)


def cmd_rollback(sandbox: Path) -> tuple[dict, int]:
    state = load_state(sandbox)
    sandbox_p = Path(state["sandbox"])
    rc = 0
    restored: list[dict] = []
    removed: list[dict] = []
    for iid, ent in reversed(list(state["items"].items())):
        if ent["status"] == "failed":
            continue
        target = sandbox_p / ent["target"]
        if ent["was_absent"]:
            if target.is_file():
                target.unlink()
            removed.append({"id": iid, "path": ent["target"]})
            continue
        if ent["backup"] and Path(ent["backup"]).is_file():
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ent["backup"], target)
            actual = sha256_file(target)
            if actual != ent["backup_sha256"]:
                rc = 6
            restored.append({"id": iid, "path": ent["target"],
                             "sha256": actual,
                             "matches_backup": actual == ent["backup_sha256"]})
        else:
            rc = 6
            restored.append({"id": iid, "path": ent["target"],
                             "error": "бэкап не найден"})
    state["status"] = "rolled_back"
    state_path(sandbox).write_text(json.dumps(state, indent=2,
                                              ensure_ascii=False) + "\n",
                                   encoding="utf-8")
    report = {
        "kind": "gearport-sandbox-rollback-report",
        "schema_version": 1,
        "ok": rc == 0,
        "restored": restored,
        "removed": removed,
    }
    return report, rc


# --- рендер -----------------------------------------------------------------


def render(report: dict) -> str:
    out = [f"Отчёт: {report.get('kind', report.get('error', '?'))}"]
    if "error" in report:
        out.append(f"ОШИБКА: {report['error']}")
        return "\n".join(out)
    if report.get("note"):
        out.append(f"Примечание: {report['note']}")
    if "written" in report:
        out.append(f"песочница: {report['sandbox']}")
        if report.get("forced"):
            out.append("ВНИМАНИЕ: применено с --force (план просрочен, "
                       "факт залогирован)")
        for w in report["written"]:
            out.append(f"  записано: {w['path']} ({w['id']}, "
                       f"{w['sha256'][:12]}…)")
        for s in report["skipped"]:
            out.append(f"  пропущено (sha совпал): {s['path']} ({s['id']})")
        for f in report["failed"]:
            out.append(f"  ОШИБКА: {f['id']}: {f['reason']}")
    elif "mismatches" in report:
        out.append(f"проверено: {report['checked']}, "
                   f"расхождений: {len(report['mismatches'])}")
        for m in report["mismatches"]:
            out.append(f"  {m.get('item_id')}: {m.get('problem')} "
                       f"({m.get('path', '')})")
    elif "restored" in report:
        for r in report["restored"]:
            flag = "OK" if r.get("matches_backup") else "ОШИБКА"
            out.append(f"  восстановлено: {r['path']} ({r['id']}) [{flag}]")
        for r in report["removed"]:
            out.append(f"  удалено (было absent): {r['path']} ({r['id']})")
    return "\n".join(out)


# --- демо-план ---------------------------------------------------------------


def demo_plan() -> dict:
    now = dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    mk = lambda iid, kind, path: {
        "id": iid,
        "source_ref": {"kind": "ghub-json-path",
                       "path": "profiles.profiles[0]"},
        "target": {"kind": kind, "path": path},
        "sha256": sha256_bytes(iid.encode("utf-8")),
    }
    return {
        "schema_version": PLAN_SCHEMA_VERSION,
        "kind": PLAN_KIND,
        "built_at": now,
        "source": {"id": "ghub", "version": "demo"},
        "items": [
            mk("profile-main", "gearport-profile", "profiles/main/profile.json"),
            mk("dpi-main", "gearport-dpi", "profiles/main/dpi.json"),
            mk("autostart", "gearport-autostart", "settings/autostart.json"),
        ],
        "backup": [],
        "crosschecks": [{"name": "no-assignment-duplicates"},
                        {"name": "no-unknown-targets"}],
    }


# --- CLI --------------------------------------------------------------------


def main() -> int:
    ap = argparse.ArgumentParser(
        description="песочница применения MigrationPlan (apply/verify/"
                    "rollback; ничего не пишет в реальные конфиги)")
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("apply", "verify", "rollback"):
        sp = sub.add_parser(name)
        sp.add_argument("--plan", type=Path, required=True,
                        help="файл MigrationPlan (JSON, §3)")
        sp.add_argument("--sandbox", type=Path, default=None,
                        help="каталог песочницы (по умолчанию "
                             "%%TEMP%%/gearport-sandbox-wp7)")
        sp.add_argument("--json", action="store_true",
                        help="JSON-вывод вместо человекочитаемого")
        if name == "apply":
            sp.add_argument("--force", action="store_true",
                            help="применить просроченный план (факт "
                                 "логируется)")
            sp.add_argument("--max-age", type=float, default=24.0,
                            help="лимит возраста плана в часах (по умолчанию "
                                 "24)")
    sp = sub.add_parser("demo")
    sp.add_argument("--plan", type=Path, required=True,
                    help="куда записать демо-план")
    args = ap.parse_args()

    if args.cmd == "demo":
        plan = demo_plan()
        args.plan.write_text(json.dumps(plan, indent=2, ensure_ascii=False)
                             + "\n", encoding="utf-8")
        print(f"демо-план записан: {args.plan}")
        return 0

    plan_file = args.plan
    if not plan_file.is_file():
        print(f"ОШИБКА: план не найден: {plan_file}", file=sys.stderr)
        return 2
    try:
        plan = json.loads(plan_file.read_text(encoding="utf-8"))
    except (json.JSONDecodeError, UnicodeDecodeError) as e:
        print(f"ОШИБКА: план не JSON: {e}", file=sys.stderr)
        return 2
    errs = validate_plan(plan)
    if errs:
        for e in errs:
            print(f"ОШИБКА плана: {e}", file=sys.stderr)
        return 2
    plan_bytes = plan_file.read_bytes()
    plan_sha = sha256_bytes(plan_bytes)

    try:
        sandbox = ensure_sandbox(args.sandbox)
    except RuntimeError as e:
        print(f"ОШИБКА: {e}", file=sys.stderr)
        return 2

    if args.cmd == "apply":
        report, rc = cmd_apply(plan, plan_sha, sandbox,
                              force=args.force, max_age_hours=args.max_age)
    elif args.cmd == "verify":
        try:
            report, rc = cmd_verify(sandbox)
        except RuntimeError as e:
            print(json.dumps({"ok": False, "error": str(e)}))
            return 2
    else:  # rollback
        try:
            report, rc = cmd_rollback(sandbox)
        except RuntimeError as e:
            print(json.dumps({"ok": False, "error": str(e)}))
            return 2

    if args.json:
        print(json.dumps(report, indent=2, ensure_ascii=False))
    else:
        print(render(report))
    return rc


if __name__ == "__main__":
    sys.exit(main())