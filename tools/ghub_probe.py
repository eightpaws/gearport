#!/usr/bin/env python3
"""WP7 · G HUB settings.db read-only probe (Gearport).

Opens the G HUB settings database strictly read-only (SQLite mode=ro,
PRAGMA query_only), whitelists tables/columns, walks the JSON blob
structure, masks secret-named keys and prints SHA-256 digests.
No configuration values are ever printed; nothing is written.

Usage:
    python tools/ghub_probe.py [--db PATH] [--json] [--max-depth N]
"""

from __future__ import annotations

import argparse
import json
import sqlite3
import sys
from pathlib import Path

from probe_common import (
    name_is_secret,
    sha256_bytes,
    sha256_file,
    sniff,
    walk_structure,
)

DEFAULT_DB = Path(r"C:\Users\Greensneak\AppData\Local\LGHUB\settings.db")

# --- whitelist -------------------------------------------------------------

TABLE_WHITELIST = {
    "data": ["_id", "_date_created", "file"],
    "snapshots": ["_id", "_date_created", "uuid", "label", "file"],
}


def open_ro(path: Path) -> sqlite3.Connection:
    uri = f"file:{path.as_posix()}?mode=ro"
    con = sqlite3.connect(uri, uri=True)
    con.execute("PRAGMA query_only=ON")
    return con


# --- probe ------------------------------------------------------------------


def probe(db: Path, max_depth: int) -> dict:
    report: dict = {"db": str(db), "exists": db.is_file(), "errors": []}
    if not db.is_file():
        return report

    report["size"] = db.stat().st_size
    report["sha256"] = sha256_file(db)
    wal = db.with_name(db.name + "-wal")
    if wal.is_file():
        report["wal"] = {"size": wal.stat().st_size, "sha256": sha256_file(wal)}

    tables: dict = {}
    try:
        con = open_ro(db)
    except sqlite3.Error as e:
        report["errors"].append(f"cannot open read-only: {e}")
        return report

    try:
        actual = {r[0] for r in con.execute(
            "SELECT name FROM sqlite_master WHERE type='table'")}
        report["tables_found"] = sorted(actual)
        report["tables_ignored_not_whitelisted"] = sorted(actual - set(TABLE_WHITELIST))
        for tbl in sorted(set(TABLE_WHITELIST) & actual):
            col_info = con.execute(f"PRAGMA table_info('{tbl}')").fetchall()
            col_names = [r[1] for r in col_info]
            cols = set(col_names)
            allowed = [c for c in TABLE_WHITELIST[tbl] if c in cols]
            skipped = [c for c in TABLE_WHITELIST[tbl] if c not in cols]
            info: dict = {"columns_allowed": allowed, "columns_absent_from_schema": skipped}
            rows = []
            for row in con.execute(f"SELECT * FROM '{tbl}'"):
                d = dict(zip(col_names, row))
                entry: dict = {}
                for c in allowed:
                    v = d.get(c)
                    if c == "file" and isinstance(v, (bytes, bytearray)):
                        fmt, magic = sniff(v)
                        entry[c] = {"type": "blob", "len": len(v),
                                   "format": fmt, "magic_hex": magic,
                                   "sha256": sha256_bytes(v)}
                    else:
                        entry[c] = {"type": type(v).__name__}
                rows.append(entry)
            info["row_count"] = len(rows)
            info["rows"] = rows
            # JSON-структура бклоба data.file
            if tbl == "data" and rows:
                blob = con.execute(f"SELECT file FROM '{tbl}' ORDER BY _id LIMIT 1").fetchone()
                if blob and isinstance(blob[0], (bytes, bytearray)):
                    try:
                        j = json.loads(blob[0].decode("utf-8"))
                        info["blob_json_top_level_keys"] = (
                            sorted(j.keys()) if isinstance(j, dict) else f"list({len(j)})")
                        info["blob_structure"] = walk_structure(j, max_depth=max_depth)
                    except (UnicodeDecodeError, json.JSONDecodeError):
                        info["blob_note"] = "bloб не JSON — только хэш и магические байты"
            tables[tbl] = info
    except sqlite3.Error as e:
        report["errors"].append(f"ошибка чтения: {e}")
    finally:
        try:
            con.close()
        except Exception:
            pass
    report["tables"] = tables
    return report


def render_md(rep: dict) -> str:
    db = Path(rep["db"])
    out = ["### G HUB: settings.db", ""]
    if not rep["exists"]:
        out.append(f"- файл не найден: `{db}` — проба выполнена, данных нет.")
        return "\n".join(out)
    out.append(f"- файл: `{db}`")
    out.append(f"- размер: {rep['size']} байт")
    out.append(f"- SHA-256 файла: `{rep['sha256']}`")
    if "wal" in rep:
        out.append(f"- WAL: {rep['wal']['size']} байт, SHA-256 `{rep['wal']['sha256']}`")
    for e in rep.get("errors", []):
        out.append(f"- ОШИБКА: {e}")
    out.append("- таблицы в БД: " + ", ".join(f"`{t}`" for t in rep.get("tables_found", [])))
    if rep.get("tables_ignored_not_whitelisted"):
        out.append("- вне белого списка (не читались): "
                   + ", ".join(f"`{t}`" for t in rep["tables_ignored_not_whitelisted"]))
    for tbl, info in rep.get("tables", {}).items():
        out.append("")
        out.append(f"#### таблица `{tbl}` (белый список: {', '.join(info['columns_allowed'])})")
        out.append(f"- строк: {info['row_count']}")
        if info.get("columns_absent_from_schema"):
            out.append(f"- колонок из белого списка нет в схеме: "
                       + ", ".join(info["columns_absent_from_schema"]))
        for i, r in enumerate(info["rows"], 1):
            parts = []
            for c, v in r.items():
                if v.get("type") == "blob":
                    parts.append(f"{c}: BLOB {v['len']} Б, {v['format']}, "
                                 f"магия {v['magic_hex']}, SHA-256 `{v['sha256']}`")
                else:
                    parts.append(f"{c}: {v['type']}")
            out.append(f"- строка {i}: " + "; ".join(parts))
        if "blob_structure" in info:
            out.append("- структура JSON-блоба (ключи и типы, значения не печатаются):")
            out.append("")
            out.extend("  " + ln for ln in info["blob_structure"])
    return "\n".join(out)


def main() -> int:
    ap = argparse.ArgumentParser(description="read-only G HUB settings.db probe")
    ap.add_argument("--db", type=Path, default=DEFAULT_DB)
    ap.add_argument("--json", action="store_true", help="JSON output instead of markdown")
    ap.add_argument("--max-depth", type=int, default=4)
    args = ap.parse_args()

    rep = probe(args.db, args.max_depth)
    if args.json:
        print(json.dumps(rep, ensure_ascii=False, indent=2, default=str))
    else:
        print(render_md(rep))
    return 0


if __name__ == "__main__":
    sys.exit(main())