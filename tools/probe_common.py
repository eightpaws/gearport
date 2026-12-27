"""Shared read-only helpers for Gearport import probes (WP7).

Secret-name blacklist and structure-only walkers used by ghub_probe.py
and lgs_probe.py. Single copy of the blacklist decision lives here.
"""

from __future__ import annotations

import hashlib
import re
from pathlib import Path

# --- secret blacklist (single source for both probes) -----------------------

SECRET_SUBSTRINGS = (
    "token", "secret", "passw", "credential", "auth", "apikey",
    "api_key", "serial", "hostid", "email", "account", "signature",
    "privkey", "privatekey", "private_key",
)
SECRET_EXACT = {"pin", "otp", "oauth", "bearer"}


def name_is_secret(name: str) -> bool:
    """True if a key/value name matches the secret blacklist."""
    n = re.sub(r"[^a-z0-9]", "", str(name).lower())
    return n in SECRET_EXACT or any(s in n for s in SECRET_SUBSTRINGS)


# --- digests ----------------------------------------------------------------


def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def sniff(blob: bytes) -> tuple[str, str]:
    """(format, <=8-byte magic hex). Never returns the blob itself."""
    head = blob[:8].hex()
    stripped = blob.lstrip()
    if stripped[:1] in (b"{", b"["):
        return "json", head
    if stripped[:4] == b"SQLite":
        return "sqlite", head
    if stripped[:2] in (b"\xff\xd8", b"\x89P"):
        return "image", head
    return "binary", head


# --- structure-only walk -----------------------------------------------------


def walk_structure(obj, depth: int = 0, max_depth: int = 4, prefix: str = "") -> list[str]:
    """Key names and container sizes, never values. Secret-named keys are
    listed but never expanded."""
    lines: list[str] = []
    if depth > max_depth:
        return lines
    if isinstance(obj, dict):
        for k, v in obj.items():
            if name_is_secret(k):
                lines.append(f"{prefix}{k}: [СЕКРЕТ — не раскрывается]")
                continue
            if isinstance(v, dict):
                lines.append(f"{prefix}{k}: dict({len(v)})")
                lines.extend(walk_structure(v, depth + 1, max_depth, prefix + "  "))
            elif isinstance(v, list):
                lines.append(f"{prefix}{k}: list({len(v)})")
                if v and isinstance(v[0], (dict, list)) and depth + 1 <= max_depth:
                    lines.append(f"{prefix}  [0]:")
                    lines.extend(walk_structure(v[0], depth + 2, max_depth, prefix + "    "))
            elif isinstance(v, bool):
                lines.append(f"{prefix}{k}: bool")
            elif isinstance(v, (int, float)):
                lines.append(f"{prefix}{k}: number")
            elif v is None:
                lines.append(f"{prefix}{k}: null")
            else:
                lines.append(f"{prefix}{k}: string")
    return lines