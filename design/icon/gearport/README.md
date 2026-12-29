# Gearport icon masters

The Gearport mark: a gear ring with an arrow exiting through the hub
(порт / шестерёнка / стрелка). Hand-drawn geometry, no OpenLogi symbol.

## Contents

- `generate.py` - the only source of truth: draws the mark with Pillow at
  4x supersampling, writes the SVG masters, both ICOs, the tray glyphs,
  and replaces the committed contents of every path the build and
  packaging reference (`design/icon/openlogi*`, the two `.icon`
  documents' Assets, `AppIcon.icns`, `tray-icon*.png`). Names are kept
  because `build.rs` (rc.exe, Windows), `packaging/linux/nfpm.yaml` and
  `crates/openlogi-desktop/src/app_assets.rs` point at them.
- `gearport.svg` / `gearport-prism.svg` - master artwork, the same
  geometry the rasterizer uses.
- `gearport.ico` / `gearport-prism.ico` - 16/24/32/48/64/128/256 PNG
  entries.
- `gearport-tray@2x.png`, `gearport-tray-white@2x.png` - 36 px
  monochrome menu-bar templates (dark for light taskbars, white for
  dark); `gearport-tray-prism@2x.png` - the LA alpha-gradient tray
  prism.

## Regenerate

```sh
python design/icon/gearport/generate.py
```

## Known limitations

- No SVG renderer (Inkscape / rsvg / cairosvg) and no ImageMagick on the
  build machine, so the raster is drawn by `generate.py`, not by
  rendering the SVG. The ICO and ICNS containers are written by hand
  (both accept PNG payloads; the ICNS types follow the Apple icon table
  ic11/ic12/ic07/ic08/ic13/ic09/ic14/ic10).
- `design/icon/openlogi.icon` and `openlogi-prism.icon` remain the Icon
  Composer masters: only their referenced artwork was replaced, so
  `cargo xtask macos icon` (actool, Xcode 26+) can still compile
  `AppIcon.icns` and `Assets.car` on a Mac.
