#!/usr/bin/env python3
"""Gearport icon master generator.

Draws the Gearport mark - a gear ring with an arrow exiting through the
hub ("порт", "шестерёнка", "стрелка") - and writes the raster set in two
detail tiers so every icon size stays legible:

- sizes up to 32 px use SMALL geometry: 4 wide teeth, a thick arrow, a
  smaller hub. At 16-32 px the 8-tooth mark's teeth are sub-pixel (they
  merge into a lumpy ring) and the thin arrow loses its head (it reads as
  a dash); the simplified mark keeps teeth countable and the arrowhead
  visible at every small size;
- sizes above 32 px keep the FULL 8-tooth geometry, where the fine
  detail is resolvable.

Outputs (the committed paths and names are kept because build.rs, rc.exe,
packaging and the desktop binary reference them):

- design/icon/gearport/gearport.svg / gearport-prism.svg: the SVG masters,
  emitted from the FULL geometry so the two stay in sync;
- design/icon/gearport/gearport.ico: ICO with 16/24/32/48/64/128/256 PNG
  entries, each rendered at its own tier;
- design/icon/gearport/gearport-tray{,-white,-prism}@2x.png: tray glyphs,
  36 px monochrome, SMALL tier (the shell displays them at 16-24 px);
- replaces the committed contents of the existing paths:
  design/icon/openlogi.{png,ico}, openlogi-{16..512}.png,
  openlogi-prism.{png,ico}, the two .icon documents' Assets,
  crates/openlogi-desktop/icon/AppIcon.icns,
  crates/openlogi-agent/assets/tray-icon{,-white,-prism}@2x.png.

No SVG renderer (Inkscape/cairosvg/rsvg) and no ImageMagick are installed,
so the raster is drawn here with Pillow at 4x supersampling and downscaled
with LANCZOS; the ICO and ICNS containers are written by hand (both accept
PNG payloads). The .icon documents keep their upstream names and structure:
only the artwork they reference is replaced, so `cargo xtask macos icon`
(actool, Xcode 26+) can still rebuild AppIcon.icns and Assets.car.

`main()` writes the assets, then `verify()` re-parses every PNG, the ICO
and ICNS containers and both SVGs it emitted (headers, sizes, XML
well-formedness) and prints a summary, so a bad write fails here instead
of shipping.
"""
from __future__ import annotations

import io
import math
import os
import struct
import xml.etree.ElementTree as ET
from dataclasses import dataclass

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
DESIGN = os.path.join(ROOT, "design", "icon")
GEARPORT = os.path.join(DESIGN, "gearport")

SS = 4  # supersampling factor for the rasterizer
MASTER = 1024

# --- geometry shared by both tiers, master (1024) units ------------------
R_ROOT = 296.0
R_TIP = 398.0
TILE_INSET = 32.0
TILE_RADIUS = 230.0
C = 512.0

# --- palette ------------------------------------------------------------
TILE_TOP = (26, 33, 45)
TILE_BOT = (16, 20, 28)
GEAR_TOP = (194, 208, 221)
GEAR_BOT = (141, 158, 177)
ARROW_TOP = (191, 233, 251)
ARROW_BOT = (62, 184, 232)
MONO_DARK = (26, 29, 35)
PRISM_BANDS = [(99, 230, 168), (62, 123, 232), (196, 75, 224)]
SPARK = (255, 255, 255)


@dataclass(frozen=True)
class Gear:
    """One detail tier of the mark: gear outline + arrow + hub size."""

    n_teeth: int
    rot: float
    half_tip: float
    half_root: float
    hole_r: float
    arrow: tuple  # polygon points, master units


def _arrow_points(tail: float, shaft: float, shoulder: float, head: float, tip: float):
    """Right-pointing exit arrow polygon, master units.

    The shaft runs from `tail` to `shoulder` at half-height `shaft`; the
    head is a triangle from `shoulder` (half-height `head`) to the point
    at `tip`. Slim proportions for large sizes, fat ones for small.
    """
    return (
        (C + tail, C - shaft),
        (C + shoulder, C - shaft),
        (C + shoulder, C - head),
        (C + tip, C),
        (C + shoulder, C + head),
        (C + shoulder, C + shaft),
        (C + tail, C + shaft),
    )


FULL = Gear(
    n_teeth=8,
    rot=0.0,
    half_tip=8.0,
    half_root=14.0,
    hole_r=245.0,
    arrow=_arrow_points(tail=-240.0, shaft=42.0, shoulder=85.0, head=100.0, tip=235.0),
)
# Small tier: 4 wide teeth stay countable at 16 px; the fat shaft and head
# keep the arrow pointing-right at every size. The tail stops inside the
# hub; the tip crosses the ring so the arrow reads as exiting the port.
SMALL = Gear(
    n_teeth=4,
    rot=0.0,
    half_tip=17.0,
    half_root=27.0,
    hole_r=214.0,
    arrow=_arrow_points(tail=-205.0, shaft=56.0, shoulder=60.0, head=112.0, tip=250.0),
)
SMALL_MAX = 32  # sizes up to this use the SMALL tier


def geometry_for(size_px: int) -> Gear:
    """The tier a render size should use."""
    return SMALL if size_px <= SMALL_MAX else FULL


def gear_points(gear: Gear, step: float = 0.25) -> list[tuple[float, float]]:
    """Gear outline polygon for one tier, master units."""
    pts = []
    period = 360.0 / gear.n_teeth
    n = int(360 / step)
    for i in range(n):
        a = i * step
        k = round((a - gear.rot) / period)
        d = abs(a - gear.rot - k * period)
        if d <= gear.half_tip:
            r = R_TIP
        elif d >= gear.half_root:
            r = R_ROOT
        else:
            t = (d - gear.half_tip) / (gear.half_root - gear.half_tip)
            r = R_TIP + (R_ROOT - R_TIP) * t
        ang = math.radians(a)
        pts.append((C + r * math.cos(ang), C - r * math.sin(ang)))
    return pts


def polygon_mask(points, big: int, hole_r: float | None = None, blur: float = 0.006) -> Image.Image:
    """L mask at `big` px, slightly blurred to soften the edges."""
    m = big / MASTER
    mask = Image.new("L", (big, big), 0)
    d = ImageDraw.Draw(mask)
    d.polygon([(x * m, y * m) for x, y in points], fill=255)
    if hole_r is not None:
        r = hole_r * m
        d.ellipse((C * m - r, C * m - r, C * m + r, C * m + r), fill=0)
    return mask.filter(ImageFilter.GaussianBlur(big * blur))


def gradient(size: tuple[int, int], top, bot) -> Image.Image:
    g = Image.new("RGBA", size, (0, 0, 0, 0))
    d = ImageDraw.Draw(g)
    w, h = size
    for y in range(h):
        t = y / max(1, h - 1)
        c = tuple(int(top[k] + (bot[k] - top[k]) * t) for k in range(3)) + (255,)
        d.line([(0, y), (w, y)], fill=c)
    return g


def rounded_mask(size: tuple[int, int]) -> Image.Image:
    w, h = size
    m = Image.new("L", size, 0)
    d = ImageDraw.Draw(m)
    inset = TILE_INSET * w / MASTER
    d.rounded_rectangle(
        (inset, inset, w - inset, h - inset), radius=TILE_RADIUS * w / MASTER, fill=255
    )
    return m


def render(size_px: int, tile: bool = True, prism: bool = False, mono=None, gear: Gear | None = None) -> Image.Image:
    """The mark as RGBA at `size_px`, defaulting to the tier for that size.

    Small sizes get a tighter blur so the edges do not bleed into each
    other at 1-2 px features.
    """
    g = gear if gear is not None else geometry_for(size_px)
    big = size_px * SS
    blur = 0.003 if size_px <= SMALL_MAX else 0.006
    img = Image.new("RGBA", (big, big), (0, 0, 0, 0))

    gear_mask = polygon_mask(gear_points(g), big, hole_r=g.hole_r, blur=blur)
    arrow_mask = polygon_mask(g.arrow, big, blur=blur)

    if tile:
        img = Image.alpha_composite(
            img,
            Image.composite(
                gradient((big, big), TILE_TOP, TILE_BOT),
                Image.new("RGBA", (big, big), (0, 0, 0, 0)),
                rounded_mask((big, big)),
            ),
        )

    if mono is not None:
        glyph = ImageChops.lighter(gear_mask, arrow_mask)
        solid = Image.new("RGBA", (big, big), mono + (255,))
        solid.putalpha(glyph)
        img = Image.alpha_composite(img, solid)
    else:
        gear_layer = Image.new("RGBA", (big, big), (0, 0, 0, 0))
        gear_layer.paste(gradient((big, big), GEAR_TOP, GEAR_BOT), mask=gear_mask)
        img = Image.alpha_composite(img, gear_layer)

        arrow_layer = Image.new("RGBA", (big, big), (0, 0, 0, 0))
        arrow_layer.paste(gradient((big, big), ARROW_BOT, ARROW_TOP), mask=arrow_mask)
        img = Image.alpha_composite(img, arrow_layer)

        if prism:
            bands = Image.new("RGBA", (big, big), (0, 0, 0, 0))
            d = ImageDraw.Draw(bands)
            for i, col in enumerate(PRISM_BANDS):
                band = _rotated_band((i - 1) * 110.0, width=70.0)
                d.polygon(_scale(band, big / MASTER), fill=col + (130,))
            spark = _rotated_band(40.0, width=14.0)
            d.polygon(_scale(spark, big / MASTER), fill=SPARK + (180,))
            bands = Image.composite(bands, Image.new("RGBA", (big, big), (0, 0, 0, 0)), arrow_mask)
            img = Image.alpha_composite(img, bands)

    return img.resize((size_px, size_px), Image.LANCZOS)


def _scale(pts, m: float) -> list[tuple[float, float]]:
    return [(x * m, y * m) for x, y in pts]


def _rotated_band(off: float, width: float = 70.0) -> list[tuple[float, float]]:
    """A band rotated -35 degrees across the mark center, master units."""
    ang = math.radians(-35)
    ca, sa = math.cos(ang), math.sin(ang)
    pts = []
    for along, across in [(-700, -width / 2), (700, -width / 2), (700, width / 2), (-700, width / 2)]:
        x = off + along * ca - across * sa
        y = along * sa + across * ca
        pts.append((C + x, C + y))
    return pts


def write_ico(path: str, payloads: dict[int, bytes]) -> None:
    """ICO container, one PNG entry per size (Vista+ format)."""
    sizes = sorted(payloads)
    blobs = [payloads[s] for s in sizes]
    with open(path, "wb") as f:
        f.write(struct.pack("<HHH", 0, 1, len(sizes)))
        off = 6 + 16 * len(sizes)
        for s, b in zip(sizes, blobs):
            f.write(struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(b), off))
            off += len(b)
        for b in blobs:
            f.write(b)


def write_icns(path: str, payloads: list[tuple[str, bytes]]) -> None:
    """ICNS container, PNG payload entries (the types actool itself writes)."""
    body = b"".join(struct.pack(">I4s", len(b) + 8, t.encode()) + b for t, b in payloads)
    with open(path, "wb") as f:
        f.write(b"icns" + struct.pack(">I", len(body) + 8) + body)


def png_bytes(img: Image.Image) -> bytes:
    buf = io.BytesIO()
    img.save(buf, format="PNG", optimize=True)
    return buf.getvalue()


def svg_master(prism: bool = False) -> str:
    def path_d(pts):
        return "M " + " L ".join(f"{x:.1f},{y:.1f}" for x, y in pts) + " Z"

    hole_r = FULL.hole_r
    hole = (
        f"M {C - hole_r},{C} A {hole_r},{hole_r} 0 1 0 {C + hole_r},{C} "
        f"A {hole_r},{hole_r} 0 1 0 {C - hole_r},{C} Z"
    )
    defs = f"""  <linearGradient id="tile" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#1A212D"/><stop offset="1" stop-color="#10141C"/>
  </linearGradient>
  <linearGradient id="gear" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#C2D0DD"/><stop offset="1" stop-color="#8D9EB1"/>
  </linearGradient>
  <linearGradient id="arrow" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#BFE9FB"/><stop offset="1" stop-color="#3EB8E8"/>
  </linearGradient>"""
    extra = ""
    if prism:
        bands = "\n".join(
            f'  <polygon points="{_band_svg_points(i)}" fill="#{c[0]:02X}{c[1]:02X}{c[2]:02X}" fill-opacity="0.5"/>'
            for i, c in enumerate(PRISM_BANDS)
        )
        extra = bands + f'\n  <polygon points="{_band_svg_points(1, width=14.0, off=40.0)}" fill="#FFFFFF" fill-opacity="0.7"/>'
    name = "gearport-prism" if prism else "gearport"
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {MASTER} {MASTER}" width="{MASTER}" height="{MASTER}">
  <title>{name} - Gearport mark</title>
  <defs>
{defs}
  </defs>
  <rect x="{TILE_INSET}" y="{TILE_INSET}" width="{MASTER - 2 * TILE_INSET}" height="{MASTER - 2 * TILE_INSET}" rx="{TILE_RADIUS}" fill="url(#tile)"/>
  <path fill="url(#gear)" fill-rule="evenodd" d="{path_d(gear_points(FULL))} {hole}"/>
{extra}
  <path fill="url(#arrow)" d="{path_d(FULL.arrow)}"/>
</svg>
"""


def _band_svg_points(i: int, width: float = 70.0, off: float | None = None) -> str:
    if off is None:
        off = (i - 1) * 110.0
    pts = _rotated_band(off, width=width)
    return " ".join(f"{x:.1f},{y:.1f}" for x, y in pts)


def main() -> None:
    os.makedirs(GEARPORT, exist_ok=True)
    ico_sizes = [16, 24, 32, 48, 64, 128, 256]

    master_img = render(MASTER)
    prism_img = render(MASTER, prism=True)

    # --- SVG masters -----------------------------------------------------
    with open(os.path.join(GEARPORT, "gearport.svg"), "w", encoding="utf-8") as f:
        f.write(svg_master(prism=False))
    with open(os.path.join(GEARPORT, "gearport-prism.svg"), "w", encoding="utf-8") as f:
        f.write(svg_master(prism=True))

    # --- ICO ---------------------------------------------------------------
    ico_payloads = {s: png_bytes(render(s)) for s in ico_sizes}
    write_ico(os.path.join(GEARPORT, "gearport.ico"), ico_payloads)
    prism_ico = {s: png_bytes(render(s, prism=True)) for s in ico_sizes}
    write_ico(os.path.join(GEARPORT, "gearport-prism.ico"), prism_ico)

    # --- tray glyphs (36 px monochrome template for the menu bar) ---------
    # SMALL tier: the shell shows these at 16-24 px, where the FULL teeth
    # dissolve into a blurry ring (verified by comparison sheets).
    dark = render(36, tile=False, gear=SMALL, mono=MONO_DARK)
    white = render(36, tile=False, gear=SMALL, mono=(255, 255, 255))
    dark.save(os.path.join(GEARPORT, "gearport-tray@2x.png"), optimize=True)
    white.save(os.path.join(GEARPORT, "gearport-tray-white@2x.png"), optimize=True)

    # prism tray: black glyph with a gradient alpha (upstream LA shape)
    alpha = dark.getchannel("A")
    w, h = alpha.size
    grad = Image.new("L", (w, h))
    gd = ImageDraw.Draw(grad)
    for y in range(h):
        v = int(255 - 120 * y / max(1, h - 1))
        gd.line([(0, y), (w, y)], fill=v)
    la = Image.merge("LA", (Image.new("L", (w, h), 0), Image.composite(grad, Image.new("L", (w, h), 0), alpha)))
    la.save(os.path.join(GEARPORT, "gearport-tray-prism@2x.png"), optimize=True)

    # --- replace committed paths, names unchanged --------------------------
    master_img.save(os.path.join(DESIGN, "openlogi.png"), optimize=True)
    for s in (16, 32, 48, 64, 128, 256, 512):
        render(s).save(os.path.join(DESIGN, f"openlogi-{s}.png"), optimize=True)
    prism_img.save(os.path.join(DESIGN, "openlogi-prism.png"), optimize=True)

    write_ico(os.path.join(DESIGN, "openlogi.ico"), ico_payloads)
    write_ico(os.path.join(DESIGN, "openlogi-prism.ico"), prism_ico)

    for doc, name in (("openlogi.icon", "OpenLogi.png"), ("openlogi-prism.icon", "OpenLogi-1.png")):
        assets = os.path.join(DESIGN, doc, "Assets")
        os.makedirs(assets, exist_ok=True)
        img = prism_img if "prism" in doc else master_img
        img.save(os.path.join(assets, name), optimize=True)

    icns_payloads = []
    for t, s in (("ic11", 32), ("ic12", 64), ("ic07", 128), ("ic08", 256),
                 ("ic13", 256), ("ic09", 512), ("ic14", 512), ("ic10", 1024)):
        icns_payloads.append((t, png_bytes(render(s))))
    write_icns(os.path.join(ROOT, "crates", "openlogi-desktop", "icon", "AppIcon.icns"), icns_payloads)

    tray_dir = os.path.join(ROOT, "crates", "openlogi-agent", "assets")
    dark.save(os.path.join(tray_dir, "tray-icon@2x.png"), optimize=True)
    white.save(os.path.join(tray_dir, "tray-icon-white@2x.png"), optimize=True)
    la.save(os.path.join(tray_dir, "tray-icon-prism@2x.png"), optimize=True)

    print("wrote", GEARPORT)


ICNS_TYPE_SIZES = {"ic11": 32, "ic12": 64, "ic07": 128, "ic08": 256, "ic13": 256, "ic09": 512, "ic14": 512, "ic10": 1024}
PNG_SIG = b"\x89PNG\r\n\x1a\n"


def _png_dims(path: str) -> tuple[int, int]:
    with Image.open(path) as im:
        return im.size


def verify() -> None:
    """Re-read every artifact main() wrote and check structure and sizes.

    Raises AssertionError on the first mismatch, so a broken write fails
    the generator instead of shipping bad icons.
    """
    checks = 0

    png_expect = {
        os.path.join(DESIGN, "openlogi.png"): 1024,
        os.path.join(DESIGN, "openlogi-prism.png"): 1024,
        os.path.join(DESIGN, "openlogi.icon", "Assets", "OpenLogi.png"): 1024,
        os.path.join(DESIGN, "openlogi-prism.icon", "Assets", "OpenLogi-1.png"): 1024,
        os.path.join(GEARPORT, "gearport-tray@2x.png"): 36,
        os.path.join(GEARPORT, "gearport-tray-white@2x.png"): 36,
        os.path.join(GEARPORT, "gearport-tray-prism@2x.png"): 36,
        os.path.join(ROOT, "crates", "openlogi-agent", "assets", "tray-icon@2x.png"): 36,
        os.path.join(ROOT, "crates", "openlogi-agent", "assets", "tray-icon-white@2x.png"): 36,
        os.path.join(ROOT, "crates", "openlogi-agent", "assets", "tray-icon-prism@2x.png"): 36,
    }
    for s in (16, 32, 48, 64, 128, 256, 512):
        png_expect[os.path.join(DESIGN, f"openlogi-{s}.png")] = s
    for p, s in png_expect.items():
        assert _png_dims(p) == (s, s), (p, _png_dims(p), "expected", (s, s))
        checks += 1

    ico_expect = [16, 24, 32, 48, 64, 128, 256]
    for ico_path in (
        os.path.join(GEARPORT, "gearport.ico"),
        os.path.join(GEARPORT, "gearport-prism.ico"),
        os.path.join(DESIGN, "openlogi.ico"),
        os.path.join(DESIGN, "openlogi-prism.ico"),
    ):
        with open(ico_path, "rb") as f:
            data = f.read()
        reserved, ico_type, count = struct.unpack_from("<HHH", data)
        assert (reserved, ico_type, count) == (0, 1, len(ico_expect)), (ico_path, reserved, ico_type, count)
        entries = [struct.unpack_from("<BBBBHHII", data, 6 + 16 * i) for i in range(count)]
        seen = []
        body = 6 + 16 * count
        for i, (w, h, _ncolors, _res, _planes, _bpp, size, off) in enumerate(entries):
            w = w or 256
            h = h or 256
            blob = data[off : off + size]
            assert blob[:8] == PNG_SIG, (ico_path, i, "not a PNG payload")
            iw, ih = struct.unpack_from(">II", blob, 16)
            assert (w, h) == (iw, ih), (ico_path, i, (w, h), (iw, ih))
            assert size == len(blob), (ico_path, i, size, len(blob))
            seen.append(w)
        # payload blobs laid out back-to-back, in size order, from `body`
        ordered = sorted(seen)
        assert ordered == ico_expect, (ico_path, ordered)
        pos = body
        for e in entries:
            size = e[6]
            assert data[pos : pos + 8] == PNG_SIG, (ico_path, pos)
            pos += size
        assert pos == len(data), (ico_path, pos, len(data))
        checks += 1

    icns_path = os.path.join(ROOT, "crates", "openlogi-desktop", "icon", "AppIcon.icns")
    with open(icns_path, "rb") as f:
        data = f.read()
    assert data[:4] == b"icns", icns_path
    total = struct.unpack_from(">I", data, 4)[0]
    assert total == len(data), (icns_path, total, len(data))
    pos = 8
    seen = {}
    while pos < len(data):
        size = struct.unpack_from(">I", data, pos)[0]
        itype = data[pos + 4 : pos + 8].decode()
        blob = data[pos + 8 : pos + size]
        assert blob[:8] == PNG_SIG, (icns_path, itype)
        # PNG IHDR at byte 16 (8 sig + 4 len + 4 "IHDR")
        iw, ih = struct.unpack_from(">II", blob, 16)
        want = ICNS_TYPE_SIZES[itype]
        assert (iw, ih) == (want, want), (icns_path, itype, (iw, ih), (want, want))
        seen[itype] = size
        pos += size
    assert sorted(seen) == sorted(ICNS_TYPE_SIZES), (icns_path, sorted(seen))
    checks += 1

    for svg_path in (
        os.path.join(GEARPORT, "gearport.svg"),
        os.path.join(GEARPORT, "gearport-prism.svg"),
    ):
        root = ET.parse(svg_path).getroot()
        assert root.tag.endswith("svg"), (svg_path, root.tag)
        assert root.get("viewBox") == f"0 0 {MASTER} {MASTER}", (svg_path, root.get("viewBox"))
        checks += 1

    print(f"verified {checks} artifacts under {DESIGN} + agent/tray assets")


if __name__ == "__main__":
    main()
    verify()
