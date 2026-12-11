#!/usr/bin/env python3
"""Turn the ANSI logo of brash (../logo: block characters with colors) into www/logo.svg.

    python3 www/make-logo.py
"""
import os, re

HERE = os.path.dirname(os.path.abspath(__file__))
FG = {"36": "#1fb6c9", "96": "#5ff3f5", "90": "#4b5a8c", "37": "#c0c6d4"}
BG = {"46": "#18a4b6"}
SHADE = {"░": 0.3, "▒": 0.55, "▓": 0.8}

def cells(line):
    fg = bg = None
    for code, text in re.findall(r"\x1b\[([0-9;]*)m|([^\x1b]+)", line):
        if text:
            for ch in text:
                yield ch, fg, bg
            continue
        fg = bg = None
        for p in code.split(";"):
            if p in FG:
                fg = FG[p]
            elif p in BG:
                bg = BG[p]

def main():
    text = open(os.path.join(HERE, "..", "logo"), encoding="utf-8").read().replace("\\v", "")
    rects, width = [], 0
    for y, line in enumerate(l for l in text.splitlines() if l.strip()):
        x = 0
        for x, (ch, fg, bg) in enumerate(cells(line)):
            def put(top, h, color, op=1.0):
                o = "" if op == 1.0 else f' fill-opacity="{op}"'
                rects.append(f'<rect x="{x}" y="{y * 2 + top}" width="1.02" height="{h + 0.02}" fill="{color}"{o}/>')
            if bg and ch != "█":
                put(0, 2, bg)
            if ch == "█" and fg:
                put(0, 2, fg)
            elif ch == "▀" and fg:
                put(0, 1, fg)
            elif ch == "▄" and fg:
                put(1, 1, fg)
            elif ch in SHADE and fg:
                put(0, 2, fg, SHADE[ch])
        width = max(width, x + 1)
    height = y * 2 + 2
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" shape-rendering="crispEdges" '
           f'role="img" aria-label="brash">' + "".join(rects) + "</svg>\n")
    open(os.path.join(HERE, "logo.svg"), "w").write(svg)
    print(f"logo.svg: {width}x{height} cells, {len(rects)} rects")

main()
