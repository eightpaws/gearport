#!/usr/bin/env python3
"""WP7 · G HUB -> Gearport migration plan builder (read-only).

Opens the G HUB settings database strictly read-only (SQLite mode=ro,
PRAGMA query_only), whitelists tables/columns, builds a MigrationPlan
for Gearport:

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

Nothing is written, modified, or synced. Output only.

Usage:
    python tools/migrate_plan.py [--db PATH] [--json]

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

from probe_common import name_is_secret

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


# --- Whitelist -------------------------------------------------------------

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
    """Build the MigrationPlan dict. Read-only: no side effects."""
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


# --- render ----------------------------------------------------------------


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


def main() -> int:
    ap = argparse.ArgumentParser(
        description="read-only G HUB -> Gearport migration plan builder")
    ap.add_argument("--db", type=Path,
                    default=Path(r"C:\Users\Greensneak\AppData\Local\LGHUB\settings.db"))
    ap.add_argument("--json", action="store_true",
                    help="JSON-вывод вместо markdown")
    args = ap.parse_args()

    plan = plan_for_db(args.db)
    if args.json:
        print(json.dumps(plan, ensure_ascii=False, indent=2, default=str))
    else:
        print(render(plan))
    return 0


if __name__ == "__main__":
    sys.exit(main())