#!/usr/bin/env python3
"""Make docs/img/demo.gif and docs/img/bars.gif (Shift+Tab and the bars of your own): drive the real brash in a pseudo-terminal (keys and mouse), take
the screen as it changes, draw each frame like screenshots.py does, and add a caption and the
mouse pointer.

    pip install pyte fonttools pillow        # and rsvg-convert (librsvg) in the PATH
    cargo build --release && python3 scripts/demo.py [path/to/brash]
"""
import fcntl, io, os, pty, select, shutil, struct, subprocess, termios, time

from PIL import Image, ImageDraw, ImageFont

import screenshots as shots

COLS, ROWS = 90, 18
CAPTION_H = 44
TICK = 0.08                    # seconds between looks at the screen

# selection = 1: brash handles the mouse selection and the middle button, as it does by itself
# in kitty, WezTerm, Alacritty, foot, Ghostty and Windows Terminal
CONF = "[system]\nselection = 1\n" + shots.ICONS + 'theme = "tokyo-night"\n'

# something to run that prints enough to scroll
TESTS = """#!/bin/sh
for i in $(seq 1 48); do
    printf 'test parser::case_%02d ... \\033[32mok\\033[0m\\n' "$i"
    sleep 0.03
done
"""

# The example of "bars of your own" in README.md and GUIDE.md: if you change it, change both.
BARS = r"""[style]
theme       = "tokyo-night"
mode        = "work"                    # the bar brash starts with
cycle       = "work, system, focus"     # what Shift+Tab goes through
bar_command = "❯ "                      # every bar has it, unless it says otherwise

[bar.work]                              # full mode, the default
bar_above_left  = " \N   \w"
bar_above_right = " \g \b \S \C \U"
bar_under_left  = " \L"
bar_under_right = " \R   \A"

[bar.system]
mode            = "simple"
bar_above_left  = " \h   \u"
bar_above_right = " \P   \F   \k"

[bar.focus]
mode              = "empty"
bar_command       = " \W ❯ "
bar_command_right = " \g"
"""

frames = []                    # [svg, caption, pointer, seconds]


class Session:
    def __init__(self, conf):
        self.home, proj = shots.make_home(conf)
        path = os.path.join(proj, "test.sh")
        open(path, "w").write(TESTS)
        os.chmod(path, 0o755)
        env = {**os.environ, "HOME": self.home, "TERM": "xterm-256color", "COLORTERM": "truecolor",
               "PS1": "", "LC_ALL": "C.UTF-8"}
        env.pop("TMUX", None)
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))
            os.chdir(proj)
            os.execve(shots.BRASH, ["brash"], env)
        self.screen = shots.pyte.Screen(COLS, ROWS)
        self.stream = shots.pyte.ByteStream(self.screen)
        self.caption = ""
        self.pointer = None    # (column, row), in cells
        self.recording = False
        self.pump(2.5)
        self.recording = True

    def pump(self, seconds):
        end = time.time() + seconds
        while True:
            tick = time.time() + TICK
            while time.time() < tick:
                if select.select([self.fd], [], [], max(0, tick - time.time()))[0]:
                    data = os.read(self.fd, 65536)
                    if b"\x1b[6n" in data:
                        os.write(self.fd, b"\x1b[%d;1R" % ROWS)
                    self.stream.feed(data)
            if self.recording:
                self.frame(TICK)
            if time.time() >= end:
                return

    def frame(self, seconds):
        svg = shots.to_svg(self.screen, shots.DARK, ROWS)
        last = frames[-1] if frames else None
        if last and last[1:3] == [self.caption, self.pointer] and body(last[0]) == body(svg):
            last[3] += seconds
        else:
            frames.append([svg, self.caption, self.pointer, seconds])

    def send(self, data, wait):
        os.write(self.fd, data)
        self.pump(wait)

    def type(self, text, wait=0.4):
        for ch in text:
            self.send(ch.encode(), TICK)
        self.pump(wait)

    def run(self, text, wait=1.2):
        self.type(text)
        self.send(b"\r", wait)

    def find(self, text):
        """The cell of the last place where text is on the screen."""
        for row in range(ROWS - 1, -1, -1):
            col = self.screen.display[row].find(text)
            if col >= 0:
                return col, row
        raise SystemExit(f"{text!r} is not on the screen:\n" + "\n".join(self.screen.display))

    def move(self, to, steps=9):
        x0, y0 = self.pointer or (COLS // 2, ROWS // 2)
        for i in range(1, steps + 1):
            t = i / steps
            t = t * t * (3 - 2 * t)
            self.pointer = (x0 + (to[0] - x0) * t, y0 + (to[1] - y0) * t)
            self.pump(TICK)

    def mouse(self, button, wait):
        col, row = int(self.pointer[0]) + 1, int(self.pointer[1]) + 1
        data = b"\x1b[<%d;%d;%dM" % (button, col, row)
        if button < 64:        # a button is also released; the wheel is not
            data += b"\x1b[<%d;%d;%dm" % (button, col, row)
        self.send(data, wait)

    def close(self):
        os.kill(self.pid, 9)
        os.waitpid(self.pid, 0)
        shutil.rmtree(self.home, ignore_errors=True)


def body(svg):
    # the <defs> grow as new characters appear: compare only what is drawn
    return svg.split("</defs>", 1)[1]


def record():
    s = Session(CONF)
    s.caption = "Your usual shell, with a command bar that stays at the bottom"
    s.pump(1.8)
    s.run("ls", 1.2)
    s.run("./test.sh", 2.8)

    s.caption = "The mouse wheel scrolls only the output: the bar does not move"
    s.move((45, 5))
    for _ in range(8):
        s.mouse(64, 0.16)
    s.pump(1.0)
    for _ in range(8):
        s.mouse(65, 0.12)
    s.pump(0.6)

    s.caption = "Click the git branch to copy it..."
    col, row = s.find("main")
    s.move((col + 1.5, row + 0.2))
    s.pump(0.3)
    s.mouse(0, 1.6)

    s.caption = "...and paste it with the middle button"
    s.move((30, ROWS - 3))
    s.type("git switch ")
    s.mouse(1, 0.9)
    s.pointer = None
    s.send(b"\r", 1.8)

    s.caption = "sudo stands out before you press Enter"
    s.type("sudo systemctl restart nginx", 1.6)
    s.send(b"\x15", 0.5)       # Ctrl-U
    s.close()

    for theme in ("dracula", "nord", "gruvbox-dark", "synthwave-84"):
        s = Session(shots.ICONS + f'theme = "{theme}"\n')
        # not recorded: only the finished screen of each theme is shown
        s.recording = False
        s.run("ls", 0.8)
        s.type("git status", 0.2)
        s.caption = f'34 built-in themes: theme = "{theme}"'
        s.frame(1.3)
        s.close()


SHIFT_TAB = b"\x1b[Z"


def record_bars():
    s = Session(shots.ICONS + 'theme = "synthwave-84"\n')
    s.caption = "Four modes, one key: full"
    s.run("./test.sh", 2.2)
    s.type("git status", 1.2)
    for mode in ("simple", "minimal", "empty", "full"):
        s.caption = f"Shift+Tab: {mode} (what you typed stays)"
        s.send(SHIFT_TAB, 1.5)
    s.close()

    s = Session(BARS.replace("[style]\n", "[style]\nshow_banner = 0\n"))
    s.caption = "Or bars of your own: [bar.work], for the repository"
    s.run("./test.sh", 2.2)
    s.type("git sta", 2.0)
    for caption in ("Shift+Tab: [bar.system], for the machine", "Shift+Tab: [bar.focus], nothing in the way",
                    "Shift+Tab: back to [bar.work]"):
        s.caption = caption
        s.send(SHIFT_TAB, 2.2)
    s.close()


def draw(svg, caption, pointer, font):
    if pointer:
        x = shots.PAD + pointer[0] * shots.CHAR_W
        y = shots.PAD + pointer[1] * shots.LINE_H
        arrow = (f'<path transform="translate({x:.1f} {y:.1f})" d="M0 0V19L4.5 15L8 22L11.5 20.5L8 13.5H14Z" '
                 'fill="#ffffff" stroke="#000000" stroke-width="1.3"/>')
        svg = svg.replace("</svg>", arrow + "</svg>")
    png = subprocess.run(["rsvg-convert", "--background-color", "#0f1017"], input=svg.encode(),
                         capture_output=True, check=True).stdout
    term = Image.open(io.BytesIO(png)).convert("RGB")
    image = Image.new("RGB", (term.width, term.height + CAPTION_H), "#0f1017")
    image.paste(term, (0, 0))
    ImageDraw.Draw(image).text((image.width / 2, term.height + CAPTION_H / 2), caption,
                               font=font, fill="#e6e9f5", anchor="mm")
    return image


def make(name, record_it):
    out = os.path.join(shots.OUT, name)
    frames.clear()
    record_it()
    font = ImageFont.truetype(os.path.join(shots.FONT_DIR, "JetBrainsMono-Bold.ttf"), 15)
    images = [draw(svg, caption, pointer, font) for svg, caption, pointer, _ in frames]
    # one palette for all the frames, taken from a sheet of some of them: no flicker
    some = images[::max(1, len(images) // 24)] + images[-4:]
    sheet = Image.new("RGB", (some[0].width, some[0].height * len(some)))
    for i, image in enumerate(some):
        sheet.paste(image, (0, i * image.height))
    palette = sheet.quantize(colors=255, method=Image.Quantize.MEDIANCUT)
    images = [i.quantize(palette=palette, dither=Image.Dither.NONE) for i in images]
    durations = [max(20, round(f[3] * 100) * 10) for f in frames]
    images[0].save(out, save_all=True, append_images=images[1:], duration=durations, loop=0, optimize=True)
    print(f"wrote {out}: {len(images)} frames, {sum(durations) / 1000:.1f} s, {os.path.getsize(out) // 1024} KiB")


if __name__ == "__main__":
    make("demo.gif", record)
    make("bars.gif", record_bars)
