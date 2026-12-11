#!/usr/bin/env python3
"""Draws the Windows and Linux icons and installer images from the Mac brush path.

The brush lives in Sources/AllClean/Brand/BrushPath.swift and the colors in
design/tokens.json, so every icon matches the Mac app. Needs cairosvg and Pillow:

    pip install cairosvg pillow
    python3 packaging/brand/make_assets.py
"""
import io
import json
import pathlib
import re

import cairosvg
from PIL import Image

ROOT = pathlib.Path(__file__).resolve().parents[2]
SWIFT = ROOT / "Sources" / "AllClean" / "Brand" / "BrushPath.swift"
TOKENS = json.loads((ROOT / "design" / "tokens.json").read_text(encoding="utf-8"))
ASSETS = ROOT / "desktop" / "assets"
LINUX = ROOT / "packaging" / "linux"
WINDOWS = ROOT / "packaging" / "windows"

POINT = r"CGPoint\(x: ([\d.]+), y: ([\d.]+)\)"


def paths() -> dict:
    """Turns each static func in BrushPath.swift into SVG path data."""
    found = {}
    for name, body in re.findall(r"static func (\w+)\(in rect: CGRect\) -> CGPath \{(.*?)return p", SWIFT.read_text(), re.S):
        parts = []
        for line in body.splitlines():
            points = re.findall(POINT, line)
            if "move(to:" in line:
                parts.append("M{} {}".format(*points[0]))
            elif "addLine(to:" in line:
                parts.append("L{} {}".format(*points[0]))
            elif "addCurve(to:" in line:
                end, c1, c2 = points
                parts.append("C{} {} {} {} {} {}".format(*c1, *c2, *end))
            elif "closeSubpath" in line:
                parts.append("Z")
        found[name] = " ".join(parts)
    return found


P = paths()
GRAD = TOKENS["iconGradient"]
ICE = TOKENS["colors"]["brandIce"]["light"]
LIGHT = TOKENS["colors"]["brandLight"]["light"]


def tile_svg() -> str:
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="256" height="256">
<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
<stop offset="0" stop-color="{GRAD['start']}"/><stop offset="1" stop-color="{GRAD['end']}"/></linearGradient></defs>
<path d="{P['tile']}" fill="url(#g)"/>
<path d="{P['handle']}" fill="{ICE}"/>
<path d="{P['bristles']}" fill="{LIGHT}"/>
</svg>
"""


def panel_svg(width: int, height: int) -> str:
    """The tall image on the left of the installer: brand gradient with the brush."""
    mark = width * 0.9
    x = (width - mark) / 2
    y = (height - mark) / 2
    scale = mark / 256
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}">
<defs><linearGradient id="g" x1="0" y1="0" x2="0.4" y2="1">
<stop offset="0" stop-color="{GRAD['start']}"/><stop offset="1" stop-color="{GRAD['end']}"/></linearGradient></defs>
<rect width="{width}" height="{height}" fill="url(#g)"/>
<g transform="translate({x:.2f} {y:.2f}) scale({scale:.4f})">
<path d="{P['handle']}" fill="{ICE}"/><path d="{P['bristles']}" fill="{LIGHT}"/></g>
</svg>
"""


def png(svg: str, size: int, height: int | None = None) -> Image.Image:
    data = cairosvg.svg2png(bytestring=svg.encode(), output_width=size, output_height=height or size)
    return Image.open(io.BytesIO(data)).convert("RGBA")


def bmp(image: Image.Image, path: pathlib.Path) -> None:
    """Inno Setup wants 24-bit BMPs: flatten on white."""
    flat = Image.new("RGB", image.size, "white")
    flat.paste(image, mask=image.split()[3])
    flat.save(path)


def main() -> None:
    tile = tile_svg()
    (ASSETS / "brand").mkdir(parents=True, exist_ok=True)
    (ASSETS / "brand" / "tile.svg").write_text(tile, encoding="utf-8")

    # Tray icon as raw RGBA, so the app needs no image decoder.
    (ASSETS / "brand" / "tray-32.rgba").write_bytes(png(tile, 32).tobytes())

    icons = LINUX / "icons" / "hicolor"
    for size in (16, 24, 32, 48, 64, 128, 256, 512):
        folder = icons / f"{size}x{size}" / "apps"
        folder.mkdir(parents=True, exist_ok=True)
        png(tile, size).save(folder / "allclean.png")
    scalable = icons / "scalable" / "apps"
    scalable.mkdir(parents=True, exist_ok=True)
    (scalable / "allclean.svg").write_text(tile, encoding="utf-8")

    WINDOWS.mkdir(parents=True, exist_ok=True)
    png(tile, 256).save(WINDOWS / "allclean.ico", sizes=[(s, s) for s in (16, 20, 24, 32, 40, 48, 64, 128, 256)])
    for scale in (100, 150, 200):
        f = scale / 100
        big = (round(164 * f), round(314 * f))
        bmp(png(panel_svg(*big), *big), WINDOWS / f"wizard-{scale}.bmp")
        small = round(55 * f)
        bmp(png(tile, small), WINDOWS / f"wizard-small-{scale}.bmp")


if __name__ == "__main__":
    main()
