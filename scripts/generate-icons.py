#!/usr/bin/env python3
"""Regenerate DamaLab icon assets from the source artwork.

Inputs (kept untouched):
    DamaLab.svg  - vector source
    DamaLab.png  - 512x512 transparent RGBA source

Outputs:
    crates/sim-app/icons/          web favicon, PWA and touch icons + SVG copy
    crates/sim-app/assets/         native window RGBA and Windows .ico
    crates/sim-app/res/            Android launcher mipmaps and adaptive foregrounds
    .github/social-preview.png     GitHub social preview (upload in repo settings)

Requires Pillow. Run from anywhere:
    python3 scripts/generate-icons.py
"""

from __future__ import annotations

import shutil
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
SOURCE_PNG = ROOT / "DamaLab.png"
SOURCE_SVG = ROOT / "DamaLab.svg"

APP_DIR = ROOT / "crates" / "sim-app"
WEB_ICON_DIR = APP_DIR / "icons"
ASSET_DIR = APP_DIR / "assets"
ANDROID_RES_DIR = APP_DIR / "res"
SOCIAL_PREVIEW = ROOT / ".github" / "social-preview.png"
FONT_PATH = ROOT / "crates" / "sim-view" / "assets" / "DejaVuSans.ttf"

DARK_BG = (20, 22, 31, 255)  # #14161f

WEB_PNG_SIZES = {
    "favicon-16x16.png": 16,
    "favicon-32x32.png": 32,
    "favicon-48x48.png": 48,
    "apple-touch-icon.png": 180,
    "icon-192.png": 192,
    "icon-512.png": 512,
    "icon-maskable-512.png": 512,
}

ANDROID_LEGACY_SIZES = {
    "mipmap-mdpi": 48,
    "mipmap-hdpi": 72,
    "mipmap-xhdpi": 96,
    "mipmap-xxhdpi": 144,
    "mipmap-xxxhdpi": 192,
}

ANDROID_ADAPTIVE_SIZES = {
    "mipmap-mdpi": 108,
    "mipmap-hdpi": 162,
    "mipmap-xhdpi": 216,
    "mipmap-xxhdpi": 324,
    "mipmap-xxxhdpi": 432,
}


def resize_rgba(image: Image.Image, size: int) -> Image.Image:
    """Resize an RGBA image with premultiplied alpha to avoid edge halos."""
    return (
        image.convert("RGBa")
        .resize((size, size), Image.Resampling.LANCZOS)
        .convert("RGBA")
    )


def on_background(
    icon: Image.Image, canvas_size: int, content_scale: float, background: tuple[int, int, int, int]
) -> Image.Image:
    """Center a scaled copy of the icon on an opaque square background."""
    canvas = Image.new("RGBA", (canvas_size, canvas_size), background)
    content_size = round(canvas_size * content_scale)
    content = resize_rgba(icon, content_size)
    offset = (canvas_size - content_size) // 2
    canvas.alpha_composite(content, (offset, offset))
    return canvas


def save_png(image: Image.Image, path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    image.save(path, format="PNG", optimize=True)


def save_ico(icon: Image.Image, path: Path, sizes: tuple[int, ...]) -> None:
    # Supply pre-resized frames so Pillow does not downscale straight RGBA itself.
    frames = [resize_rgba(icon, size) for size in sizes]
    path.parent.mkdir(parents=True, exist_ok=True)
    frames[-1].save(
        path,
        format="ICO",
        sizes=[(size, size) for size in sizes],
        append_images=frames[:-1],
    )


def generate_web_icons(icon: Image.Image) -> None:
    WEB_ICON_DIR.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(SOURCE_SVG, WEB_ICON_DIR / "damalab.svg")
    for name, size in WEB_PNG_SIZES.items():
        if name == "apple-touch-icon.png":
            # iOS fills transparency with black; use the dark brand background.
            image = on_background(icon, size, 0.84, DARK_BG)
        elif name == "icon-maskable-512.png":
            # Maskable icons need an opaque background and safe-zone padding.
            image = on_background(icon, size, 0.70, DARK_BG)
        else:
            image = resize_rgba(icon, size)
        save_png(image, WEB_ICON_DIR / name)
    save_ico(icon, WEB_ICON_DIR / "favicon.ico", (16, 32, 48))


def generate_native_assets(icon: Image.Image) -> None:
    raw = resize_rgba(icon, 256).tobytes()
    ASSET_DIR.mkdir(parents=True, exist_ok=True)
    (ASSET_DIR / "damalab-256.rgba").write_bytes(raw)
    save_ico(icon, ASSET_DIR / "damalab.ico", (16, 24, 32, 48, 64, 128, 256))


def generate_android_icons(icon: Image.Image) -> None:
    for folder, size in ANDROID_LEGACY_SIZES.items():
        save_png(resize_rgba(icon, size), ANDROID_RES_DIR / folder / "ic_launcher.png")
    for folder, size in ANDROID_ADAPTIVE_SIZES.items():
        foreground = on_background(icon, size, 0.60, (0, 0, 0, 0))
        save_png(foreground, ANDROID_RES_DIR / folder / "ic_launcher_foreground.png")


def generate_social_preview(icon: Image.Image) -> None:
    width, height = 1280, 640
    canvas = Image.new("RGBA", (width, height), DARK_BG)
    draw = ImageDraw.Draw(canvas)

    # Subtle purple glow behind the mark, drawn from the artwork's mid palette.
    glow = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    glow_pixels = glow.load()
    center_x, center_y = width // 2, 245
    max_dist = 430.0
    for y in range(height):
        for x in range(width):
            dist = ((x - center_x) ** 2 + (y - center_y) ** 2) ** 0.5
            if dist < max_dist:
                strength = (1.0 - dist / max_dist) ** 2
                glow_pixels[x, y] = (122, 58, 196, int(70 * strength))
    canvas.alpha_composite(glow)

    logo_size = 380
    logo = resize_rgba(icon, logo_size)
    canvas.alpha_composite(logo, ((width - logo_size) // 2, 40))

    if FONT_PATH.exists():
        font = ImageFont.truetype(str(FONT_PATH), 86)
    else:
        font = ImageFont.load_default()
    draw.text((width // 2, 535), "DamaLab", fill=(245, 243, 255, 255), font=font, anchor="mm")

    SOCIAL_PREVIEW.parent.mkdir(parents=True, exist_ok=True)
    canvas.convert("RGB").save(SOCIAL_PREVIEW, format="PNG", optimize=True)


def main() -> None:
    if not SOURCE_PNG.exists() or not SOURCE_SVG.exists():
        raise SystemExit(f"missing source artwork: {SOURCE_PNG} / {SOURCE_SVG}")
    with Image.open(SOURCE_PNG) as source:
        icon = source.convert("RGBA")
    if icon.size != (512, 512):
        print(f"note: source icon is {icon.size}, expected 512x512")

    generate_web_icons(icon)
    generate_native_assets(icon)
    generate_android_icons(icon)
    generate_social_preview(icon)
    print("generated DamaLab icon assets")


if __name__ == "__main__":
    main()
