#!/usr/bin/env python3
"""Screen recorder for the ORION tutorial videos (a real recording of the real app).

Needs on the machine: Xvfb, xdotool, ffmpeg, Pillow, the fonts-dejavu-core package, and the
`orion` binary. See README.md in this folder for the environment (virtual display, software
Vulkan, file-dialog portal).

How a video is made
  * `Recorder.start()` records the whole virtual display (1600x900) with ffmpeg.
  * A script calls `step("caption")` before each thing it does, then drives the app with
    xdotool (`click`, `type_text`, `key`, `drag`) and waits. `with fast(3):` marks a waiting
    period that is sped up 3x and badged "SPED UP 3x".
  * `Recorder.finish()` cuts the recording into one piece per step, puts the caption in a bar
    below the app (so a caption never covers the app), adds a title card and an end card, and
    writes the MP4. Every card and caption is wrapped by measuring the text, and the build
    stops if a line would be wider than the frame.
"""
import contextlib, json, os, pathlib, subprocess, sys, textwrap, time

from PIL import Image, ImageDraw, ImageFont

W, H_APP, BAR = 1600, 900, 80
H = H_APP + BAR
FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
FONT_BOLD = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"
BG = (17, 20, 28)
FPS_OUT = 15
MIN_STEP_S = 2.2  # a caption stays on screen at least this long (real time)


def wrap_to_width(text, font, max_px):
    """Wraps `text` into lines no wider than max_px (measured), keeping explicit newlines."""
    lines = []
    for para in text.split("\n"):
        if not para.strip():
            lines.append("")
            continue
        cur = ""
        for word in para.split():
            trial = (cur + " " + word).strip()
            if font.getlength(trial) <= max_px:
                cur = trial
            else:
                lines.append(cur)
                cur = word
        lines.append(cur)
    for ln in lines:
        assert font.getlength(ln) <= max_px, f"line too wide: {ln!r}"
    return lines


def sh(cmd, **kw):
    return subprocess.run(cmd, shell=isinstance(cmd, str), check=True, **kw)


class Recorder:
    def __init__(self, workdir, display=":99"):
        self.dir = pathlib.Path(workdir)
        self.dir.mkdir(parents=True, exist_ok=True)
        self.display = display
        self.env = dict(os.environ, DISPLAY=display)
        self.raw = self.dir / "raw.mkv"
        self.ff = None
        self.t0 = None
        self.segments = []  # dict(start, end, caption, speed)
        self._cur = None
        self._caption = ""
        self._speed = 1

    # ---------------------------------------------------------------- recording
    def start(self):
        self.t0 = time.time()
        self.ff = subprocess.Popen(
            ["ffmpeg", "-v", "error", "-y", "-f", "x11grab", "-framerate", "10", "-draw_mouse", "1",
             "-video_size", f"{W}x{H_APP}", "-i", self.display, "-c:v", "libx264", "-preset", "ultrafast",
             "-crf", "16", "-pix_fmt", "yuv420p", str(self.raw)],
            env=self.env, stdin=subprocess.PIPE)
        time.sleep(0.8)

    def now(self):
        return time.time() - self.t0

    def _close(self):
        if self._cur is not None:
            self._cur["end"] = self.now()
            dur = (self._cur["end"] - self._cur["start"]) / self._cur["speed"]
            if dur > 0.05:
                self.segments.append(self._cur)
            self._cur = None

    def _open(self):
        self._cur = {"start": self.now(), "caption": self._caption, "speed": self._speed}

    def step(self, caption):
        """A new caption: everything until the next step() is shown under it."""
        self._ensure_min()
        self._close()
        self._caption, self._speed = caption, 1
        self._open()

    def _ensure_min(self):
        if self._cur is not None and self._cur["speed"] == 1:
            spent = self.now() - self._cur["start"]
            if spent < MIN_STEP_S:
                time.sleep(MIN_STEP_S - spent)

    @contextlib.contextmanager
    def fast(self, speed=3):
        """A waiting period shown sped up (badged)."""
        self._ensure_min()
        self._close()
        self._speed = speed
        self._open()
        try:
            yield
        finally:
            self._close()
            self._speed = 1
            self._open()

    def stop(self):
        self._ensure_min()
        self._close()
        if self.ff:
            self.ff.communicate(b"q")
            self.ff = None

    # ---------------------------------------------------------------- xdotool
    def xdo(self, *args):
        return subprocess.run(["xdotool", *map(str, args)], env=self.env, check=True,
                              capture_output=True, text=True).stdout

    def focus(self, wid):
        self.xdo("windowfocus", wid)

    def focus_dialog(self):
        """Gives the keyboard to the newest window that is not the app window (a file dialog).
        There is no window manager in the virtual display, so focus has to be set by hand."""
        found = None
        for w in self.xdo("search", "--onlyvisible", "--name", "").split():
            geo = self.xdo("getwindowgeometry", w)
            size = geo.split("Geometry:")[1].strip()
            if size not in (f"{W}x{H_APP}",) and not size.startswith("1x1"):
                found = w
        if found:
            self.focus(found)
        return found

    def move(self, x, y, pause=0.35):
        self.xdo("mousemove", x, y)
        time.sleep(pause)

    def click(self, x, y, pause=0.6, button=1):
        self.move(x, y)
        self.xdo("click", button)
        time.sleep(pause)

    def double_click(self, x, y, pause=0.6):
        self.move(x, y)
        self.xdo("click", "--repeat", 2, "--delay", 90, 1)
        time.sleep(pause)

    def drag(self, x0, y0, x1, y1, pause=0.8):
        self.move(x0, y0)
        self.xdo("mousedown", 1)
        for i in range(1, 11):
            self.xdo("mousemove", x0 + (x1 - x0) * i // 10, y0 + (y1 - y0) * i // 10)
            time.sleep(0.05)
        self.xdo("mouseup", 1)
        time.sleep(pause)

    def type_text(self, text, pause=0.5):
        self.xdo("type", "--delay", 55, "--", text)
        time.sleep(pause)

    def key(self, keys, pause=0.5):
        self.xdo("key", keys)
        time.sleep(pause)

    def select_all_and_type(self, text, pause=0.5):
        self.key("ctrl+a", 0.15)
        self.type_text(text, pause)

    def scroll(self, x, y, clicks, pause=2.0):
        """Mouse-wheel scroll down over (x, y); each click is about 80 px."""
        self.xdo("mousemove", x, y)
        for _ in range(clicks):
            self.xdo("click", 5)
            time.sleep(0.05)
        time.sleep(pause)

    def scroll_up(self, x, y, clicks, pause=2.0):
        """Mouse-wheel scroll up over (x, y)."""
        self.xdo("mousemove", x, y)
        for _ in range(clicks):
            self.xdo("click", 4)
            time.sleep(0.05)
        time.sleep(pause)

    def wait_log(self, logfile, pattern, timeout, since=0):
        """Waits until `pattern` appears in the app log after byte offset `since`. Returns the offset."""
        end = time.time() + timeout
        while time.time() < end:
            text = pathlib.Path(logfile).read_text(errors="replace")
            if pattern in text[since:]:
                return len(text)
            time.sleep(0.5)
        raise TimeoutError(f"{pattern!r} not in {logfile} after {timeout}s")

    def find(self, template, region=(0, 50, 190, 870), max_mean_diff=12):
        """Centre (x, y) of `template` (a PNG crop of a button) on the screen inside `region`, or
        None. Compares pixels, so it needs the same theme and scale as the crop."""
        import numpy as np
        shot = np.asarray(Image.open(self.shot("_find")).convert("RGB"), dtype=np.int16)
        tpl = np.asarray(Image.open(template).convert("RGB"), dtype=np.int16)
        th, tw = tpl.shape[:2]
        x0, y0, x1, y1 = region
        view = shot[y0:y1, x0:x1]
        best, at = 1e9, None
        for dy in range(view.shape[0] - th):
            strip = view[dy:dy + th]
            for dx in range(0, view.shape[1] - tw):
                d = np.abs(strip[:, dx:dx + tw] - tpl).mean()
                if d < best:
                    best, at = d, (dx, dy)
        if at is None or best > max_mean_diff:
            return None
        return (x0 + at[0] + tw // 2, y0 + at[1] + th // 2)

    def click_template(self, template, region=(0, 50, 190, 870), scroll_at=(20, 500), tries=14):
        """Scrolls to the top, then down three wheel clicks at a time until the button in
        `template` is on screen, and clicks it."""
        self.scroll_up(*scroll_at, 30, pause=1.5)
        for _ in range(tries):
            p = self.find(template, region)
            if p:
                self.click(*p, pause=1.5)
                return p
            self.scroll(*scroll_at, 3, pause=1.2)
        raise AssertionError(f"button {template} not found on screen")

    def outline_rect(self, region, threshold=110, min_h=300, min_v=30):
        """The rectangle (x0, y0, x1, y1) drawn by long bright horizontal and vertical lines inside
        `region` of the screen: the outline of the face-selection view, wherever the page has
        scrolled to. Text is ignored because it never makes a line that long."""
        p = self.shot("_outline")
        img = Image.open(p).convert("RGB").crop(region)
        w, h = img.size
        px = img.load()
        bright = lambda x, y: min(px[x, y]) >= threshold
        rows = [y for y in range(h) if sum(bright(x, y) for x in range(w)) >= min_h]
        cols = [x for x in range(w) if sum(bright(x, y) for y in range(h)) >= min_v]
        assert rows and cols, "no outline found in " + str(region)
        return (region[0] + min(cols), region[1] + min(rows), region[0] + max(cols), region[1] + max(rows))

    def shot(self, name):
        p = self.dir / f"{name}.png"
        sh(["ffmpeg", "-v", "error", "-y", "-f", "x11grab", "-video_size", f"{W}x{H_APP}", "-i",
            self.display, "-frames:v", "1", str(p)], env=self.env)
        return p

    # ---------------------------------------------------------------- cards and build
    def card(self, name, title, body):
        """A full-frame text card, PNG. Wrapped by measuring; the build stops if it cannot fit."""
        img = Image.new("RGB", (W, H), BG)
        d = ImageDraw.Draw(img)
        ft, fb = ImageFont.truetype(FONT_BOLD, 46), ImageFont.truetype(FONT, 28)
        tl = wrap_to_width(title, ft, W - 240)
        bl = wrap_to_width(body, fb, W - 240)
        total = len(tl) * 62 + 30 + len(bl) * 42
        assert total < H - 120, f"card {name} too tall ({total}px)"
        y = (H - total) // 2
        for ln in tl:
            d.text((120, y), ln, font=ft, fill=(255, 255, 255))
            y += 62
        y += 30
        for ln in bl:
            d.text((120, y), ln, font=fb, fill=(190, 200, 215))
            y += 42
        p = self.dir / f"card-{name}.png"
        img.save(p)
        return p

    def build(self, out, title_card, end_card, card_seconds=(6, 9)):
        d = self.dir
        fcap = ImageFont.truetype(FONT, 26)
        fbadge = ImageFont.truetype(FONT_BOLD, 26)
        parts, n = [], 0
        filt = []
        inputs = ["-i", str(self.raw)]
        # title card
        inputs += ["-loop", "1", "-t", str(card_seconds[0]), "-framerate", str(FPS_OUT), "-i", str(title_card)]
        filt.append(f"[1:v]fps={FPS_OUT},format=yuv420p,setsar=1[c0]")
        labels = ["[c0]"]
        for i, seg in enumerate(self.segments):
            # a sped-up segment also carries the badge at the right, so its caption is narrower
            lines = wrap_to_width(seg["caption"], fcap, W - (480 if seg["speed"] != 1 else 160))
            assert len(lines) <= 2, f"caption needs {len(lines)} lines: {seg['caption']!r}"
            capfile = d / f"cap{i}.txt"
            capfile.write_text("\n".join(lines))
            a, b, sp = seg["start"], seg["end"], seg["speed"]
            chain = (f"[0:v]trim=start={a:.3f}:end={b:.3f},setpts=(PTS-STARTPTS)/{sp},fps={FPS_OUT},"
                     f"pad={W}:{H}:0:0:color=0x{BG[0]:02x}{BG[1]:02x}{BG[2]:02x},"
                     f"drawtext=fontfile={FONT}:textfile={capfile}:expansion=none:fontcolor=white:fontsize=26:"
                     f"line_spacing=8:x=(w-text_w)/2:y={H_APP}+({BAR}-text_h)/2")
            if sp != 1:
                chain += (f",drawtext=fontfile={FONT_BOLD}:text='SPED UP {sp}x':fontcolor=0xffd24a:"
                          f"fontsize=26:x=w-text_w-24:y={H_APP}+({BAR}-text_h)/2")
            chain += f",format=yuv420p,setsar=1[s{i}]"
            filt.append(chain)
            labels.append(f"[s{i}]")
        k = inputs.count("-i")
        inputs += ["-loop", "1", "-t", str(card_seconds[1]), "-framerate", str(FPS_OUT), "-i", str(end_card)]
        filt.append(f"[{k}:v]fps={FPS_OUT},format=yuv420p,setsar=1[c1]")
        labels.append("[c1]")
        filt.append("".join(labels) + f"concat=n={len(labels)}:v=1:a=0[v]")
        fg = d / "filter.txt"
        fg.write_text(";\n".join(filt))
        sh(["ffmpeg", "-v", "error", "-y", *inputs, "-filter_complex_script", str(fg), "-map", "[v]",
            "-c:v", "libx264", "-preset", "medium", "-crf", "23", "-pix_fmt", "yuv420p",
            "-movflags", "+faststart", str(out)])
        (d / "segments.json").write_text(json.dumps(self.segments, indent=1))
        return out


def sheet(video, out_png, every=5, cols=4, rows=5, scale=640, start=0):
    """A contact sheet of stills, for checking a finished video by eye."""
    sh(["ffmpeg", "-v", "error", "-y", "-ss", str(start), "-i", str(video), "-vf",
        f"fps=1/{every},scale={scale}:-1,tile={cols}x{rows}", "-frames:v", "1", str(out_png)])


if __name__ == "__main__":
    sys.exit("import this module from a video script")
