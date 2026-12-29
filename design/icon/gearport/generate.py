#!/usr/bin/env python3
"""Gearport icon master generator.

Draws the Gearport mark - a gear ring with an arrow exiting through the
hub ("порт", "шестерёнка", "стрелка") - at a 1024 px master and writes:

- design/icon/gearport/gearport.svg / gearport-prism.svg: the SVG masters,
  emitted from the same geometry as the raster so the two stay in sync;
- design/icon/gearport/gearport.ico: ICO with 16/24/32/48/64/128/256 PNG
  entries;
- design/icon/gearport/gearport-tray{,-white,-prism}@2x.png: tray glyphs;
- replaces the committed contents of the existing paths (names kept because
  build.rs, packaging and the desktop binary reference them):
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
"""
from __future__ import annotations

import io
import math
import os
import struct

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
DESIGN = os.path.join(ROOT, "design", "icon")
GEARPORT = os.path.join(DESIGN, "gearport")

SS = 4  # supersampling factor for the rasterizer
MASTER = 1024

# --- mark geometry, all in master (1024) units, origin top-left ---------
N_TEETH = 8
ROT = 0.0  # tooth centers at ROT + k * 45 degrees
R_ROOT = 296.0
R_TIP = 398.0
HALF_TIP = 8.0  # tooth half-angle at the tip, degrees
HALF_ROOT = 14.0  # tooth half-angle at the root
HOLE_R = 245.0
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


def gear_points(step: float = 0.25) -> list[tuple[float, float]]:
    """Gear outline polygon, master units."""
    pts = []
    period = 360.0 / N_TEETH
    n = int(360 / step)
    for i in range(n):
        a = i * step
        k = round((a - ROT) / period)
        d = abs(a - ROT - k * period)
        if d <= HALF_TIP:
            r = R_TIP
        elif d >= HALF_ROOT:
            r = R_ROOT
        else:
            t = (d - HALF_TIP) / (HALF_ROOT - HALF_TIP)
            r = R_TIP + (R_ROOT - R_TIP) * t
        ang = math.radians(a)
        pts.append((C + r * math.cos(ang), C - r * math.sin(ang)))
    return pts


def arrow_points() -> list[tuple[float, float]]:
    """Exit arrow polygon through the hub, master units.

    Long thin shaft with a modest head so the shape reads as an arrow
    even at 32 px, unlike a wide hexagonal wedge.
    """
    return [
        (C - 240, C - 42), (C + 85, C - 42), (C + 85, C - 100),
        (C + 235, C), (C + 85, C + 100), (C + 85, C + 42), (C - 240, C + 42),
    ]


def _scale(pts, m: float) -> list[tuple[float, float]]:
    return [(x * m, y * m) for x, y in pts]


def polygon_mask(points, big: int, hole_r: float | None = None) -> Image.Image:
    """L mask at `big` px, slightly blurred to soften the edges."""
    m = big / MASTER
    mask = Image.new("L", (big, big), 0)
    d = ImageDraw.Draw(mask)
    d.polygon(_scale(points, m), fill=255)
    if hole_r is not None:
        r = hole_r * m
        d.ellipse((C * m - r, C * m - r, C * m + r, C * m + r), fill=0)
    return mask.filter(ImageFilter.GaussianBlur(big * 0.006))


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


def render(size_px: int, tile: bool = True, prism: bool = False, mono=None) -> Image.Image:
    """The mark as RGBA at `size_px`."""
    big = size_px * SS
    img = Image.new("RGBA", (big, big), (0, 0, 0, 0))

    gear_mask = polygon_mask(gear_points(), big, hole_r=HOLE_R)
    arrow_mask = polygon_mask(arrow_points(), big)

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

    hole = (
        f"M {C - HOLE_R},{C} A {HOLE_R},{HOLE_R} 0 1 0 {C + HOLE_R},{C} "
        f"A {HOLE_R},{HOLE_R} 0 1 0 {C - HOLE_R},{C} Z"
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
  <path fill="url(#gear)" fill-rule="evenodd" d="{path_d(gear_points())} {hole}"/>
{extra}
  <path fill="url(#arrow)" d="{path_d(arrow_points())}"/>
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

    master_img = render(MASTER, tile=True)
    prism_img = render(MASTER, tile=True, prism=True)

    # --- SVG masters -----------------------------------------------------
    with open(os.path.join(GEARPORT, "gearport.svg"), "w", encoding="utf-8") as f:
        f.write(svg_master(prism=False))
    with open(os.path.join(GEARPORT, "gearport-prism.svg"), "w", encoding="utf-8") as f:
        f.write(svg_master(prism=True))

    # --- ICO ---------------------------------------------------------------
    ico_payloads = {s: png_bytes(render(s, tile=True)) for s in ico_sizes}
    write_ico(os.path.join(GEARPORT, "gearport.ico"), ico_payloads)
    prism_ico = {s: png_bytes(render(s, tile=True, prism=True)) for s in ico_sizes}
    write_ico(os.path.join(GEARPORT, "gearport-prism.ico"), prism_ico)

    # --- tray glyphs (36 px monochrome template for the menu bar) ---------
    dark = render(MASTER, tile=False, mono=MONO_DARK).resize((36, 36), Image.LANCZOS)
    white = render(MASTER, tile=False, mono=(255, 255, 255)).resize((36, 36), Image.LANCZOS)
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
    for s in (16, 32, 48, 64, 128, 512):
        master_img.resize((s, s), Image.LANCZOS).save(
            os.path.join(DESIGN, f"openlogi-{s}.png"), optimize=True
        )
    prism_img_path = os.path.join(DESIGN, "openlogi-prism.png")
    with Image.open(prism_img_path) as old:
        size = old.width
    prism_img.resize((size, size), Image.LANCZOS).save(prism_img_path, optimize=True)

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
        icns_payloads.append((t, png_bytes(master_img.resize((s, s), Image.LANCZOS))))
    write_icns(os.path.join(ROOT, "crates", "openlogi-desktop", "icon", "AppIcon.icns"), icns_payloads)

    tray_dir = os.path.join(ROOT, "crates", "openlogi-agent", "assets")
    dark.save(os.path.join(tray_dir, "tray-icon@2x.png"), optimize=True)
    white.save(os.path.join(tray_dir, "tray-icon-white@2x.png"), optimize=True)
    la.save(os.path.join(tray_dir, "tray-icon-prism@2x.png"), optimize=True)

    print("wrote", GEARPORT)


if __name__ == "__main__":
    main()
