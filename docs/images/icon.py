"""Draws the icon of CountLet in every size it is needed: `python docs/images/icon.py`. Needs Pillow."""
import math
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).parents[2]
ASSETS = ROOT / "crates/countlet/assets"
DARK, LIGHT, TRACK, GREEN = "#262a33", "#dfe3ea", "#bcc4d0", "#10b981"


def ring(size):
    """Radius and line of the ring, of a picture of 256. A small one needs a thicker line to be seen."""
    return (96, 40) if size <= 24 else (98, 34) if size <= 32 else (101, 26)


def draw(size):
    """Drawn eight times too large and made smaller, so that every size has smooth edges."""
    radius, line = ring(size)
    big = size * 8
    k = big / 256
    picture = Image.new("RGB", (big, big), DARK)
    d = ImageDraw.Draw(picture)
    # The light corner, round at its inner end.
    d.rounded_rectangle((128 * k, -60 * k, 400 * k, 184 * k), 44 * k, fill=LIGHT)
    d.rectangle((172 * k, 0, big, 184 * k), fill=LIGHT)
    outer, inner = radius + line / 2, radius - line / 2
    box = ((128 - outer) * k, (128 - outer) * k, (128 + outer) * k, (128 + outer) * k)
    end = 35.5
    d.arc(box, -90, end, fill=TRACK, width=round((outer - inner) * k))
    d.arc(box, end, 270, fill=GREEN, width=round((outer - inner) * k))
    for at in (end, 270):
        x, y = (128 + radius * f(math.radians(at)) for f in (math.cos, math.sin))
        r = line / 2
        d.ellipse(((x - r) * k, (y - r) * k, (x + r) * k, (y + r) * k), fill=GREEN)
    shape = Image.new("L", (big, big), 0)
    ImageDraw.Draw(shape).rounded_rectangle((0, 0, big - 1, big - 1), 52 * k, fill=255)
    picture.putalpha(shape)
    return picture.resize((size, size), Image.LANCZOS)


if __name__ == "__main__":
    draw(256).save(ASSETS / "countlet.png", optimize=True)
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    draw(256).save(ASSETS / "countlet.ico", sizes=[(s, s) for s in sizes], append_images=[draw(s) for s in sizes[:-1]])
    for s in (16, 20, 24, 28, 32):
        draw(s).save(ASSETS / f"tray-{s}.png", optimize=True)
    for s in (16, 48, 128):
        draw(s).save(ROOT / f"extension/icon-{s}.png", optimize=True)
