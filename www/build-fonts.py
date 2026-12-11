#!/usr/bin/env python3
"""Make the fonts of the site (www/fonts/*.woff2) as small subsets:

- JetBrains Mono, regular and bold: Latin, punctuation, arrows, box drawing and the symbols on the page.
- The Nerd Font icons ("Symbols Only"): just the ones www/index.html and www/style.css use
  (as characters, as &#xF418; or as "\\f418" in CSS).

Run it again after adding an icon to the page:

    pip install fonttools brotli
    python3 www/build-fonts.py

The source fonts are those of scripts/screenshots.py, in scripts/fonts/ (not committed;
screenshots.py downloads them). Both are under the SIL Open Font License.
"""
import os, re, sys
from fontTools import subset

HERE = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.join(HERE, "..", "scripts", "fonts")
OUT = os.path.join(HERE, "fonts")

def private(cp):
    return 0xE000 <= cp <= 0xF8FF or cp >= 0xF0000

def used():
    """Every character of the page and its stylesheet, as code points."""
    cps = set()
    for name in ("index.html", "style.css", "main.js"):
        text = open(os.path.join(HERE, name), encoding="utf-8").read()
        cps |= {ord(c) for c in text}
        cps |= {int(h, 16) for h in re.findall(r"&#x([0-9a-fA-F]+);", text)}
        cps |= {int(h, 16) for h in re.findall(r'"\\([0-9a-fA-F]{4,6})"', text)}
    return cps

def make(src, out, unicodes):
    path = os.path.join(SRC, src)
    if not os.path.exists(path):
        sys.exit(f"{path} is missing: run scripts/screenshots.py once (it downloads the fonts)")
    options = subset.Options()
    options.flavor = "woff2"
    options.layout_features = ["kern", "liga", "calt"]
    options.name_IDs = ["*"]  # keeps the license and the names
    font = subset.load_font(path, options)
    s = subset.Subsetter(options)
    s.populate(unicodes=unicodes)
    s.subset(font)
    os.makedirs(OUT, exist_ok=True)
    subset.save_font(font, os.path.join(OUT, out), options)
    print(f"{out}: {os.path.getsize(os.path.join(OUT, out)) // 1024 or 1} KB")

def main():
    cps = used()
    icons = sorted(c for c in cps if private(c))
    text = set(range(0x20, 0x7F)) | set(range(0xA0, 0x180)) | set(range(0x2000, 0x2070)) \
        | set(range(0x2190, 0x2200)) | set(range(0x2500, 0x25A0)) | {c for c in cps if not private(c)}
    make("JetBrainsMono-Regular.ttf", "jetbrains-mono.woff2", text)
    make("JetBrainsMono-Bold.ttf", "jetbrains-mono-bold.woff2", text)
    make("SymbolsNerdFontMono-Regular.ttf", "nerd-symbols.woff2", icons)
    print(f"{len(icons)} icons: " + " ".join(f"{c:X}" for c in icons))

main()
