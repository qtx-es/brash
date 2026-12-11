#!/usr/bin/env python3
"""Make the screenshots of docs/img: run brash in a pseudo-terminal, read the screen with
pyte, and draw it as an SVG.

The text is drawn with JetBrains Mono, with the icons of the Nerd Fonts, **as vector outlines**,
so the images look the same everywhere, with no font needed by the viewer (GitHub shows SVGs
as pictures, without the fonts of the page).

    pip install pyte fonttools
    cargo build --release && python3 scripts/screenshots.py [path/to/brash]

The fonts (JetBrains Mono, the "Symbols Only" Nerd Font, and M PLUS 1 Code for the katakana of the
matrix effect) are downloaded once into
scripts/fonts/ (not committed). Both are under the SIL Open Font License.
The user and host names are replaced ("user", "box") so the images show nothing personal.
"""
import fcntl, io, os, pty, select, shutil, struct, subprocess, sys, tempfile, termios, time, unicodedata, urllib.request, zipfile

import pyte
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BRASH = os.path.abspath(sys.argv[1]) if len(sys.argv) > 1 else os.path.join(ROOT, "target/release/brash")
OUT = os.path.join(ROOT, "docs/img")
FONT_DIR = os.path.join(ROOT, "scripts/fonts")

FONT = 15                      # px; a cell is 0.6 em wide in JetBrains Mono
CHAR_W = FONT * 0.6
LINE_H = FONT * 1.32           # the line height of JetBrains Mono: block characters touch
PAD = 14

FONT_FILES = {
    "regular": ("https://github.com/JetBrains/JetBrainsMono/releases/download/v2.304/JetBrainsMono-2.304.zip", "fonts/ttf/JetBrainsMono-Regular.ttf"),
    "bold": ("https://github.com/JetBrains/JetBrainsMono/releases/download/v2.304/JetBrainsMono-2.304.zip", "fonts/ttf/JetBrainsMono-Bold.ttf"),
    "symbols": ("https://github.com/ryanoasis/nerd-fonts/releases/latest/download/NerdFontsSymbolsOnly.zip", "SymbolsNerdFontMono-Regular.ttf"),
    # the katakana of the matrix effect (idle_fx): a font file, not a zip
    "cjk": ("https://github.com/google/fonts/raw/main/ofl/mplus1code/MPLUS1Code%5Bwght%5D.ttf", "MPLUS1Code.ttf"),
}

ANSI = {
    "black": "#1b1d26", "red": "#e06c75", "green": "#98c379", "brown": "#e5c07b", "blue": "#61afef",
    "magenta": "#c678dd", "cyan": "#56b6c2", "white": "#abb2bf",
    "brightblack": "#5c6370", "brightred": "#ff7b86", "brightgreen": "#b5e890", "brightbrown": "#f0d28a",
    "brightblue": "#82c4ff", "brightmagenta": "#e19bf5", "brightcyan": "#7fd6e2", "brightwhite": "#ffffff",
}
DARK = ("#1a1b26", "#c0caf5")
LIGHT = ("#fdf6e3", "#586e75")
SUBST = [("brue", "user"), ("dev", "box")]  # same lengths: the cells keep their colors


def load_fonts():
    """TTFont objects for regular, bold, the Nerd symbols and the katakana; downloaded the first time."""
    os.makedirs(FONT_DIR, exist_ok=True)
    fonts, zips = {}, {}
    for key, (url, member) in FONT_FILES.items():
        path = os.path.join(FONT_DIR, os.path.basename(member))
        if not os.path.exists(path):
            print("downloading", url)
            if url.endswith(".ttf"):
                urllib.request.urlretrieve(url, path)
                fonts[key] = TTFont(path)
                continue
            if url not in zips:
                zips[url] = zipfile.ZipFile(io.BytesIO(urllib.request.urlopen(url).read()))
            with open(path, "wb") as f:
                f.write(zips[url].read(member))
        fonts[key] = TTFont(path)
    return fonts


class Glyphs:
    """Outlines of characters, scaled to FONT px with the baseline at y = 0, shared in <defs>."""

    def __init__(self):
        self.fonts = load_fonts()
        self.maps = {k: f.getBestCmap() for k, f in self.fonts.items()}
        self.defs = {}      # id -> path data
        self.ids = {}       # (font, glyph name) -> id

    def find(self, ch, bold):
        order = ["bold", "regular"] if bold else ["regular"]
        for key in order + ["symbols", "cjk"]:
            if ord(ch) in self.maps[key]:
                return key
        return None

    def use(self, ch, bold):
        key = self.find(ch, bold)
        if key is None and 0xFF61 <= ord(ch) <= 0xFF9F:
            # half-width katakana (the matrix effect): the full-width one, squeezed to a cell below
            ch = unicodedata.normalize("NFKC", ch)
            key = self.find(ch, bold)
        if key is None:
            return None
        font = self.fonts[key]
        name = self.maps[key][ord(ch)]
        gid = self.ids.get((key, name))
        if gid is None:
            gid = f"g{len(self.ids)}"
            self.ids[(key, name)] = gid
            gs = font.getGlyphSet()
            scale = FONT / font["head"].unitsPerEm
            pen = SVGPathPen(gs, ntos=lambda v: f"{v:.2f}".rstrip("0").rstrip("."))
            gs[name].draw(TransformPen(pen, (scale, 0, 0, -scale, 0, 0)))
            d = pen.getCommands()
            # a glyph wider than a cell (some icons) is squeezed to one
            adv = font["hmtx"][name][0] * scale
            if adv > CHAR_W * 1.05 and key in ("symbols", "cjk"):
                f = CHAR_W / adv
                pen = SVGPathPen(gs, ntos=lambda v: f"{v:.2f}".rstrip("0").rstrip("."))
                gs[name].draw(TransformPen(pen, (scale * f, 0, 0, -scale, 0, 0)))
                d = pen.getCommands()
            self.defs[gid] = d
        return gid


def braille(cp, x, y, fill):
    """The dots of a braille pattern (U+2800..U+28FF), which neither font has, as circles."""
    bits = cp - 0x2800
    # dot number -> (column, row) in a 2x4 cell
    pos = {1: (0, 0), 2: (0, 1), 3: (0, 2), 4: (1, 0), 5: (1, 1), 6: (1, 2), 7: (0, 3), 8: (1, 3)}
    out = []
    for n, (cx, cy) in pos.items():
        if bits & (1 << (n - 1)):
            px = x + CHAR_W * (0.30 + 0.40 * cx)
            py = y + LINE_H * (0.16 + 0.22 * cy) + FONT * 0.05
            out.append(f'<circle cx="{px:.2f}" cy="{py:.2f}" r="{FONT * 0.085:.2f}" fill="{fill}"/>')
    return "".join(out)


def color(name, default):
    if name == "default":
        return default
    if name in ANSI:
        return ANSI[name]
    return "#" + name if len(name) == 6 else default


GLYPHS = None


def to_svg(screen, palette, rows):
    global GLYPHS
    if GLYPHS is None:
        GLYPHS = Glyphs()
    bg, fg = palette
    w = screen.columns * CHAR_W + 2 * PAD
    h = rows * LINE_H + 2 * PAD
    rects, uses = [], []
    baseline = FONT * 1.02 + (LINE_H - FONT * 1.32) / 2
    for y in range(rows):
        line = screen.buffer[y]
        text = "".join(line[x].data for x in range(screen.columns))
        for old, new in SUBST:
            text = text.replace(old, new)
        text = text.replace("\u21b5", "\u23ce")  # neither font has the arrow of a joined line
        py = PAD + y * LINE_H
        x = 0
        while x < screen.columns:
            c = line[x]
            key = (c.fg, c.bg, c.reverse)
            end = x
            while end < screen.columns and (line[end].fg, line[end].bg, line[end].reverse) == key:
                end += 1
            f = color(c.fg, fg)
            b = color(c.bg, None) if c.bg != "default" else None
            if c.reverse:
                f, b = (b or bg), color(c.fg, fg)
            if b:
                rects.append(f'<rect x="{PAD + x * CHAR_W:.2f}" y="{py:.2f}" width="{(end - x) * CHAR_W + 0.3:.2f}" height="{LINE_H + 0.3:.2f}" fill="{b}"/>')
            for i in range(x, end):
                ch = text[i]
                if ch == " ":
                    continue
                px = PAD + i * CHAR_W
                if line[i].underscore:
                    uses.append(f'<rect x="{px:.2f}" y="{py + baseline + 2:.2f}" width="{CHAR_W + 0.3:.2f}" height="1" fill="{f}"/>')
                cp = ord(ch)
                if 0x2800 <= cp <= 0x28FF:
                    uses.append(braille(cp, px, py, f))
                    continue
                gid = GLYPHS.use(ch, line[i].bold)
                if gid is None:
                    print(f"warning: no glyph for U+{cp:04X} {ch!r}")
                else:
                    uses.append(f'<use href="#{gid}" x="{px:.2f}" y="{py + baseline:.2f}" fill="{f}"/>')
            x = end
    defs = "".join(f'<path id="{i}" d="{d}"/>' for i, d in GLYPHS.defs.items())
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{w:.0f}" height="{h:.0f}" viewBox="0 0 {w:.0f} {h:.0f}">'
        f'<defs>{defs}</defs>'
        f'<rect width="100%" height="100%" rx="10" fill="{bg}"/>'
        + "".join(rects) + "".join(uses) + "</svg>\n"
    )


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
    git("tag", "v1.2")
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

# A prompt with Nerd Font icons (the characters are plain text in brash.conf; the terminal's font,
# a Nerd Font, draws them): user, host, folder, git branch, clock, speedometer, chip.
ICONS = NO_BANNER + (
    'bar_command = "\u276f "\n'
    'bar_above_left = "\uf007 \\u  \uf233 \\h  \uf07b \\w"\n'
    'bar_above_right = "\ue0a0 \\g \\b \\S \\C \\U"\n'
    'bar_under_left = "\uf017 \\A"\n'
    'bar_under_right = "\uf0e4 \\P  \uf2db \\F"\n'
)

# The "bars to copy" of README.md and GUIDE.md: (image name, config without show_banner).
# If you change one, change the same block in both documents.
GALLERY = [
    ("bar-developer", r"""[style]
theme           = "tokyo-night"
bar_command     = "❯ "
bar_above_left  = " \N   \w"
bar_above_right = " \g \b \S \C \U"
bar_under_left  = " \L"
bar_under_right = " \R   \A"
"""),
    ("bar-system", r"""[style]
theme           = "gruvbox-dark"
bar_command     = " "
bar_above_left  = " \h   \u"
bar_above_right = " \t"
bar_under_left  = " \w"
bar_under_right = " \P   \F   \Q   \k"
"""),
    ("bar-lines", r"""[style]
theme            = "catppuccin-mocha"
bar_command      = " "
bar_top_left     = "\_\_\u\_\_\_\h\_"
bar_top_right    = "\_\_\D{%d/%m}\_\_\_\A\_"
bar_bottom_left  = "\_\_\w\_"
bar_bottom_right = "\_\_\g\_"
bar_above_left   = ""
bar_above_right  = ""
bar_under_left   = ""
bar_under_right  = ""
"""),
    ("bar-one-line", r"""[style]
theme             = "rose-pine"
mode              = "empty"
bar_command       = " \W  \g ❯ "
bar_command_right = " \A"
command_history   = " \c"
command_result    = "  \K   \R"
"""),
    ("bar-segments", r"""[segments]
files = "ls | wc -l"
todo  = "grep -c . notes.txt"

[style]
theme           = "synthwave-84"
bar_command     = "❯ "
bar_above_left  = " \w"
bar_above_right = " \x{files} files   \x{todo} to do"
bar_under_left  = " \!"
bar_under_right = " \P   \F"
"""),
]


# the themes shown in README.md and on the site (the light ones with a light terminal)
THEMES = ["dracula", "nord", "tokyo-night", "catppuccin-mocha", "gruvbox-dark", "rose-pine",
          "kanagawa", "synthwave-84", "cyberpunk-2077", "outrun", "matrix", "solarized-light"]


def themes():
    steps = [cmd("ls"), cmd("false"), typed("git sta")]
    for theme in THEMES:
        shot("theme-" + theme, ICONS + f'theme = "{theme}"\n', steps, rows=16,
             palette=LIGHT if theme.endswith("-light") else DARK)


def gallery_conf(conf):
    return conf.replace("[style]\n", "[style]\nshow_banner = 0\n")


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    TYPED = [cmd("ls"), cmd("false"), typed("git sta")]
    shot("banner", "[style]\nshow_banner = 1\n", [], rows=14)
    shot("hero", ICONS, TYPED, rows=16)
    shot("full", NO_BANNER, TYPED, rows=16)
    shot("running", NO_BANNER, [cmd("sleep 5", 1.0)], rows=12)
    for mode in ("simple", "minimal", "empty"):
        shot("mode-" + mode, NO_BANNER + f'mode = "{mode}"\n', [cmd("ls"), typed("echo hi")], rows=12)
    shot("custom-bar", NO_BANNER + (
        'bar_command = "\u276f "\n'
        'bar_top_left = "\uf007 \\u@\\h"\n'
        'bar_top_right = "\uf017 \\A"\n'
        'bar_bottom_left = "\uf07b \\w"\n'
        'bar_above_left = ""\n'
        'bar_above_right = ""\n'
        'bar_under_left = "\uf1da \\!"\n'
        'bar_under_right = "\uf0e4 \\P  \uf2db \\F"\n'
    ), [cmd("echo hello"), typed("ls")], rows=12)
    shot("tokens", NO_BANNER + (
        'bar_above_left = "\uf007 \\u@\\h  \uf07b \\w"\n'
        'bar_above_right = "\ue0a0 \\g  \uf067 \\S  \uf040 \\C  \uf128 \\U  \uf1c0 \\N"\n'
        'bar_under_left = ""\n'
        'bar_under_right = "\uf2db \\F  \uf085 \\Q  \uf0e4 \\P  \uf2f2 \\k"\n'
    ), [cmd("ls")], rows=12)
    shot("history-format", NO_BANNER + 'command_history = "\\t \\W\\G \\M \\c"\ncommand_result = "  \\K in \\R"\n',
         [cmd("ls"), cmd("false")], rows=12)
    shot("config-error", "[style]\nshow_banner = 1\nbogus = 1\nlogo_fx = \"spin\"\n", [], rows=20)
    themes()
    shot("preview", NO_BANNER + "command_preview = 1\n", [cmd("ls"), typed("cat R")], rows=12)
    shot("completion", NO_BANNER, [typed("ca", 0.3), (b"\t", 0.6)], rows=12)
    preview("preview-theme", "nord")
    for name, conf in GALLERY:
        shot(name, gallery_conf(conf), TYPED, cols=90, rows=14)
