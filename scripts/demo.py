#!/usr/bin/env python3
"""Make the animations of docs/img (demo.gif, bars.gif and one for each feature of the guide): drive the real brash in a pseudo-terminal (keys and mouse), take
the screen as it changes, draw each frame like screenshots.py does, and add a caption and the
mouse pointer.

    pip install pyte fonttools pillow        # and rsvg-convert (librsvg) in the PATH
    cargo build --release && python3 scripts/demo.py [path/to/brash] [name...]

With names (`demo`, `typing`...) only those are made. It also needs bash, git and nano.
"""
import copy, fcntl, io, os, pty, re, select, shutil, struct, subprocess, sys, termios, time

from PIL import Image, ImageDraw, ImageFont

import screenshots as shots

COLS, ROWS = 90, 22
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

SERVERS = """NAME       REGION     CPU   MEMORY  STATUS
api-1      eu-west    12%   1.2G    ok
api-2      eu-west    87%   3.4G    busy
db-1       us-east    45%   15G     ok
cache-1    eu-north   3%    512M    ok
worker-1   us-east    64%   2.1G    ok
"""

frames = []                    # [svg, caption, pointer, seconds]

# what pyte does not do (scrolling, the screen of full-screen programs) or has to be answered
SPECIAL = re.compile(rb"\x1b\[6n|\x1b\[\?1049[hl]|\x1b\[(\d*)([ST])")


class Session:
    def __init__(self, conf, live=False, caption=""):
        """live: record from the start (the entrance of the logo), not only after brash is ready."""
        self.home, proj = shots.make_home(conf)
        self.proj = proj
        path = os.path.join(proj, "test.sh")
        open(path, "w").write(TESTS)
        os.chmod(path, 0o755)
        open(os.path.join(proj, "servers.txt"), "w").write(SERVERS)
        env = {**os.environ, "HOME": self.home, "TERM": "xterm-256color", "COLORTERM": "truecolor",
               "PS1": "", "LC_ALL": "C.UTF-8", "SHELL": "/bin/bash", "EDITOR": "nano",
               "XDG_RUNTIME_DIR": self.home, "XDG_CONFIG_HOME": os.path.join(self.home, ".config")}
        env.pop("TMUX", None)
        env.pop("VISUAL", None)
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))
            os.chdir(proj)
            os.execve(shots.BRASH, ["brash"], env)
        self.screen = shots.pyte.Screen(COLS, ROWS)
        self.stream = shots.pyte.ByteStream(self.screen)
        self.caption = caption
        self.pointer = None    # (column, row), in cells
        self.recording = False
        self.pending = b""
        self.main_screen = None
        self.anchored = False
        self.recording = live
        self.pump(2.5)
        self.recording = True

    def pump(self, seconds):
        end = time.time() + seconds
        while True:
            tick = time.time() + TICK
            while time.time() < tick:
                if select.select([self.fd], [], [], max(0, tick - time.time()))[0]:
                    self.feed(os.read(self.fd, 65536))
            if self.recording:
                self.frame(TICK)
            if time.time() >= end:
                return

    def feed(self, data):
        data = self.pending + data
        # a sequence cut in two waits for the rest
        cut = re.search(rb"\x1b(\[[0-9;?<>]*)?$", data)
        self.pending = data[cut.start():] if cut else b""
        data = data[:cut.start()] if cut else data
        at = 0
        for m in SPECIAL.finditer(data):
            self.stream.feed(data[at:m.start()])
            at = m.end()
            seq, screen = m.group(0), self.screen
            if seq == b"\x1b[6n":
                # the first time, the bottom row: the bar anchors there
                row, col = (screen.cursor.y + 1, screen.cursor.x + 1) if self.anchored else (ROWS, 1)
                self.anchored = True
                os.write(self.fd, b"\x1b[%d;%dR" % (row, col))
            elif seq == b"\x1b[?1049h":
                self.main_screen = (copy.deepcopy(screen.buffer), copy.copy(screen.cursor))
                screen.erase_in_display(2)
                screen.cursor_position()
            elif seq == b"\x1b[?1049l" and self.main_screen:
                screen.buffer, screen.cursor = self.main_screen
                self.main_screen = None
                screen.dirty.update(range(ROWS))
            elif m.group(2):
                x, y = screen.cursor.x, screen.cursor.y
                for _ in range(int(m.group(1) or 1)):
                    if m.group(2) == b"T":
                        screen.cursor_position(1, 1)
                        screen.reverse_index()
                    else:
                        screen.cursor_position(ROWS, 1)
                        screen.index()
                screen.cursor.x, screen.cursor.y = x, y
        self.stream.feed(data[at:])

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

    s.caption = "Colors as you type, and it offers what you may have meant"
    s.run("clear", 0.5)
    s.run("gti status --short", 1.8)
    s.send(RIGHT, 1.0)
    s.send(b"\r", 1.6)

    s.caption = "Unfinished commands go on to the next line"
    s.run("for f in src/*; do", 0.3)
    s.run('  wc -l "$f"', 0.3)
    s.run("done", 1.8)

    s.caption = "Ctrl+Up: every command is a block to copy, fold or share"
    s.send(CTRL_UP, 2.4)
    s.send(UP, 1.6)
    s.send(ESC, 0.5)

    s.caption = "Any output as a table: sort it, filter it, take a cell"
    s.run("cat servers.txt", 1.2)
    s.run("brash-table", 1.4)
    s.send(RIGHT, 0.3)
    s.send(RIGHT, 0.5)
    s.send(b"s", 1.1)
    s.send(b"s", 1.4)
    s.send(b"q", 0.8)

    s.caption = "Alt+O takes a word of the output to your line"
    s.type("ping -c1 ", 0.5)
    s.send(ALT_O, 1.0)
    s.type("db", 0.9)
    s.send(b"\r", 1.4)
    s.send(b"\x15", 0.3)

    s.caption = "And brash-tour shows you around"
    s.run("brash-tour", 2.0)
    s.send(b" ", 4.2)
    s.send(b"q", 0.8)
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


UP, DOWN, RIGHT, ESC = b"\x1b[A", b"\x1b[B", b"\x1b[C", b"\x1b"
CTRL_UP, CTRL_R, ALT_O, ALT_P, ALT_SLASH, ALT_ENTER = b"\x1b[1;5A", b"\x12", b"\x1bo", b"\x1bp", b"\x1b/", b"\x1b\r"
FEATURES = shots.ICONS + 'theme = "tokyo-night"\n'


def record_typing():
    s = Session(FEATURES)
    s.caption = "The command takes a color as you write it: green if it exists..."
    s.type('git log --oneline "$HOME" | head', 1.8)
    s.send(b"\x15", 0.3)
    s.caption = "...and red if it does not"
    s.type("gti status ", 1.5)
    s.send(b"\r", 1.5)
    s.caption = "After a failure it offers what you meant: the right arrow takes it"
    s.pump(0.8)
    s.send(RIGHT, 1.0)
    s.send(b"\r", 1.6)
    s.caption = "Tab completes names, options and subcommands"
    s.run("clear", 0.4)
    s.type("git sh", 0.4)
    s.send(b"\t", 1.4)
    s.send(b"\t", 1.4)
    s.send(ESC, 0.4)
    s.send(b"\x15", 0.4)
    s.caption = "Alt+P: everything brash can do, found by typing"
    s.send(ALT_P, 1.6)
    s.type("table", 1.8)
    s.send(ESC, 1.0)
    s.close()


def record_multiline():
    s = Session(FEATURES)
    s.caption = "Enter on an unfinished command goes on to the next line"
    s.run("for f in src/*.rs README.md; do", 0.6)
    s.run('  echo "$f has $(wc -l < "$f") lines"', 0.6)
    s.run("done", 2.0)
    s.caption = "The history keeps it whole: the arrows move through its lines"
    s.send(UP, 1.2)
    s.send(UP, 0.6)
    s.send(UP, 1.4)
    s.caption = "Alt+Enter adds a line anywhere"
    s.send(b"\x05", 0.5)       # Ctrl-E
    s.send(ALT_ENTER, 0.3)
    s.type('  echo "---"', 1.4)
    s.caption = "Ctrl+X Ctrl+E: edit it in your editor"
    s.send(b"\x18\x05", 2.2)
    s.type("# how long is each file", 0.2)
    s.send(b"\r", 0.8)
    s.send(b"\x18", 0.5)       # leave
    s.send(b"y", 0.5)
    s.send(b"\r", 1.4)
    s.caption = "What you saved is on the line: Enter runs it"
    s.pump(1.8)
    s.close()


def record_blocks():
    s = Session(FEATURES)
    s.recording = False
    s.run("git status --short", 0.8)
    s.run("./test.sh", 2.4)
    s.run("ls src", 0.8)
    s.recording = True
    s.caption = "Ctrl+Up chooses a command and what it printed"
    s.pump(1.0)
    s.send(CTRL_UP, 2.4)
    s.send(UP, 1.8)
    s.caption = "Space folds it into one line"
    s.send(b" ", 2.0)
    s.caption = "c copies the output, y the command, m both as Markdown"
    s.send(b"c", 2.0)
    s.send(ESC, 0.6)
    s.caption = "Alt+/ searches all the output"
    s.send(ALT_SLASH, 0.5)
    s.type("main", 1.4)
    s.send(UP, 1.2)
    s.send(ESC, 0.6)
    s.caption = "Ctrl+R: your history, with where and how each command ran"
    s.send(CTRL_R, 2.0)
    s.type("test", 1.8)
    s.send(b"\r", 1.4)
    s.close()


def record_output():
    s = Session(FEATURES)
    s.run("cat servers.txt", 1.4)
    s.caption = "Alt+O lists the words of the output: take one to your line"
    s.type("ssh ", 0.6)
    s.send(ALT_O, 1.6)
    s.type("work", 1.2)
    s.send(b"\r", 2.0)
    s.send(b"\x15", 0.4)
    s.caption = "brash-table (or t on a block): the output as a table"
    s.run("brash-table", 2.0)
    s.caption = "Arrows move, s sorts by the column"
    s.send(RIGHT, 0.4)
    s.send(RIGHT, 0.8)
    s.send(b"s", 1.4)
    s.send(b"s", 1.8)
    s.caption = "/ filters the rows"
    s.send(b"/", 0.4)
    s.type("us-east", 1.8)
    s.send(b"\r", 0.8)
    s.caption = "Enter takes the cell to your line"
    s.send(b"\x1b[D", 0.4)
    s.send(b"\x1b[D", 1.0)
    s.send(b"\r", 2.4)
    s.close()


def record_actions():
    s = Session(FEATURES)
    s.caption = "brash-diff: what changed since the last run of the same command"
    s.run("ls -1", 0.8)
    s.run("touch release.md", 0.8)
    s.run("ls -1", 1.0)
    s.run("brash-diff", 2.6)
    s.caption = "brash-watch: run it again when your files change"
    s.run("clear", 0.4)
    s.run("brash-watch wc -l notes.txt", 1.8)
    for line in ("buy coffee\n", "ship it\n"):
        with open(os.path.join(s.proj, "notes.txt"), "a") as f:
            f.write(line)
        s.pump(1.8)
    s.send(ESC, 1.0)
    s.caption = "Recipes: keep a command with holes to fill"
    s.run("clear", 0.4)
    s.run("recipe add find find . -name '{{what}}'", 1.2)
    s.run("recipe find", 1.4)
    s.type("*.rs", 1.2)
    s.send(b"\r", 2.0)
    s.caption = "z: jump to a directory you use by a piece of its name"
    s.run("clear", 0.4)
    s.run("cd src", 0.8)
    s.run("cd /tmp", 0.8)
    s.run("z src", 2.4)
    s.close()


def record_jobs():
    s = Session("[system]\npersistent_shell = 1\n" + FEATURES)
    s.caption = "persistent_shell = 1: variables stay from one command to the next"
    s.run("export STAGE=production", 0.8)
    s.run('greet() { echo "deploying to $STAGE"; }', 0.8)
    s.run("greet", 2.0)
    s.caption = "Ctrl+Z stops a program..."
    s.run("sleep 100", 1.4)
    s.send(b"\x1a", 1.8)
    s.caption = "...and bg, fg and jobs work as always"
    s.run("bg", 1.2)
    s.run("jobs", 2.4)
    s.close()


def record_tour():
    s = Session(FEATURES)
    s.caption = "brash-tour: what brash does, one page at a time"
    s.run("brash-tour", 3.0)
    for caption, wait in (("Each page plays a little demonstration", 5.0), ("The arrows move between pages", 4.6),
                          ("", 4.6), ("Enter takes the example of the page to your line", 4.6)):
        s.caption = caption or s.caption
        s.send(b" ", wait)
    s.send(b"\r", 2.2)
    s.close()


def record_effects():
    for fx in ("reveal", "lines", "type"):
        s = Session(shots.ICONS + f'theme = "tokyo-night"\nshow_banner = 1\nlogo_fx = "{fx}"\nlogo_fx_ms = 1100\n',
                    live=True, caption=f'The logo comes in: logo_fx = "{fx}"')
        s.pump(0.6)
        s.close()

    s = Session(shots.ICONS + 'theme = "cyberpunk-2077"\nshow_banner = 0\nerror_glitch = 1\ncd_sweep = 1\n')
    s.caption = "error_glitch: the command that failed glitches on the bar"
    s.run("gti status", 1.4)
    s.run("cat nothing.txt", 1.6)
    s.caption = "cd_sweep: a light runs along the bar when the directory changes"
    s.run("cd src", 1.4)
    s.run("cd ..", 1.6)
    s.close()

    for theme, fx in (("matrix", "matrix"), ("cyberpunk-2077", "hex"), ("tron", "binary")):
        s = Session(shots.ICONS + f'theme = "{theme}"\nshow_banner = 0\nidle_fx = "{fx}"\nidle_after = 5\n')
        s.run("ls", 0.6)
        s.caption = f'idle_fx = "{fx}": the screen when you leave it (theme {theme})'
        s.pump(0.8)
        s.recording = False    # the wait of idle_after, cut out
        s.pump(3.8)
        s.recording = True
        s.pump(5.5)
        s.caption = "Any key ends it; what was written is still there"
        s.send(b" ", 1.4)
        s.close()


ANIMATIONS = {
    "demo": record, "bars": record_bars, "typing": record_typing, "multiline": record_multiline,
    "blocks": record_blocks, "output": record_output, "actions": record_actions, "jobs": record_jobs,
    "tour": record_tour, "effects": record_effects,
}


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
    for name in sys.argv[2:] or ANIMATIONS:
        make(name + ".gif", ANIMATIONS[name])
