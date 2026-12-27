"""Makes the pictures in this folder from the real interface. Needs Python with Pillow.

    cargo test -p countlet pictures -- --ignored
    cargo test -p countlet gallery -- --ignored
    python docs/images/make.py
    python docs/images/film.py

The first two draw every page into target/pictures without opening a window. All data in them is made up.
The last one makes what moves.
"""

import re
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = Path(__file__).parent
ROOT = HERE.parent.parent
FROM = ROOT / "target" / "pictures"
INK, SOFT, GREEN = "#f4f6fa", "#a9b1bf", "#17b981"


def convert():
    """The tests write plain pixels, because the app itself needs no picture library."""
    for f in FROM.glob("*.ppm"):
        Image.open(f).save(f.with_suffix(".png"))
        f.unlink()
    for f in FROM.glob("widget-*.rgba"):
        name, w, h = re.match(r"(.+)\.(\d+)x(\d+)\.rgba$", f.name).groups()
        Image.frombytes("RGBA", (int(w), int(h)), f.read_bytes(), "raw", "RGBa").save(FROM / f"{name}.png")
        f.unlink()


def font(size, strong=False):
    return ImageFont.truetype("C:/Windows/Fonts/" + ("seguisb.ttf" if strong else "segoeui.ttf"), size)


def paper(w, h):
    """A dark ground with a soft green light in one corner."""
    base = Image.new("RGB", (w, h), "#12151b")
    light = Image.new("L", (w // 8, h // 8), 0)
    ImageDraw.Draw(light).ellipse((-w // 24, -h // 12, w // 14, h // 11), fill=95)
    light = light.filter(ImageFilter.GaussianBlur(w // 34)).resize((w, h), Image.BICUBIC)
    base.paste(Image.new("RGB", (w, h), "#1d7a5c"), (0, 0), light)
    return base


def window(ground, name, x, y, width, corner=14):
    """A window with rounded corners and a shadow. Gives its lower edge."""
    im = Image.open(FROM / f"{name}.png").convert("RGB")
    height = round(im.height * width / im.width)
    im = im.resize((width, height), Image.LANCZOS)
    mask = Image.new("L", (width * 4, height * 4), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, width * 4 - 1, height * 4 - 1), corner * 4, fill=255)
    mask = mask.resize((width, height), Image.LANCZOS)
    shade = Image.new("L", ground.size, 0)
    ImageDraw.Draw(shade).rounded_rectangle((x, y + 14, x + width, y + height + 14), corner, fill=150)
    ground.paste(Image.new("RGB", ground.size, "black"), (0, 0), shade.filter(ImageFilter.GaussianBlur(24)))
    ground.paste(im, (x, y), mask)
    ImageDraw.Draw(ground).rounded_rectangle((x, y, x + width - 1, y + height - 1), corner, outline="#3a404d")
    return y + height


def widget(ground, name, x, y, scale=1.0):
    im = Image.open(FROM / f"widget-{name}.png")
    box = im.point(lambda v: 255 if v > 8 else 0).getchannel("A").getbbox()
    im = im.crop(box)
    im = im.resize((round(im.width * scale), round(im.height * scale)), Image.LANCZOS)
    ground.paste(im, (x, y), im)
    return x + im.width


def write(ground, x, y, text, size, ink=INK, strong=False):
    ImageDraw.Draw(ground).text((x, y), text, font=font(size, strong), fill=ink)


def heading(ground, title, text):
    write(ground, 70, 52, title, 46, strong=True)
    write(ground, 70, 118, text, 24, SOFT)


def hero():
    g = paper(1600, 900)
    icon = Image.open(ROOT / "crates/countlet/assets/countlet.png").convert("RGBA").resize((104, 104), Image.LANCZOS)
    g.paste(icon, (90, 176), icon)
    write(g, 90, 300, "CountLet", 92, strong=True)
    write(g, 94, 424, "A small timer that stays in view,", 34)
    write(g, 94, 468, "and an honest look at your screen time.", 34)
    write(g, 94, 538, "Windows 11  ·  No account  ·  Works offline", 23, SOFT)
    widget(g, "disc-dark", widget(g, "pill-dark", 90, 612, 1.25) + 34, 612, 1.25)
    window(g, "use-panel-dark", 1010, 60, 456)
    return g


def pair(title, text, left, right):
    g = paper(1600, 860)
    heading(g, title, text)
    window(g, left, 70, 200, 715)
    window(g, right, 815, 200, 715)
    return g


def pause():
    g = paper(1600, 760)
    heading(g, "Pause screen", "Covers an app or website at its limit. You decide what happens next.")
    window(g, "cover-large-dark", 70, 200, 715)
    window(g, "cover-large-light", 815, 200, 715)
    return g


def rest(height=760):
    g = paper(1600, height)
    heading(g, "Time for a break", "Covers every screen and pauses what plays. You can always skip it.")
    window(g, "card-break-dark", 70, 200, 420)
    window(g, "rest", 530, 200, 960)
    return g


def shapes(height=420):
    g = paper(1600, height)
    heading(g, "Pill or disc", "Shows the time or a ring. Moves out of the way when you need the space.")
    x = 80
    for name in ["pill-dark", "disc-dark", "pill-light", "disc-light", "pill-paused-dark", "disc-paused-dark"]:
        x = widget(g, name, x, 238, 1.12) + 38
    return g


def button():
    """Drawn, because GitHub leaves out the style of a link."""
    text = font(38, True)
    g = Image.new("RGBA", (620, 116))
    d = ImageDraw.Draw(g)
    d.rounded_rectangle((0, 0, 619, 115), 26, fill="#0c8f63")
    d.line((66, 34, 66, 68), fill="white", width=6)
    d.line((50, 54, 66, 70, 82, 54), fill="white", width=6, joint="curve")
    d.line((46, 84, 86, 84), fill="white", width=6)
    d.text((116, 57), "Download for Windows 11", font=text, fill="white", anchor="lm")
    return g


def around(height=760):
    g = paper(1600, height)
    heading(g, "A right click opens everything", "One row for all of CountLet, one for the app or website in front. Messages wait beside it.")
    # TickLet lies in the upper right corner of the panel.
    for name, look, x in [("app", "dark", 90), ("site", "light", 920)]:
        window(g, f"around-{name}-{look}", x, 210, 590, 56)
        widget(g, f"pill-snapped-{look}", x + 380, 226, 1.05)
    return g


def rings():
    """Every design of the ring while its time runs out. The test `pictures_of_growing` draws them."""
    size, moments = 436 * 200 * 4, 5
    # The third moment is on a light ground.
    dark = [0, 1, 3, 4]
    data = (FROM / "rings.436x200.frames").read_bytes()
    pictures = []
    for moment in dark:
        g = paper(1200, 470)
        for i, name in enumerate(DESIGNS):
            at = (i * moments + moment) * size
            ring = Image.frombytes("RGBA", (436, 200), data[at:at + size], "raw", "RGBa").crop((290, 0, 436, 200))
            x, y = 50 + i % 5 * 226, 14 + i // 5 * 222
            g.paste(ring, (x + 30, y), ring)
            ImageDraw.Draw(g).text((x + 85, y + 186), name, font=font(21), fill=SOFT, anchor="mm")
        pictures.append(g)
    few = Image.new("RGB", (1200, 470 * 4))
    for i, g in enumerate(pictures):
        few.paste(g, (0, i * 470))
    colors = few.quantize(200)
    pictures = [g.quantize(palette=colors, dither=Image.Dither.NONE) for g in pictures]
    pictures[0].save(HERE / "rings.gif", save_all=True, append_images=pictures[1:], duration=1100, loop=0)


DESIGNS = ["Default", "Comet", "Ticks", "Water", "Orbit", "Seconds", "Aurora", "Slice", "Ripple", "Rainbow"]
PAGES = {
    "hero": hero,
    "download": button,
    "widget": shapes,
    "settings": lambda: pair("Set it once", "Timer or stopwatch, your own shortcuts, light and dark.", "use-general-dark", "use-shortcuts-light"),
    "usage": lambda: pair("See where your time went", "By app, and by website if you add the browser extension.", "web-report-dark-apps", "web-report-light-sites"),
    "health": lambda: pair("Breaks, limits and sleep", "Quiet reminders that wait for a good moment.", "health-reminders-dark", "health-sleep-light"),
    "looks": lambda: pair("Make it yours", "Ten rings, colors for each stage, and a background of your own.", "app-ring-designs-dark-dark", "app-colours-light-light"),
    "snapping": lambda: pair("It finds its own place", "Title bar, taskbar, or by hand. Another way for each app if you like.", "use-position-dark", "app-snap-apps-light-light"),
    "pause": pause,
    "alerts": lambda: pair("Every alert in one place", "How it appears, how it sounds, and when it may disturb you.", "app-alerts-dark", "app-alert-light"),
    "focus": lambda: pair("Stay with what matters", "Name a few apps and websites. CountLet tells you when you drift away.", "app-focus-dark", "app-ticklet-light"),
    "break": rest,
    "panel": around,
    "tour": lambda: pair("See how it behaves", "A short tour at the start, and a moving example beside a setting.", "app-tour-start-dark", "demo-limit-1"),
}

if __name__ == "__main__":
    convert()
    for name, draw in PAGES.items():
        draw().save(HERE / f"{name}.png", optimize=True)
        print(name, (HERE / f"{name}.png").stat().st_size // 1024, "KB")
    rings()
