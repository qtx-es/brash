#!/usr/bin/env python3
"""Turn the ANSI logo of brash (../logo: block characters with colors) into www/logo.svg, and into
the header of README.md (docs/img/readme-head.svg: the logo and a pill to the site).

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
    readme_head(rects, width, height)

def readme_head(rects, width, height):
    """docs/img/readme-head.svg: the logo with a pill to its right that leads to the site, for the
    top of README.md (one picture, so GitHub cannot put them out of line)."""
    scale, gap, pill_w, pill_h = 8, 28, 252, 40
    logo_w, logo_h = width * scale, height * scale
    x, y = logo_w + gap, (logo_h - pill_h) / 2
    total = x + pill_w + 2
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {total} {logo_h}" width="{total}" height="{logo_h}" '
           f'role="img" aria-label="brash · visit brash.qtx.es">'
           f'<g transform="scale({scale})" shape-rendering="crispEdges">' + "".join(rects) + "</g>"
           f'<rect x="{x}" y="{y}" width="{pill_w}" height="{pill_h}" rx="{pill_h / 2}" fill="#141925" stroke="#2f3850" stroke-width="1.5"/>'
           f'<circle cx="{x + 22}" cy="{y + pill_h / 2}" r="7" fill="#8bd49c" fill-opacity=".25"/>'
           f'<circle cx="{x + 22}" cy="{y + pill_h / 2}" r="4" fill="#8bd49c"/>'
           f'<text x="{x + 38}" y="{y + pill_h / 2 + 5.5}" font-family="JetBrains Mono, SF Mono, Menlo, Consolas, monospace" '
           f'font-size="15.5" fill="#d7dce8">Visit <tspan fill="#4fe3ee" font-weight="700">brash.qtx.es</tspan> ↗</text>'
           "</svg>\n")
    path = os.path.join(HERE, "..", "docs", "img", "readme-head.svg")
    open(path, "w").write(svg)
    print(f"readme-head.svg: {total}x{logo_h}")

main()
