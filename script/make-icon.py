#!/usr/bin/env python3
"""Make the app icon from a square illustration.

    uv run --with pillow script/make-icon.py                      # resources/icon/source.jpg
    uv run --with pillow script/make-icon.py other-source.png
    uv run --with pillow script/make-icon.py --dev                # AppIcon-dev.icns from icon-1024.png

Writes resources/icon/icon-1024.png, AppIcon.icns (macOS), icon.ico
(Windows, embedded in the .exe by crates/app/build.rs), icon-512.png
(Linux, beside the .desktop file in the tarball; the AppImage's) and
hicolor/<n>.png (Linux: the hicolor theme's sizes from 16 to 256, with
icon-512.png for 512, for the .deb, the .rpm and the tarball's install.sh). The
illustration is masked to a macOS (Big Sur and later) rounded square on
Apple's icon grid: 824 px of content centered in a 1024 px canvas, with
squircle corners and a soft shadow below. The .icns holds every size from
16 to 1024 at 1x and 2x, made with `sips` and `iconutil` (macOS only).

--dev writes AppIcon-dev.icns, the icon of a dev build's .app
(script/bundle-mac): icon-1024.png with an orange "DEV" band across the
tile's lower part, so a dev build is told from an installed release in the
Dock and the Finder. It holds sizes up to 256 at 2x (the Dock's largest),
which keeps the file small. Run it again after changing the icon.
"""

import math
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "resources" / "icon"
CANVAS = 1024
CONTENT = 824
# The squircle's exponent: about Apple's continuous corners.
SQUIRCLE = 5.0
# How much of the illustration's edge to leave out. The art is full
# bleed, so none: it fills the rounded square to its edges.
CROP = 0.0


def squircle_mask(size: int, scale: int = 4) -> Image.Image:
    """An anti-aliased superellipse filling a size × size square."""
    big = size * scale
    r = big / 2
    points = []
    steps = 2048
    for i in range(steps):
        t = 2 * math.pi * i / steps
        c, s = math.cos(t), math.sin(t)
        x = r + r * math.copysign(abs(c) ** (2 / SQUIRCLE), c)
        y = r + r * math.copysign(abs(s) ** (2 / SQUIRCLE), s)
        points.append((x, y))
    mask = Image.new("L", (big, big), 0)
    ImageDraw.Draw(mask).polygon(points, fill=255)
    return mask.resize((size, size), Image.LANCZOS)


def master(source: Path) -> Image.Image:
    art = Image.open(source).convert("RGB")
    w, h = art.size
    side = min(w, h)
    inset = round(side * CROP)
    left, top = (w - side) // 2 + inset, (h - side) // 2 + inset
    art = art.crop((left, top, left + side - 2 * inset, top + side - 2 * inset))
    art = art.resize((CONTENT, CONTENT), Image.LANCZOS)

    mask = squircle_mask(CONTENT)
    offset = (CANVAS - CONTENT) // 2

    # A soft shadow, a little below the tile.
    shadow = Image.new("L", (CANVAS, CANVAS), 0)
    shadow.paste(mask, (offset, offset + 12))
    shadow = shadow.filter(ImageFilter.GaussianBlur(18)).point(lambda v: v * 0.45)
    icon = Image.new("RGBA", (CANVAS, CANVAS), (0, 0, 0, 0))
    icon.putalpha(shadow)

    tile = art.convert("RGBA")
    tile.putalpha(mask)
    # A faint light rim, so the tile's dark edges read on a dark Dock.
    rim = ImageChops.subtract(mask, mask.filter(ImageFilter.MinFilter(5))).point(lambda v: v * 0.25)
    tile.alpha_composite(Image.merge("RGBA", (*[Image.new("L", (CONTENT, CONTENT), 255)] * 3, rim)))
    icon.alpha_composite(tile, (offset, offset))
    return icon


# The app's UI font, for the dev icon's band.
FONT = ROOT / "crates" / "app" / "assets" / "fonts" / "IBMPlexSans-SemiBold.ttf"


def dev_icon(icon: Image.Image) -> Image.Image:
    """`icon` with an orange "DEV" band across the tile's lower part."""
    offset = (CANVAS - CONTENT) // 2
    top, bottom = round(CONTENT * 0.66), round(CONTENT * 0.86)
    band = Image.new("RGBA", (CONTENT, CONTENT), (0, 0, 0, 0))
    draw = ImageDraw.Draw(band)
    draw.rectangle((0, top, CONTENT, bottom), fill=(242, 120, 24, 240))
    font = ImageFont.truetype(str(FONT), size=round((bottom - top) * 0.74))
    draw.text((CONTENT / 2, (top + bottom) / 2), "DEV", font=font, fill=(255, 255, 255, 255), anchor="mm")
    # Inside the rounded square only.
    band.putalpha(ImageChops.multiply(band.getchannel("A"), squircle_mask(CONTENT)))
    out = icon.copy()
    out.alpha_composite(band, (offset, offset))
    return out


def icns(icon: Image.Image, out: Path, sizes=(16, 32, 128, 256, 512)) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        iconset = Path(tmp) / "AppIcon.iconset"
        iconset.mkdir()
        master_png = Path(tmp) / "master.png"
        icon.save(master_png)
        for size in sizes:
            for scale in (1, 2):
                px = size * scale
                name = f"icon_{size}x{size}{'@2x' if scale == 2 else ''}.png"
                subprocess.run(
                    ["sips", "-z", str(px), str(px), str(master_png), "--out", str(iconset / name)],
                    check=True,
                    capture_output=True,
                )
        subprocess.run(["iconutil", "-c", "icns", str(iconset), "-o", str(out)], check=True)


def ico(icon: Image.Image, out: Path) -> None:
    sizes = [(px, px) for px in (16, 24, 32, 48, 64, 128, 256)]
    icon.save(out, format="ICO", sizes=sizes)


# The hicolor icon theme's usual app icon sizes, but 512 (icon-512.png).
HICOLOR = (16, 24, 32, 48, 64, 128, 256)


def hicolor(icon: Image.Image, out: Path) -> None:
    out.mkdir(parents=True, exist_ok=True)
    for px in HICOLOR:
        icon.resize((px, px), Image.LANCZOS).save(out / f"{px}.png", optimize=True)


def main() -> None:
    if sys.argv[1:] == ["--dev"]:
        icon = dev_icon(Image.open(OUT / "icon-1024.png").convert("RGBA"))
        icns(icon, OUT / "AppIcon-dev.icns", sizes=(16, 32, 128, 256))
        print(OUT / "AppIcon-dev.icns")
        return
    source = Path(sys.argv[1]) if len(sys.argv) > 1 else OUT / "source.jpg"
    OUT.mkdir(parents=True, exist_ok=True)
    icon = master(source)
    icon.save(OUT / "icon-1024.png", optimize=True)
    icns(icon, OUT / "AppIcon.icns")
    ico(icon, OUT / "icon.ico")
    icon.resize((512, 512), Image.LANCZOS).save(OUT / "icon-512.png", optimize=True)
    hicolor(icon, OUT / "hicolor")
    for name in ("icon-1024.png", "AppIcon.icns", "icon.ico", "icon-512.png", "hicolor"):
        print(OUT / name)


if __name__ == "__main__":
    main()
