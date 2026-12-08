"""Draws the SplitPass app icon and the two tray icons.

The glyph is Material's call_split_rounded, the same one the title bar uses,
white on a rounded square: blue for the app and for "on", grey for "off".

    python tools/make_icons.py <path to materialicons-regular.otf>

The font ships with Flutter in bin/cache/artifacts/material_fonts/.
Needs Pillow.
"""
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
BIG = 1024
GLYPH = chr(0xF609)  # call_split_rounded
BLUE = ((0x5B, 0x86, 0xF0), (0x2F, 0x56, 0xC4))
GREY = ((0x8A, 0x90, 0x9C), (0x5F, 0x65, 0x70))


def badge(font_path, colors, glyph_scale):
    top, bottom = colors
    gradient = Image.new('RGBA', (BIG, BIG))
    draw = ImageDraw.Draw(gradient)
    for y in range(BIG):
        t = y / (BIG - 1)
        color = tuple(round(top[i] + (bottom[i] - top[i]) * t) for i in range(3))
        draw.line([(0, y), (BIG, y)], fill=color + (255,))
    mask = Image.new('L', (BIG, BIG), 0)
    margin = round(BIG * 0.04)
    ImageDraw.Draw(mask).rounded_rectangle(
        [margin, margin, BIG - margin, BIG - margin],
        radius=round(BIG * 0.23), fill=255)
    image = Image.new('RGBA', (BIG, BIG), (0, 0, 0, 0))
    image.paste(gradient, (0, 0), mask)

    font = ImageFont.truetype(font_path, round(BIG * glyph_scale))
    layer = Image.new('RGBA', (BIG, BIG), (0, 0, 0, 0))
    draw = ImageDraw.Draw(layer)
    left, top_edge, right, bottom_edge = draw.textbbox((0, 0), GLYPH, font=font)
    x = (BIG - (right - left)) / 2 - left
    y = (BIG - (bottom_edge - top_edge)) / 2 - top_edge
    draw.text((x, y), GLYPH, font=font, fill=(255, 255, 255, 255))
    image.alpha_composite(layer)
    return image


def save_ico(image, path, sizes):
    frames = [image.resize((s, s), Image.LANCZOS) for s in sizes]
    frames[-1].save(path, format='ICO', sizes=[(s, s) for s in sizes],
                    append_images=frames[:-1])


def main():
    font_path = sys.argv[1]
    # The app icon is mostly seen large; tray icons are 16 to 24 px, so
    # their glyph is bigger to stay readable.
    save_ico(badge(font_path, BLUE, 0.66),
             ROOT / 'windows/runner/resources/app_icon.ico',
             [16, 20, 24, 32, 40, 48, 64, 128, 256])
    save_ico(badge(font_path, BLUE, 0.8), ROOT / 'assets/tray/tray_on.ico',
             [16, 20, 24, 32, 40, 48])
    save_ico(badge(font_path, GREY, 0.8), ROOT / 'assets/tray/tray_off.ico',
             [16, 20, 24, 32, 40, 48])


if __name__ == '__main__':
    main()
