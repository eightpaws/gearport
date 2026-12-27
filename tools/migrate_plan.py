#!/usr/bin/env python3
"""WP7 · G HUB / LGS 9.04 -> Gearport migration plan builder (read-only).

Opens G HUB settings.db + LGS 9.04 files strictly read-only
(SQLite mode=ro, PRAGMA query_only; only Path.read_*), whitelists
tables/columns, builds a MigrationPlan for Gearport:

G HUB (settings.db):

- devices: entries from `devices/known`, secret fields (serialNumber,
  signature, ...) masked, never printed;
- profiles: id / name / applicationId / activeForApplication and the
  per-slot assignments;
- mapping: each assignment is mapped to a candidate Gearport ButtonId
  (inferred from the G HUB slot name) with an explicit confidence level;
  assignments whose card definition is not present in settings.db are
  flagged as on-device;
- whitelist: the table/column/key surface actually consulted;
- masking: keys matching probe_common's blacklist are replaced by
  `[СЕКРЕТ — замаскирован]` plus a SHA-256 prefix for dedup only.

LGS 9.04 (%LOCALAPPDATA%\\Logitech\\Logitech Gaming Software):

- `profiles\\{GUID}.xml`: macros (name, guid, type: keystroke /
  mousefunction / multikey), assignments (contextid, shiftstate,
  macroguid - aggregated per context), pointers (reportrate, dpitable,
  movement), backlight (color per mode), script (length only, as data,
  never executed);
- `settings.json`: current_profile_id, profiler.defaultProfile,
  profiler.lastProfile, mainapp.autostart, mainwindow.lastUsedDevice,
  gameApplets[*].launch.params (whitelist only);
- registry: version marker from HKLM via lgs_probe (whitelisted names);
- output: MigrationPlan per docs/specs/migrate-contract.md §3
  (validates against sandbox_apply.validate_plan in tests).

Forbidden to read (contract §4.2): Applets\\**\\logi.cfg, Images\\**,
HKCU\\...\\Log\\*, %APPDATA%\\Logitech\\**, mobile.service_guid,
ghubDevices.json (marker in detect only).

Nothing is written, modified, or synced. Output only.

Usage:
    python tools/migrate_plan.py [--db PATH] [--json]
    python tools/migrate_plan.py --lgs [--lgs-dir DIR] [--json]

Requires Python 3.10+ (no third-party deps).
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sqlite3
import sys
from pathlib import Path

from probe_common import name_is_secret, sha256_file

# --- Read-only helpers (single source of truth: probe_common) --------------


def sha256_prefix(v) -> str:
    """SHA-256 prefix of a value — dedup fingerprint only, never the value."""
    if isinstance(v, (bytes, bytearray)):
        b = v
    else:
        b = repr(v).encode("utf-8")
    return hashlib.sha256(b).hexdigest()[:12]


def mask_value(v) -> str:
    """Masked placeholder for a secret value: type + sha256 prefix."""
    if v is None:
        return "[СЕКРЕТ — замаскирован]"
    return f"[СЕКРЕТ — замаскирован, {type(v).__name__}, sha256:{sha256_prefix(v)}]"


def mask_dict(d: dict) -> dict:
    """Copy of a dict with secret-named keys masked (values never read
    into output)."""
    return {k: (mask_value(v) if name_is_secret(k) else v)
            for k, v in d.items()}


def open_ro(path: Path) -> sqlite3.Connection:
    uri = f"file:{path.as_posix()}?mode=ro"
    con = sqlite3.connect(uri, uri=True)
    con.execute("PRAGMA query_only=ON")
    return con


# --- G HUB whitelist --------------------------------------------------------

# Tables and columns the plan builder is allowed to read. Anything else
# is reported and never queried.
TABLE_WHITELIST = {
    "data": ("_id", "_date_created", "file"),
    "snapshots": ("_id", "_date_created", "uuid", "label", "file"),
}

# Top-level keys of the data.file blob the plan is allowed to consult.
BLOB_KEY_WHITELIST = {
    "devices/known",
    "profiles",
}

# G HUB slot (binding point) -> candidate Gearport ButtonId.
# Verified entries exist 1:1 in openlogi-core ButtonId (bindings/button.rs:
# G_BUTTONS = G6..G9). G1..G5, G10, G11 have no 1:1 counterpart in the
# ButtonId enum — on G502 X LIGHTSPEED some are physical buttons the
# Gearport models under the OS-hook surface (Back/Forward/DpiToggle),
# which cannot be proven from settings.db alone; they stay UNMAPPED with
# the reason recorded. Scroll points are inferred.
SLOT_BUTTON_MAP = {
    "g6": ("ButtonId::G6", "verified", ""),
    "g7": ("ButtonId::G7", "verified", ""),
    "g8": ("ButtonId::G8", "verified", ""),
    "g9": ("ButtonId::G9", "verified", ""),
    "g1": ("UNMAPPED", "unmapped",
           "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"),
    "g2": ("UNMAPPED", "unmapped",
           "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"),
    "g3": ("UNMAPPED", "unmapped",
           "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"),
    "g4": ("UNMAPPED", "unmapped",
           "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"),
    "g5": ("UNMAPPED", "unmapped",
           "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности"),
    "g10": ("UNMAPPED", "unmapped", "нет 1:1 ButtonId"),
    "g11": ("UNMAPPED", "unmapped", "нет 1:1 ButtonId"),
    "scroll1": ("WheelTilt/Scroll (кандидат)", "inferred",
                "направление зависит от геометрии модели"),
    "scroll2": ("WheelTilt/Scroll (кандидат)", "inferred",
                "направление зависит от геометрии модели"),
}

# Assignment slots that are settings cards, not physical binding points
# (handled as `mouse_settings` -> NOT-A-BINDING in plan_for_db).


def parse_slot(slot_id: str):
    """'g502x-lightspeed_g3_m1_shifted' -> (device_id, control, modifiers).

    device_id is the leading slug (e.g. 'g502x-lightspeed'); control is
    the button point ('g3', 'scroll1'); modifiers are the trailing
    tokens ('m1', 'shifted', ...).
    """
    m = re.match(r"^([a-z0-9]+-[a-z0-9-]+?)_([a-z0-9]+?)(?:_([a-z0-9_]+))?$",
                 str(slot_id))
    if not m:
        return None
    device, control, mods = m.group(1), m.group(2), m.group(3)
    modifiers = [x for x in mods.split("_") if x] if mods else []
    return device, control, modifiers


def plan_for_db(db_path: Path) -> dict:
    """Build the G HUB MigrationPlan dict. Read-only: no side effects."""
    plan = {
        "tool": "migrate_plan",
        "db": str(db_path),
        "ok": False,
        "errors": [],
        "whitelist": {
            "tables": {t: list(cols) for t, cols in TABLE_WHITELIST.items()},
            "blob_keys": sorted(BLOB_KEY_WHITELIST),
            "slot_map": dict(SLOT_BUTTON_MAP),
        },
        "devices": [],
        "profiles": [],
        "unmapped_assignments": [],
        "notes": [
            "read-only: mode=ro + PRAGMA query_only; ничего не пишется",
            "значения секретных ключей не раскрываются",
            "маппинг на ButtonId: см. openlogi-core bindings/button.rs; "
            "UNPARSED = слот не распознан",
        ],
    }

    if not db_path.is_file():
        plan["errors"].append(f"БД не найдена: {db_path}")
        return plan
    plan["db_size"] = db_path.stat().st_size

    try:
        con = open_ro(db_path)
    except sqlite3.Error as e:
        plan["errors"].append(f"не удалось открыть read-only: {e}")
        return plan

    try:
        actual_tables = {r[0] for r in con.execute(
            "SELECT name FROM sqlite_master WHERE type='table'")}
        used_tables = sorted(set(TABLE_WHITELIST) & actual_tables)
        plan["tables_used"] = used_tables
        plan["tables_not_whitelisted"] = sorted(actual_tables - set(TABLE_WHITELIST))

        if "data" not in used_tables:
            plan["errors"].append("в БД нет таблицы 'data'")
            return plan

        row = con.execute("SELECT file FROM data ORDER BY _id LIMIT 1").fetchone()
        blob = row[0] if row else None
        if not blob or not isinstance(blob, (bytes, bytearray)):
            plan["errors"].append("data.file пуст или не BLOB")
            return plan
        try:
            doc = json.loads(blob.decode("utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError):
            plan["errors"].append("data.file не JSON — план не строится")
            return plan

        # devices/known -> план устройств, секреты маскируются.
        known = doc.get("devices/known", {}).get("knownList", []) or []
        for entry in known:
            dev = mask_dict(entry)
            dev["plan_type"] = ("MOUSE (lightspeed)"
                                if entry.get("type") == "MOUSE" else "unknown")
            dev["gearport_device_hint"] = entry.get("modelId")
            plan["devices"].append(dev)

        # profiles -> план профилей + маппинг assignments.
        profiles = doc.get("profiles", {}).get("profiles", []) or []
        cards_index = {c.get("id")
                       for c in doc.get("cards", {}).get("cards", []) or []}
        for p in profiles:
            entry = {
                "id": p.get("id"),
                "name": p.get("name"),
                "applicationId": p.get("applicationId"),
                "activeForApplication": p.get("activeForApplication"),
                "assignments": [],
            }
            for a in p.get("assignments", []) or []:
                slot = a.get("slotId")
                card_id = a.get("cardId")
                parsed = parse_slot(slot) if slot else None
                item = {
                    "slotId": slot,
                    "cardId": card_id,
                    "card_in_db": card_id in cards_index,
                }
                if parsed and parsed[1] in SLOT_BUTTON_MAP:
                    target, conf, reason = SLOT_BUTTON_MAP[parsed[1]]
                    item["gearport_control"] = target
                    item["confidence"] = conf
                    if reason:
                        item["reason"] = reason
                    if parsed[2]:
                        item["modifiers"] = parsed[2]
                elif parsed and parsed[1] == "mouse" and parsed[2] == ["settings"]:
                    item["gearport_control"] = "NOT-A-BINDING (настройка устройства)"
                    item["confidence"] = "settings"
                else:
                    item["gearport_control"] = "UNPARSED"
                    item["confidence"] = "unparsed"
                    plan["unmapped_assignments"].append(slot)
                entry["assignments"].append(item)
            plan["profiles"].append(entry)

        plan["ok"] = True
    except sqlite3.Error as e:
        plan["errors"].append(f"ошибка чтения: {e}")
    finally:
        try:
            con.close()
        except Exception:
            pass
    return plan


# --- render (GHUB) -----------------------------------------------------------


def render(plan: dict) -> str:
    out = ["План миграции G HUB -> Gearport (MigrationPlan, read-only)", ""]
    out.append(f"БД: {plan['db']}")
    if plan.get("db_size"):
        out.append(f"размер: {plan['db_size']} байт")
    for e in plan.get("errors", []):
        out.append(f"ОШИБКА: {e}")
    if plan.get("tables_not_whitelisted"):
        out.append("вне белого списка (не читались): "
                   + ", ".join(f"`{t}`" for t in plan["tables_not_whitelisted"]))
    out.append("")
    out.append("Белый список:")
    for t, cols in plan["whitelist"]["tables"].items():
        out.append(f"  таблица {t}: {', '.join(cols)}")
    out.append(f"  ключи блоба: {', '.join(plan['whitelist']['blob_keys'])}")
    out.append("")
    out.append(f"Устройства ({len(plan['devices'])}):")
    for d in plan["devices"]:
        parts = [f"{k}={v}" for k, v in d.items()
                 if not isinstance(v, (dict, list))]
        out.append("  - " + ", ".join(parts))
    out.append("")
    out.append(f"Профили ({len(plan['profiles'])}):")
    for p in plan["profiles"]:
        out.append(f"  - {p['name']} (id={p['id']}, app={p['applicationId']}, "
                   f"active={p['activeForApplication']})")
        for a in p["assignments"]:
            mods = (" [" + "+".join(a.get("modifiers", [])) + "]") \
                if a.get("modifiers") else ""
            card = "в БД" if a["card_in_db"] else "на устройстве"
            out.append(f"      {a['slotId']}{mods} -> {a['gearport_control']}"
                       f" ({a['confidence']}, карта {card})")
    if plan.get("unmapped_assignments"):
        out.append("")
        out.append("Без отображения: "
                   + ", ".join(sorted(set(plan["unmapped_assignments"]))))
    out.append("")
    for n in plan["notes"]:
        out.append(f"Примечание: {n}")
    return "\n".join(out)


# --- LGS 9.04 -> MigrationPlan (контракт §2.2, §4.2) -------------------------
#
# Белый список LGS-полей (контракт §4.2, единственная копия решения здесь):
#
#   settings.json:  current_profile_id, profiler.defaultProfile,
#                   profiler.lastProfile, mainapp.autostart,
#                   mainwindow.lastUsedDevice,
#                   gameApplets[*].launch.type
#   profiles\*.xml: macros (name, guid, keystroke/mousefunction/multikey),
#                   assignments (contextid, shiftstate, macroguid),
#                   pointers (reportrate, dpitable, movement),
#                   backlight (color), script (только длина, как данные)
#
# Запрещено к чтению: Applets\**\logi.cfg, Images\**, HKCU\...\Log\*,
# %APPDATA%\Logitech\**, mobile.service_guid, ghubDevices.json
# (только маркер в detect). Секретные имена (probe_common.name_is_secret)
# в белый список не входят; значения не раскрываются.

LGS_SETTINGS_WHITELIST = (
    "current_profile_id",
    "profiler.defaultProfile",
    "profiler.lastProfile",
    "mainapp.autostart",
    "mainwindow.lastUsedDevice",
)

# Контракт §3: shift_states - enum [1, 2, 3].
LGS_SHIFT_STATES_OK = (1, 2, 3)


def _local(tag: str) -> str:
    """'{ns}profile' -> 'profile'."""
    return tag.rsplit("}", 1)[-1]


def _children(el, name: str):
    return [c for c in el if _local(c.tag) == name]


def _attr(el, name: str):
    return el.get(name) if el is not None else None


def lgs_parse_xml(path: Path) -> dict:
    """Разбирает один LGS-профильный XML по белому списку (без секретов).

    Возвращает: file, profile, macros[], assignments[] (по contextid),
    pointers[], backlight[], script_bytes. Только значения из белого
    списка контракта §4.2.
    """
    import xml.etree.ElementTree as ET
    out = {"file": path.name, "profile": None, "macros": [],
           "assignments": [], "pointers": [], "backlight": [],
           "script_bytes": 0}
    try:
        root = ET.parse(path).getroot()
    except ET.ParseError as e:
        out["error"] = f"невалидный XML: {e}"
        return out
    for prof in _children(root, "profile"):
        name = _attr(prof, "name")
        out["profile"] = {
            "name": mask_value(name) if name_is_secret(name) else name,
            "guid": _attr(prof, "guid"),
        }
        # макросы
        for macros in _children(prof, "macros"):
            for m in _children(macros, "macro"):
                if _children(m, "keystroke"):
                    mtype = "keystroke"
                elif _children(m, "mousefunction"):
                    mtype = "mousefunction"
                elif _children(m, "multikey"):
                    mtype = "multikey"
                else:
                    mtype = "unknown"
                name = _attr(m, "name")
                out["macros"].append({
                    "name": name,
                    "guid": _attr(m, "guid"),
                    "type": mtype,
                    "repeatmode": _attr(m, "repeatmode"),
                })
        # привязки: группируем по contextid
        seen: dict[str, dict] = {}
        for ass in _children(prof, "assignments"):
            for a in _children(ass, "assignment"):
                cid = _attr(a, "contextid")
                if not cid:
                    continue
                e = seen.setdefault(cid, {"contextid": cid, "shift_states": set(),
                                          "macroguid": None})
                try:
                    e["shift_states"].add(int(_attr(a, "shiftstate")))
                except (TypeError, ValueError):
                    pass
                if _attr(a, "macroguid"):
                    e["macroguid"] = _attr(a, "macroguid")
        out["assignments"] = [
            {"contextid": e["contextid"],
             "shift_states": sorted(e["shift_states"]),
             "macroguid": e["macroguid"]}
            for e in sorted(seen.values(), key=lambda x: x["contextid"])]
        # pointers: reportrate, dpitable, movement
        for ptrs in _children(prof, "pointers"):
            for ptr in _children(ptrs, "pointer"):
                p = {"devicemodel": _attr(ptr, "devicemodel"), "modes": []}
                for mode in _children(ptr, "mode"):
                    m = {"shiftstate": _attr(mode, "shiftstate")}
                    rr = _children(mode, "reportrate")
                    if rr:
                        m["reportrate"] = _attr(rr[0], "rate")
                    dt = _children(mode, "dpitable")
                    if dt:
                        m["dpi_levels"] = [
                            {"x": _attr(d, "x"), "y": _attr(d, "y"),
                             "enabled": _attr(d, "enabled")}
                            for d in _children(dt[0], "dpi")]
                    mv = _children(mode, "movement")
                    if mv:
                        m["movement"] = {"speed": _attr(mv[0], "speed"),
                                        "acceleration": _attr(mv[0], "acceleration")}
                    p["modes"].append(m)
                out["pointers"].append(p)
        # backlight
        for bl in _children(prof, "backlight"):
            out["backlight"].append({
                "devicemodel": _attr(bl, "devicemodel"),
                "modes": [{"shiftstate": _attr(m, "shiftstate"),
                           "color": _attr(m, "color")}
                          for m in _children(bl, "mode")],
            })
        # скрипт: только длина как данные, не выполнять
        for scr in _children(prof, "script"):
            out["script_bytes"] = len((scr.text or "").encode("utf-8"))
    return out


def _settings_get(j: dict, dotpath: str):
    cur = j
    for p in dotpath.split("."):
        if not isinstance(cur, dict) or p not in cur:
            return None
        cur = cur[p]
    return cur


def _lgs_build(lgs_dir: Path, install_dir: Path):
    """Внутренняя сборка LGS-плана. Возвращает (plan, errors, notes,
    item_count). Read-only; контракт §3 + отладочная диагностика.
    """
    import datetime as dt
    now = dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    items: list[dict] = []
    errors: list[str] = []
    notes: list[str] = [
        "read-only: ничего не пишется; целевые файлы создаёт только apply",
        "скрипт LGS переносится как данные (длина в отчёте), не выполняется",
        "белый список полей - миграционный контракт §4.2; остальное не читается",
    ]

    def add(iid: str, src_kind: str, src_path: str, tgt_kind: str,
            tgt_path: str, sha: str, shift_states=None):
        it = {"id": iid,
              "source_ref": {"kind": src_kind, "path": src_path},
              "target": {"kind": tgt_kind, "path": tgt_path},
              "sha256": sha}
        if shift_states is not None:
            it["shift_states"] = shift_states
        items.append(it)

    plan: dict = {
        "schema_version": 1,
        "kind": "gearport-migration-plan",
        "built_at": now,
        "source": {"id": "lgs"},
        "items": items,
        "backup": [],
        "crosschecks": [
            {"name": "no-assignment-duplicates"},
            {"name": "autostart-matches"},
        ],
    }
    errors: list[str] = []
    notes: list[str] = [
        "read-only: ничего не пишется; целевые файлы создаёт только apply",
        "скрипт LGS переносится как данные (длина в отчёте), не выполняется",
        "белый список полей - миграционный контракт §4.2; остальное не читается",
    ]

    # версия из HKLM (маркер detect)
    try:
        import lgs_probe
        ver = lgs_probe.lgs_version_from_hklm()
        if ver:
            plan["source"]["version"] = ver
    except Exception:
        pass

    if not lgs_dir.is_dir():
        errors.append(f"каталог LGS не найден: {lgs_dir}")
        return plan, errors, notes, 0

    sha_cache: dict[Path, str] = {}

    def file_sha(p: Path) -> str:
        if p not in sha_cache:
            sha_cache[p] = sha256_file(p)
        return sha_cache[p]

    # settings.json (белый список)
    sj = lgs_dir / "settings.json"
    if sj.is_file():
        try:
            j = json.loads(sj.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as e:
            errors.append(f"settings.json: {e}")
            j = None
        if isinstance(j, dict):
            sj_sha = file_sha(sj)
            for key in LGS_SETTINGS_WHITELIST:
                if name_is_secret(key):
                    continue
                v = _settings_get(j, key)
                if v is None:
                    continue
                if key == "mainapp.autostart":
                    if isinstance(v, bool):
                        add("lgs-autostart", "lgs-json-path",
                            "settings.json:mainapp.autostart",
                            "gearport-autostart", "autostart.flag",
                            sj_sha)
                elif isinstance(v, str):
                    add(f"lgs-setting-{key.replace('.', '-')}",
                        "lgs-json-path", f"settings.json:{key}",
                        "gearport-profile", f"profile.json#{key}", sj_sha)
            # gameApplets[*].launch.type (детерминированный id: sha-префикс)
            ga = j.get("gameApplets")
            if isinstance(ga, dict):
                for appkey, app in ga.items():
                    if not isinstance(app, dict):
                        continue
                    lt = _settings_get(app, "launch.type")
                    if lt is None:
                        continue
                    tag = hashlib.sha1(appkey.encode("utf-8")).hexdigest()[:8]
                    add(f"lgs-gameapplet-{tag}",
                        "lgs-json-path",
                        f"settings.json:gameApplets[{appkey!r}].launch.type",
                        "gearport-profile", "profile.json#game-applets",
                        sj_sha)
    else:
        errors.append("settings.json не найден")

    # профили (XML, белый список)
    profiles_dir = lgs_dir / "profiles"
    xml_files = sorted(profiles_dir.glob("*.xml")) if profiles_dir.is_dir() else []
    if not xml_files:
        errors.append("нет профилей: profiles\\*.xml")
    for n_file, xf in enumerate(xml_files):
        xsha = file_sha(xf)
        parsed = lgs_parse_xml(xf)
        if parsed.get("error"):
            errors.append(f"{xf.name}: {parsed['error']}")
            continue
        pfx = f"./{xf.name}"
        for n_macro, m in enumerate(parsed["macros"]):
            mid = m["guid"] or f"n{n_macro}-{m['name']}"
            add(f"lgs-macro-{mid}",
                "lgs-xml-path", f"{pfx}:macros/macro[{m['name']!r}]",
                "gearport-macro", f"macros/{m['guid'] or m['name']}",
                xsha)
        for a in parsed["assignments"]:
            ss = [s for s in a["shift_states"] if s in LGS_SHIFT_STATES_OK]
            add(f"lgs-binding-{a['contextid']}",
                "lgs-xml-path",
                f"{pfx}:assignments/assignment[@contextid='{a['contextid']}']",
                "gearport-binding",
                f"bindings/{a['contextid'].lower()}",
                xsha, shift_states=ss)
            if len(ss) != len(a["shift_states"]):
                out_of_range = sorted(set(a["shift_states"]) - set(LGS_SHIFT_STATES_OK))
                notes.append(f"{a['contextid']}: вне контракта shiftstate "
                             f"{out_of_range} - записаны только 1/2/3")
        for p in parsed["pointers"]:
            model = p["devicemodel"] or "unknown"
            for m in p["modes"]:
                sl = m["shiftstate"]
                if m.get("reportrate") is not None:
                    add(f"lgs-reportrate-{model}-{sl}",
                        "lgs-xml-path",
                        f"{pfx}:pointers/pointer[@devicemodel='{model}']"
                        f"/mode[@shiftstate='{sl}']/reportrate",
                        "gearport-dpi", f"dpi/{model}/reportrate",
                        xsha)
                if m.get("dpi_levels"):
                    add(f"lgs-dpi-{model}-{sl}",
                        "lgs-xml-path",
                        f"{pfx}:pointers/pointer[@devicemodel='{model}']"
                        f"/mode[@shiftstate='{sl}']/dpitable",
                        "gearport-dpi", f"dpi/{model}/levels",
                        xsha)
        for bl in parsed["backlight"]:
            add(f"lgs-backlight-{bl['devicemodel']}",
                "lgs-xml-path",
                f"{pfx}:backlight[@devicemodel='{bl['devicemodel']}']",
                "gearport-backlight",
                f"backlight/{bl['devicemodel']}", xsha)
        if parsed.get("script_bytes"):
            notes.append(f"{xf.name}: скрипт {parsed['script_bytes']} байт - "
                         "как данные, не выполнять")

    ids = [it["id"] for it in items]
    dupes = sorted({x for x in ids if ids.count(x) > 1})
    if dupes:
        errors.append(f"дублирующиеся id в плане: {dupes}")

    return plan, errors, notes, len(items)


def lgs_plan(lgs_dir: Path, install_dir: Path) -> dict:
    """Контрактный MigrationPlan из LGS 9.04 (без отладочных полей)."""
    plan, _errors, _notes, _count = _lgs_build(lgs_dir, install_dir)
    return plan


def render_lgs(plan: dict, errors: list, notes: list, item_count: int) -> str:
    out = ["План миграции LGS 9.04 -> Gearport (MigrationPlan, read-only)", ""]
    if plan.get("source", {}).get("version"):
        out.append(f"версия: {plan['source']['version']}")
    for e in errors:
        out.append(f"ОШИБКА: {e}")
    out.append(f"Элементов плана: {item_count}")
    kinds: dict[str, int] = {}
    for it in plan.get("items", []):
        k = it["target"]["kind"]
        kinds[k] = kinds.get(k, 0) + 1
    for k, n in sorted(kinds.items()):
        out.append(f"  {k}: {n}")
    for n in notes:
        out.append(f"Примечание: {n}")
    return "\n".join(out)


def main_ghub(args) -> int:
    plan = plan_for_db(args.db)
    if args.json:
        print(json.dumps(plan, ensure_ascii=False, indent=2, default=str))
    else:
        print(render(plan))
    return 0


def main_lgs(args) -> int:
    plan, errors, notes, item_count = _lgs_build(args.lgs_dir, args.install_dir)
    if args.json:
        print(json.dumps(plan, ensure_ascii=False, indent=2, default=str))
    else:
        print(render_lgs(plan, errors, notes, item_count))
    return 0


def main() -> int:
    default_dir = Path(__import__("os").environ.get(
        "LOCALAPPDATA", ".")) / "Logitech" / "Logitech Gaming Software"
    ap = argparse.ArgumentParser(
        description="read-only G HUB / LGS 9.04 -> Gearport migration "
                    "plan builder")
    ap.add_argument("--db", type=Path,
                    default=Path(r"C:\Users\Greensneak\AppData\Local\LGHUB\settings.db"),
                    help="путь к G HUB settings.db")
    ap.add_argument("--lgs", action="store_true",
                    help="строить план из LGS 9.04 (вместо G HUB)")
    ap.add_argument("--lgs-dir", type=Path, default=default_dir,
                    help="каталог данных LGS")
    ap.add_argument("--install-dir", type=Path,
                    default=Path(r"C:\Program Files\Logitech Gaming Software"),
                    help="каталог установки LGS (только проверка наличия)")
    ap.add_argument("--json", action="store_true",
                    help="JSON-вывод вместо markdown")
    args = ap.parse_args()

    if args.lgs:
        return main_lgs(args)
    return main_ghub(args)


if __name__ == "__main__":
    sys.exit(main())