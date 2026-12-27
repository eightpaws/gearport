#!/usr/bin/env python3
"""WP7 · Logitech Gaming Software 9.04 read-only probe (Gearport).

Probes LGS by whitelist only:
  - registry HKCU\\Software\\Logitech\\Logitech Gaming Software (named values);
  - %LOCALAPPDATA%\\Logitech\\Logitech Gaming Software (settings.json,
    ghubDevices.json, profiles\\*.xml, Applets\\*\\logi.cfg);
  - install dir presence and LGS version from HKLM Uninstall keys.

Secret-named entries are masked. Device/product GUIDs and profile names are
reported (identifiers, not secrets). Nothing is written.

Usage:
    python tools/lgs_probe.py [--json] [--lgs-dir DIR] [--install-dir DIR]
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
from pathlib import Path

from probe_common import name_is_secret, sha256_file, sha256_bytes

REG_KEY = r"Software\Logitech\Logitech Gaming Software"

# registry values we are allowed to report by name
REG_VALUE_WHITELIST = {"Analytics", "AnalyticsFirstTime", "maxUpscaleResolution"}

# top-level settings.json keys we summarize
SETTINGS_TOP_WHITELIST = {
    "analytics", "current_profile_id", "gameApplets", "inputTracker", "lcd",
    "mainapp", "mainwindow", "mobile", "profiler", "splashscreen",
    "sync_effect_settings",
}

# identifier values that are safe to print (GUIDs of profiles/devices, not secrets)
ID_PATHS = {
    ("current_profile_id",): ("current_profile_id",),
    ("profiler", "defaultProfile"): ("profiler.defaultProfile",),
    ("profiler", "lastProfile"): ("profiler.lastProfile",),
    ("mainwindow", "lastUsedDevice"): ("mainwindow.lastUsedDevice",),
    ("mobile", "service_guid"): ("mobile.service_guid",),
}

REG_TYPE_NAMES = {
    0: "REG_NONE", 1: "REG_SZ", 2: "REG_EXPAND_SZ", 3: "REG_BINARY",
    4: "REG_DWORD", 7: "REG_QWORD", 11: "REG_JAVA_SCRIPT",
}


def _enum_subkeys(key):
    import winreg
    names = []
    i = 0
    while True:
        try:
            names.append(winreg.EnumKey(key, i))
            i += 1
        except OSError:
            break
    return names


def registry_probe() -> dict:
    import winreg
    rep = {"path": "HKCU\\" + REG_KEY, "values_found": [], "values_ignored": [],
           "subkeys": []}
    try:
        k = winreg.OpenKey(winreg.HKEY_CURRENT_USER, REG_KEY, 0, winreg.KEY_READ)
    except OSError:
        rep["error"] = "ключ реестра не найден"
        return rep
    i = 0
    while True:
        try:
            name, val, typ = winreg.EnumValue(k, i)
            i += 1
        except OSError:
            break
        if name_is_secret(name):
            rep["values_ignored"].append({"name": name, "reason": "секретный шаблон имени"})
            continue
        if name not in REG_VALUE_WHITELIST:
            rep["values_ignored"].append({"name": name, "reason": "вне белого списка"})
            continue
        entry = {"name": name, "type": REG_TYPE_NAMES.get(typ, str(typ))}
        if typ in (4, 7):  # DWORD/QWORD — безопасные флаги
            entry["value"] = int(val)
        elif typ == 3:
            entry["value"] = f"<{len(val)} байт, не печатается>"
        else:
            s = str(val)
            entry["value"] = f"<{type(val).__name__}, {len(s)} симв., не печатается>"
        rep["values_found"].append(entry)
    rep["subkeys"] = _enum_subkeys(k)
    return rep


def lgs_version_from_hklm() -> str | None:
    import winreg
    for flag in (winreg.KEY_WOW64_64KEY, winreg.KEY_WOW64_32KEY):
        try:
            root = winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE,
                                 r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
                                 0, winreg.KEY_READ | flag)
        except OSError:
            continue
        i = 0
        while True:
            try:
                name = winreg.EnumKey(root, i)
                i += 1
            except OSError:
                break
            try:
                sk = winreg.OpenKey(root, name, 0, winreg.KEY_READ)
                dn, _ = winreg.QueryValueEx(sk, "DisplayName")
                if "logitech gaming" in dn.lower():
                    try:
                        dv, _ = winreg.QueryValueEx(sk, "DisplayVersion")
                    except OSError:
                        dv = "?"
                    return f"{dn} {dv}"
            except OSError:
                continue
    return None


def dig(obj, path):
    cur = obj
    for p in path:
        if not isinstance(cur, dict) or p not in cur:
            return None
        cur = cur[p]
    return cur


def settings_json_probe(p: Path) -> dict:
    rep = {"path": str(p)}
    try:
        j = json.loads(p.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as e:
        rep["error"] = str(e)
        return rep
    if not isinstance(j, dict):
        rep["error"] = "ожидался JSON-объект"
        return rep
    rep["top_level_keys"] = sorted(j.keys())
    rep["top_level_outside_whitelist"] = sorted(set(j.keys()) - SETTINGS_TOP_WHITELIST)
    ids = {}
    for path_tuple, label in ID_PATHS.items():
        v = dig(j, path_tuple)
        if v is not None and not name_is_secret(label[0]):
            ids[label[0]] = str(v)
    rep["identifiers"] = ids
    rep["structure"] = []
    for k in sorted(SETTINGS_TOP_WHITELIST & set(j.keys())):
        v = j[k]
        rep["structure"].append(
            f"{k}: " + (f"{type(v).__name__}({len(v)})" if isinstance(v, (dict, list))
                       else ("bool" if isinstance(v, bool) else
                            "number" if isinstance(v, (int, float)) else
                            "null" if v is None else "string")))
    if isinstance(j.get("gameApplets"), dict):
        rep["gameApplets_count"] = len(j["gameApplets"])
        rep["gameApplets_names"] = sorted(
            str(a.get("name", "?")) for a in j["gameApplets"].values()
            if isinstance(a, dict) and not name_is_secret("name"))
    return rep


def ghub_devices_probe(p: Path) -> dict:
    rep = {"path": str(p)}
    try:
        j = json.loads(p.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as e:
        rep["error"] = str(e)
        return rep
    ids = j.get("ghubDevices", []) if isinstance(j, dict) else []
    rep["count"] = len(ids)
    rep["product_ids_sample20"] = [str(x) for x in ids[:20]]
    return rep


def profiles_probe(d: Path) -> list[dict]:
    rep = []
    if not d.is_dir():
        return rep
    for f in sorted(d.glob("*.xml")):
        txt = f.read_text(encoding="utf-8", errors="replace")
        name_m = re.search(r'<profile\b[^>]*\bname="([^"]*)"', txt)
        guid_m = re.search(r'\bguid="([^"]*)"', txt)
        rep.append({
            "file": f.name,
            "size": f.stat().st_size,
            "sha256": sha256_file(f),
            "profile_name": name_m.group(1) if name_m else None,
            "profile_guid": guid_m.group(1) if guid_m else None,
            "counts": {
                "modes": len(re.findall(r"<mode\b", txt)),
                "macros": len(re.findall(r"<macro\b", txt)),
                "assignments": len(re.findall(r"<assignment\b", txt)),
                "dpi_entries": len(re.findall(r"<dpi\b", txt)) + len(re.findall(r"<entry\b", txt)),
                "signatures": len(re.findall(r"<signature\b", txt)),
            },
        })
    return rep


def applets_probe(d: Path) -> list[dict]:
    rep = []
    if not d.is_dir():
        return rep
    for d1 in sorted(d.iterdir()):
        cfg = d1 / "logi.cfg"
        if not d1.is_dir() or not cfg.is_file():
            continue
        entry = {"dir": d1.name, "cfg_sha256": sha256_file(cfg),
                 "cfg_size": cfg.stat().st_size}
        try:
            j = json.loads(cfg.read_text(encoding="utf-8", errors="replace"))
            s = j.get("applet_settings", {}) if isinstance(j, dict) else {}
            led = s.get("led", []) if isinstance(s, dict) else []
            entry["applet_settings_keys"] = sorted(s.keys()) if isinstance(s, dict) else []
            entry["led_groups"] = [g.get("key") for g in led if isinstance(g, dict)]
            entry["led_items"] = sum(len(g.get("value", [])) for g in led
                                     if isinstance(g, dict) and isinstance(g.get("value"), list))
        except json.JSONDecodeError:
            entry["error"] = "logi.cfg не JSON"
        rep.append(entry)
    return rep


def probe(lgs_dir: Path, install_dir: Path) -> dict:
    rep = {"lgs_dir": str(lgs_dir), "install_dir": str(install_dir)}
    rep["registry"] = registry_probe()
    sj = lgs_dir / "settings.json"
    rep["settings_json"] = settings_json_probe(sj) if sj.is_file() else {"error": "нет файла"}
    gd = lgs_dir / "ghubDevices.json"
    rep["ghubDevices_json"] = ghub_devices_probe(gd) if gd.is_file() else {"error": "нет файла"}
    rep["profiles"] = profiles_probe(lgs_dir / "profiles")
    rep["applets"] = applets_probe(lgs_dir / "Applets")
    rep["install_dir_exists"] = install_dir.is_dir()
    v = lgs_version_from_hklm()
    rep["lgs_version"] = v if v else " версия в HKLM Uninstall не найдена"
    return rep


def render_md(rep: dict) -> str:
    out = ["### LGS 9.04: реестр и файлы", ""]
    out.append(f"- каталог данных: `{rep['lgs_dir']}` ({'есть' if Path(rep['lgs_dir']).is_dir() else 'НЕТ'})")
    out.append(f"- каталог установки: `{rep['install_dir']}` ({'есть' if rep['install_dir_exists'] else 'НЕТ'})")
    out.append(f"- версия: {rep['lgs_version']}")
    r = rep["registry"]
    out.append(f"- реестр `{r['path']}`:")
    if "error" in r:
        out.append(f"  - {r['error']}")
    for v in r["values_found"]:
        out.append(f"  - {v['name']} ({v['type']}) = {v['value']}")
    for v in r.get("values_ignored", []):
        out.append(f"  - {v['name']}: пропущен ({v['reason']})")
    if r.get("subkeys"):
        out.append("  - вложенные ключи (не читались, вне белого списка): " + ", ".join(r["subkeys"]))
    sj = rep["settings_json"]
    out.append("- `settings.json`:")
    if "error" in sj:
        out.append(f"  - {sj['error']}")
    else:
        out.append(f"  - верхний уровень: {', '.join('`' + k + '`' for k in sj['top_level_keys'])}")
        if sj.get("top_level_outside_whitelist"):
            out.append("  - вне белого списка: " + ", ".join(sj["top_level_outside_whitelist"]))
        for k, v in sj.get("identifiers", {}).items():
            out.append(f"  - {k}: `{v}`")
        out.append("  - структура (значения не печатаются):")
        out.extend("    - " + ln for ln in sj["structure"])
        if sj.get("gameApplets_count") is not None:
            out.append(f"  - gameApplets: {sj['gameApplets_count']} — " + ", ".join(sj.get("gameApplets_names", [])))
    gd = rep["ghubDevices_json"]
    out.append("- `ghubDevices.json`:")
    if "error" in gd:
        out.append(f"  - {gd['error']}")
    else:
        out.append(f"  - устройств: {gd['count']}")
        out.append("  - product id (выборка 20): " + ", ".join(gd["product_ids_sample20"]))
    profs = rep["profiles"]
    out.append(f"- `profiles/`: {len(profs)} xml")
    for p in profs:
        c = p["counts"]
        out.append(f"  - `{p['file']}`: {p['size']} Б, SHA-256 `{p['sha256']}`, "
                   f"name=\"{p['profile_name']}\", guid={p['profile_guid']}")
        out.append(f"    режимы: {c['modes']}, макросы: {c['macros']}, "
                   f"assignment: {c['assignments']}, подписи: {c['signatures']}")
    for a in rep["applets"]:
        out.append(f"- `Applets/{a['dir']}`: logi.cfg {a['cfg_size']} Б, "
                   f"SHA-256 `{a['cfg_sha256']}`")
        if "error" in a:
            out.append(f"  - {a['error']}")
        else:
            out.append(f"  - applet_settings: {', '.join(a['applet_settings_keys'])}; "
                       f"led-группы: {', '.join(str(g) for g in a['led_groups'])}; "
                       f"led-пунктов: {a['led_items']}")
    return "\n".join(out)


def main() -> int:
    ap = argparse.ArgumentParser(description="read-only LGS 9.04 probe")
    default_dir = Path(os.environ.get("LOCALAPPDATA", ".")) / "Logitech" / "Logitech Gaming Software"
    ap.add_argument("--lgs-dir", type=Path, default=default_dir)
    ap.add_argument("--install-dir", type=Path,
                    default=Path(r"C:\Program Files\Logitech Gaming Software"))
    ap.add_argument("--json", action="store_true", help="JSON output instead of markdown")
    args = ap.parse_args()

    rep = probe(args.lgs_dir, args.install_dir)
    if args.json:
        print(json.dumps(rep, ensure_ascii=False, indent=2, default=str))
    else:
        print(render_md(rep))
    return 0


if __name__ == "__main__":
    sys.exit(main())