#!/usr/bin/env python3
"""Make the SVG screenshots of docs/img: run brash in a pseudo-terminal, read the screen with
pyte, and draw it as an SVG. Not part of the build; needs `pip install pyte`.

    cargo build --release && python3 scripts/screenshots.py [path/to/brash]

The user and host names are replaced ("user", "box") so the images show nothing personal.
"""
import fcntl, os, pty, select, shutil, struct, subprocess, sys, tempfile, termios, time
from xml.sax.saxutils import escape

import pyte

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BRASH = os.path.abspath(sys.argv[1]) if len(sys.argv) > 1 else os.path.join(ROOT, "target/release/brash")
OUT = os.path.join(ROOT, "docs/img")

CHAR_W, LINE_H, FONT = 8.4, 18, 14
ANSI = {
    "black": "#1b1d26", "red": "#e06c75", "green": "#98c379", "brown": "#e5c07b", "blue": "#61afef",
    "magenta": "#c678dd", "cyan": "#56b6c2", "white": "#abb2bf",
    "brightblack": "#5c6370", "brightred": "#ff7b86", "brightgreen": "#b5e890", "brightbrown": "#f0d28a",
    "brightblue": "#82c4ff", "brightmagenta": "#e19bf5", "brightcyan": "#7fd6e2", "brightwhite": "#ffffff",
}
DARK = ("#1e2030", "#d5d9e6")
LIGHT = ("#fdf6e3", "#586e75")
SUBST = [("brue", "user"), ("dev", "box")]


def color(name, default):
    if name == "default":
        return default
    if name in ANSI:
        return ANSI[name]
    return "#" + name if len(name) == 6 else default


def to_svg(screen, palette, rows):
    bg, fg = palette
    w = screen.columns * CHAR_W + 24
    h = rows * LINE_H + 24
    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{w:.0f}" height="{h}" viewBox="0 0 {w:.0f} {h}">',
        f'<rect width="100%" height="100%" rx="8" fill="{bg}"/>',
        f'<g font-family="DejaVu Sans Mono, Menlo, Consolas, monospace" font-size="{FONT}" xml:space="preserve">',
    ]
    for y in range(rows):
        line = screen.buffer[y]
        x = 0
        while x < screen.columns:
            c = line[x]
            key = (c.fg, c.bg, c.bold, c.reverse, c.italics)
            end = x
            while end < screen.columns and (line[end].fg, line[end].bg, line[end].bold, line[end].reverse, line[end].italics) == key:
                end += 1
            text = "".join(line[i].data for i in range(x, end))
            f, b = color(c.fg, fg), color(c.bg, None) if c.bg != "default" else None
            if c.reverse:
                f, b = (b or bg), (color(c.fg, fg))
            for old, new in SUBST:
                text = text.replace(old, new)
            px, py = 12 + x * CHAR_W, 12 + y * LINE_H
            if b:
                out.append(f'<rect x="{px:.1f}" y="{py}" width="{(end - x) * CHAR_W:.1f}" height="{LINE_H}" fill="{b}"/>')
            if text.strip():
                weight = ' font-weight="bold"' if c.bold else ""
                style = ' font-style="italic"' if c.italics else ""
                out.append(
                    f'<text x="{px:.1f}" y="{py + 13}" fill="{f}" textLength="{(end - x) * CHAR_W:.1f}" '
                    f'lengthAdjust="spacing"{weight}{style}>{escape(text)}</text>'
                )
            x = end
    out.append("</g></svg>")
    return "\n".join(out)


def make_home(conf):
    home = tempfile.mkdtemp(prefix="brash-shot-")
    cfg = os.path.join(home, ".config/brash")
    os.makedirs(cfg)
    open(os.path.join(cfg, "brash.conf"), "w").write(conf)
    proj = os.path.join(home, "project")
    os.makedirs(os.path.join(proj, "src"))
    for f, t in (("README.md", "# project\n"), ("Cargo.toml", "[package]\n"), ("src/main.rs", "fn main() {}\n")):
        open(os.path.join(proj, f), "w").write(t)
    git = lambda *a: subprocess.run(["git", "-C", proj, *a], check=True, capture_output=True,
                                    env={**os.environ, "GIT_AUTHOR_NAME": "u", "GIT_AUTHOR_EMAIL": "u@x", "GIT_COMMITTER_NAME": "u", "GIT_COMMITTER_EMAIL": "u@x"})
    git("init", "-q", "-b", "main")
    git("add", ".")
    git("commit", "-q", "-m", "init")
    open(os.path.join(proj, "src/main.rs"), "a").write("// changed\n")
    open(os.path.join(proj, "notes.txt"), "w").write("todo\n")
    return home, proj


def shot(name, conf, steps, cols=100, rows=24, palette=DARK, args=()):
    home, proj = make_home(conf)
    pid, fd = pty.fork()
    if pid == 0:
        fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
        os.chdir(proj)
        os.environ.update(HOME=home, TERM="xterm-256color", COLORTERM="truecolor", PS1="", LC_ALL="C.UTF-8")
        os.execv(BRASH, ["brash", *args])
    screen = pyte.Screen(cols, rows)
    stream = pyte.ByteStream(screen)

    def pump(seconds):
        end = time.time() + seconds
        while time.time() < end:
            r, _, _ = select.select([fd], [], [], 0.05)
            if r:
                try:
                    data = os.read(fd, 65536)
                except OSError:
                    return
                if b"\x1b[6n" in data:  # where is the cursor? (the bottom row: the bar anchors there)
                    os.write(fd, b"\x1b[%d;1R" % rows)
                stream.feed(data)

    pump(2.5)
    for data, wait in steps:
        os.write(fd, data)
        pump(wait)
    used = max([i for i in range(rows) if screen.display[i].strip()] + [0]) + 1
    open(os.path.join(OUT, name + ".svg"), "w").write(to_svg(screen, palette, min(rows, used + 1)))
    os.kill(pid, 9)
    shutil.rmtree(home, ignore_errors=True)
    print("wrote", name)


def cmd(text, wait=1.2):
    return (text.encode() + b"\r", wait)


def typed(text, wait=0.5):
    return (text.encode(), wait)


def preview(name, theme, palette=DARK):
    # brash --preview-theme NAME prints and exits: show what it prints
    out = subprocess.run([BRASH, "--preview-theme", theme], capture_output=True, env={**os.environ, "COLORTERM": "truecolor"}).stdout
    screen = pyte.Screen(100, 30)
    pyte.ByteStream(screen).feed(out.replace(b"\n", b"\r\n"))
    used = max([i for i in range(30) if screen.display[i].strip()] + [0]) + 1
    open(os.path.join(OUT, name + ".svg"), "w").write(to_svg(screen, palette, used))
    print("wrote", name)


NO_BANNER = "[style]\nshow_banner = 0\n"

if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    shot("banner", "[style]\nshow_banner = 1\n", [], rows=14)
    shot("full", NO_BANNER, [cmd("ls"), cmd("false"), typed("git sta")], rows=16)
    shot("running", NO_BANNER, [cmd("sleep 5", 1.0)], rows=12)
    for mode, extra in (("simple", ""), ("minimal", ""), ("empty", "")):
        shot("mode-" + mode, NO_BANNER + f'mode = "{mode}"\n', [cmd("ls"), typed("echo hi")], rows=12)
    shot("custom-bar", NO_BANNER + '''bar_command = "❯ "
bar_top_left = "\\u@\\h"
bar_top_right = "\\A"
bar_bottom_left = "\\w"
bar_above_left = ""
bar_above_right = ""
bar_under_left = "history \\!"
bar_under_right = "up \\k"
''', [cmd("echo hello"), typed("ls")], rows=12)
    shot("tokens", NO_BANNER + 'bar_above_left = "\\u@\\h:\\_\\w"\nbar_above_right = "branch:\\g  staged:\\S changed:\\C untracked:\\U  repo:\\N"\nbar_under_left = ""\nbar_under_right = "mem:\\F cpus:\\Q cpu:\\P up:\\k"\n',
         [cmd("ls")], rows=12)
    shot("history-format", NO_BANNER + 'command_history = "\\t \\W\\G \\M \\c"\ncommand_result = "  \\K in \\R"\n',
         [cmd("ls"), cmd("false")], rows=12)
    shot("config-error", "[style]\nshow_banner = 1\nbogus = 1\nlogo_fx = \"spin\"\n", [], rows=20)
    shot("theme-dracula", NO_BANNER + 'theme = "dracula"\n', [cmd("ls"), cmd("false"), typed("git sta")], rows=16)
    shot("theme-solarized-light", NO_BANNER + 'theme = "solarized-light"\n', [cmd("ls"), cmd("false"), typed("git sta")], rows=16, palette=LIGHT)
    shot("preview", NO_BANNER + "command_preview = 1\n", [cmd("ls"), typed("cat R")], rows=12)
    shot("completion", NO_BANNER, [typed("ca", 0.3), (b"\t", 0.6)], rows=12)
    preview("preview-theme", "nord")
