"""Makes the moving picture and the walkthrough video. Run make.py first. Needs Python with Pillow, NumPy and PyAV.

    python docs/images/film.py

The widget in them is drawn by the test `pictures_of_the_film`. The times below are the same as there.
"""

import sys
from pathlib import Path

import make as m
from PIL import Image, ImageChops, ImageDraw, ImageFilter

FPS = 25
CUT, END = 11.0, 16.5
SIZE = W, H = 1200, 520
FILM = m.FROM / "film.436x200.frames"
FRAME = 436 * 200 * 4

# The right end of the pill, at half its height: floating, and in the title bar.
FREE, BAR = (990, 372), (930, 162)
# From, until, what is shown, and the keys that do it.
CAPTIONS = [
    (0.0, 2.4, "Always in view", ""),
    (2.4, 6.3, "Drag it into any title bar with room", ""),
    (6.3, 8.0, "Or let it float", ""),
    (8.0, 9.6, "Switch to a small disc", ""),
    (9.6, 11.0, "Pause from any app", "Alt + 1"),
    (11.0, 14.0, "Counts down the last seconds", ""),
    (14.0, 16.5, "And tells you when time is up", ""),
]


def smooth(t, start, stop):
    k = min(1, max(0, (t - start) / (stop - start)))
    return k * k * (3 - 2 * k)


def between(a, b, k):
    return tuple(round(p + (q - p) * k) for p, q in zip(a, b))


def scene():
    """A window without any content of its own, on a plain ground: few colors keep the file small."""
    g = Image.new("RGB", SIZE, "#12151b")
    d = ImageDraw.Draw(g)
    d.rounded_rectangle((60, 130, W - 60, H + 40), 16, fill="#20242d", outline="#363c49")
    d.rounded_rectangle((61, 131, W - 61, 194), 15, fill="#2b303b")
    d.rectangle((61, 176, W - 61, 194), fill="#2b303b")
    d.text((88, 148), "Your window", font=m.font(22), fill="#a9b1bf")
    x, y, ink = W - 200, 162, "#a9b1bf"
    d.line((x, y, x + 16, y), fill=ink, width=2)
    d.rectangle((x + 52, y - 8, x + 68, y + 8), outline=ink, width=2)
    d.line((x + 104, y - 8, x + 120, y + 8), fill=ink, width=2)
    d.line((x + 104, y + 8, x + 120, y - 8), fill=ink, width=2)
    for i, w in enumerate([300, 560, 480, 590, 410, 520]):
        d.rounded_rectangle((100, 232 + i * 46, 100 + w, 246 + i * 46), 7, fill="#4a5160" if i == 0 else "#2f3541")
    return g


def pointer():
    big = Image.new("RGBA", (120, 168))
    ImageDraw.Draw(big).polygon([(8, 8), (8, 128), (38, 102), (58, 150), (80, 140), (60, 94), (100, 94)], "white", "black", 6)
    return big.resize((30, 42), Image.LANCZOS)


def frames():
    ground, hand, caption = scene(), pointer(), {}
    for start, stop, text, keys in CAPTIONS:
        line = Image.new("RGB", (W, 120), "#12151b")
        m.write(line, 60, 34, text, 40, strong=True)
        if keys:
            m.write(line, W - 60 - ImageDraw.Draw(line).textlength(keys, font=m.font(26)), 46, keys, 26, m.GREEN)
        caption[start] = line
    with FILM.open("rb") as film:
        for i in range(int(END * FPS)):
            t = i / FPS
            widget = Image.frombytes("RGBA", (436, 200), film.read(FRAME), "raw", "RGBa")
            g = ground.copy()
            start = max(c for c in caption if c <= t)
            shown = smooth(t, start, start + 0.24) if start else 1
            g.paste(Image.blend(Image.new("RGB", (W, 120), "#12151b"), caption[start], shown), (0, 0))
            place = between(FREE, BAR, smooth(t, 2.5, 3.3) - smooth(t, 6.5, 7.2))
            seen = 1 - smooth(t, CUT - 0.3, CUT) if t < CUT else smooth(t, CUT + 0.4, CUT + 0.7)
            seen *= 1 - smooth(t, END - 0.3, END) if t > CUT else 1
            if seen < 1:
                widget.putalpha(widget.getchannel("A").point(lambda v: round(v * seen)))
            g.paste(widget, (place[0] - 388, place[1] - 84), widget)
            # It comes, drags the pill up, leaves, and later drags it down again.
            near = smooth(t, 1.4, 2.2) - smooth(t, 3.6, 4.2) + smooth(t, 5.6, 6.2) - smooth(t, 7.5, 7.9)
            if near > 0:
                on = (place[0] - 110, place[1] + 4)
                g.paste(hand, between((W - 20, H + 10), on, near), hand)
            yield g


def moving_picture(to):
    """One set of colors for all frames, so that nothing flickers."""
    all_frames = list(frames())
    few = Image.new("RGB", (W, H * 6))
    for i, t in enumerate([0.8, 2.3, 5.0, 8.8, 10.4, 15.2]):
        few.paste(all_frames[int(t * FPS)], (0, i * H))
    colors = few.quantize(128, method=Image.Quantize.MEDIANCUT)
    steps, last = [], None
    for f in all_frames:
        if last is not None and ImageChops.difference(f, last).getbbox() is None:
            steps[-1][1] += 1000 // FPS
        else:
            steps.append([f.quantize(palette=colors, dither=Image.Dither.NONE), 1000 // FPS])
        last = f
    pictures, times = zip(*steps)
    pictures[0].save(to, save_all=True, append_images=pictures[1:], duration=times, loop=0, optimize=False, disposal=1)


# ---- The walkthrough ----

ROOM = 1600, 900


def page(title, text, *names, width=760):
    g = m.paper(*ROOM)
    m.heading(g, title, text)
    n = len(names)
    w = min(width, (1600 - 140 - 30 * (n - 1)) // n)
    x = (1600 - (w * n + 30 * (n - 1))) // 2
    for name in names:
        m.window(g, name, x, 185, w)
        x += w + 30
    return g


def states():
    g = m.paper(*ROOM)
    m.heading(g, "Pill and disc in use", "What you see when you point, hold a key, or time is up.")
    for i, (name, text) in enumerate([
        ("pill-pause", "Pause"), ("pill-restart", "Restart"), ("pill-stop", "Stop"), ("pill-settings", "Settings"),
        ("pill-shape", "Pill or disc"), ("pill-paused", "Paused"), ("pill-snapped", "In a title bar"), ("disc-over", "Time is up"),
    ]):
        x, y = 90 + (i % 4) * 375, 240 + (i // 4) * 300
        m.widget(g, name + "-dark", x, y)
        m.write(g, x, y + (145 if name == "disc-over" else 130), text, 22, m.SOFT)
    return g


PAGES = {
    "01-overview": m.hero,
    "02-pill-and-disc": lambda: m.shapes(900),
    "03-pill-and-disc-in-use": states,
    "04-quick-panel": lambda: page("Quick panel", "One click on the icon next to the clock, or a right click for the menu.", "use-panel-dark", "use-panel-light", "app-menu", width=390),
    "04-right-click": lambda: m.around(900),
    "04-tour": lambda: page("Tour and examples", "At the first start, and beside a setting whenever you like.", "app-tour-start-dark", "demo-limit-1"),
    "05-general": lambda: page("General", "Your day at a glance, and what CountLet does for you.", "use-general-dark", "use-general-light"),
    "05-ticklet": lambda: page("TickLet", "The floating timer and stopwatch, and how it looks.", "use-ticklet-dark", "use-ticklet-light"),
    "06-alerts": lambda: page("Alerts", "Every notification in one place: how it appears and how it sounds.", "app-alerts-dark", "app-alert-light"),
    "07-position": lambda: page("Position", "Title bar, taskbar, or out of the way.", "use-position-dark", "use-position-light"),
    "08-shortcuts-and-clicks": lambda: page("Shortcuts and click actions", "Every one of them can be changed.", "use-shortcuts-dark", "use-clicks-light"),
    "09-usage-tracking": lambda: page("Usage tracking", "Off until you turn it on.", "use-tracking-dark", "use-tracking-light"),
    "10-usage-report": lambda: page("Usage report", "By app, and by website with the extension.", "web-report-dark-apps", "web-report-light-sites"),
    "11-exclusion-rules": lambda: page("Exclusion rules", "What you exclude is never recorded.", "dark-rules", "light-rules-help"),
    "12-ai-access": lambda: page("AI access", "Your own AI app can read your usage if you allow it.", "use-ai-dark", "use-ai-light"),
    "13-reminders": lambda: page("Reminders", "Breaks, regular reminders and time limits.", "health-reminders-dark", "health-reminders-end-light"),
    "13-break": lambda: m.rest(900),
    "13-focus": lambda: page("Target", "Name what you want to use. CountLet tells you when you drift away.", "app-focus-dark", "app-focus-light"),
    "14-pause-screen": lambda: page("Pause screen", "Only the app or website at its limit is covered and made quiet.", "cover-large-dark", "cover-large-light"),
    "15-sleep": lambda: page("Sleep", "A schedule, and an estimate of the last seven nights.", "health-sleep-dark", "health-sleep-end-light"),
    "16-notes-and-cards": lambda: page("Notes and cards", "They wait while something fills the screen.", "card-break-dark", "card-failure-light", "card-crash-dark"),
    "17-help-and-status": lambda: page("Help and feedback", "See whether every component works.", "dark-status", "light-report1"),
}


def video(to, pages):
    import av
    import numpy as np

    out = av.open(str(to), "w", options={"movflags": "faststart"})
    s = out.add_stream("libx264", rate=FPS, options={"crf": "22", "preset": "medium"})
    c = s.codec_context
    c.width, c.height, c.pix_fmt = *ROOM, "yuv420p"
    last = None

    def put(a):
        for p in s.encode(av.VideoFrame.from_ndarray(a.astype(np.uint8), format="rgb24")):
            out.mux(p)

    def fade(a):
        for k in range(1, 11) if last is not None else []:
            k = smooth(k / 11, 0, 1)
            put(last * (1 - k) + a * k)

    def stay(a, seconds):
        for _ in range(int(FPS * seconds)):
            put(a)
        return a

    for name, picture in pages.items():
        a = np.asarray(picture, dtype=np.float32)
        fade(a)
        last = stay(a, 3)
        if name == "01-overview":
            ground = Image.new("RGB", ROOM, "#12151b")
            for i, f in enumerate(frames()):
                ground.paste(f, ((1600 - W) // 2, (900 - H) // 2))
                a = np.asarray(ground, dtype=np.float32)
                if i == 0:
                    fade(a)
                put(a)
                last = a
    for p in s.encode():
        out.mux(p)
    out.close()


def cover(pages):
    """Looks like a video, because GitHub shows only a link to one."""
    g = pages["10-usage-report"].filter(ImageFilter.GaussianBlur(5))
    g = Image.blend(g, Image.new("RGB", g.size, "#0b0d12"), 0.55)
    big = Image.new("RGBA", (800, 800))
    d = ImageDraw.Draw(big)
    d.ellipse((8, 8, 792, 792), fill=m.GREEN)
    d.polygon([(310, 220), (310, 580), (610, 400)], fill="white")
    button = big.resize((170, 170), Image.LANCZOS)
    g.paste(button, (715, 325), button)
    text = "Watch the walkthrough"
    x = (1600 - ImageDraw.Draw(g).textlength(text, font=m.font(40, True))) / 2
    m.write(g, x, 525, text, 40, strong=True)
    return g.resize((1200, 675), Image.LANCZOS)


if __name__ == "__main__":
    only = sys.argv[1:]
    if not only or "gif" in only:
        moving_picture(m.HERE / "demo.gif")
    if not only or "video" in only:
        pages = {name: draw() for name, draw in PAGES.items()}
        cover(pages).save(m.HERE / "walkthrough.png", optimize=True)
        video(m.HERE / "walkthrough.mp4", pages)
    for f in [*m.HERE.glob("demo.gif"), *m.HERE.glob("walkthrough.*")]:
        print(f.name, f.stat().st_size // 1024, "KB")
