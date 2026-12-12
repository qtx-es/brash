#!/usr/bin/env python3
"""Make www/changelog.html from CHANGELOG.md: a section for each version, newest first, with the
date of its tag (git) and a link to its release on GitHub. deploy.sh runs it; to look at it alone:

    python3 www/build-changelog.py OUT.html

Only the Markdown that CHANGELOG.md uses is understood: "## VERSION" headings, "- " items (their
lines that follow, indented, go on the same item), paragraphs, `code`, **bold**, *italic* and
[links](url). The lines before the first heading are for brash-update, not for the page.
"""
import html, os, re, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..")
REPO = "https://github.com/qtx-es/brash"


def inline(text):
    """Escape the text and turn its inline Markdown into HTML."""
    out, pos = [], 0
    for m in re.finditer(r"(`+)(.+?)\1", text):  # code first: nothing inside it is Markdown
        out.append(rich(text[pos:m.start()]))
        out.append("<code>" + html.escape(m.group(2).strip(), quote=False) + "</code>")
        pos = m.end()
    out.append(rich(text[pos:]))
    return "".join(out)


def rich(text):
    text = html.escape(text, quote=False)
    text = re.sub(r"\[([^\]]+)\]\(([^)\s]+)\)",
                  lambda m: f'<a href="{html.escape(link(m.group(2)))}">{m.group(1)}</a>', text)
    text = re.sub(r"\*\*(.+?)\*\*", r"<strong>\1</strong>", text)
    text = re.sub(r"(?<![\w*])\*(?!\s)(.+?)(?<!\s)\*(?![\w*])", r"<em>\1</em>", text)
    return text


def link(url):
    """Links relative to the repository (GUIDE.md, src/...) go to GitHub."""
    if re.match(r"[a-z]+:|#|/", url):
        return url
    return f"{REPO}/blob/main/{url}"


def parse(text):
    """[(version, [blocks])], each block ("ul", [items]) or ("p", text)."""
    versions, blocks, item = [], None, None
    for raw in text.splitlines():
        line = raw.rstrip()
        head = re.match(r"##\s+\[?v?([^\]\s]+)\]?", line)
        if head:
            blocks = []
            versions.append((head.group(1), blocks))
            item = None
        elif blocks is None or line.startswith("#"):
            continue
        elif not line.strip():
            item = None
        elif re.match(r"[-*]\s+", line):
            if not blocks or blocks[-1][0] != "ul":
                blocks.append(("ul", []))
            item = blocks[-1][1]
            item.append(re.sub(r"^[-*]\s+", "", line))
        elif item is not None and raw[:1] in " \t":
            item[-1] += " " + line.strip()
        elif blocks and blocks[-1][0] == "p" and item is None:
            blocks[-1] = ("p", blocks[-1][1] + " " + line.strip())
        else:
            blocks.append(("p", line.strip()))
            item = None
    return [(v, b) for v, b in versions if v.lower() != "unreleased"]


def dates():
    """The day of each tag: {"0.1.38": "2026-12-11"}."""
    try:
        out = subprocess.run(["git", "-C", ROOT, "for-each-ref", "refs/tags",
                              "--format=%(refname:short) %(creatordate:short)"],
                             capture_output=True, text=True, check=True).stdout
    except (OSError, subprocess.CalledProcessError):
        return {}
    return {tag.lstrip("v"): day for tag, day in (l.split() for l in out.splitlines() if " " in l)}


def human(day):
    y, m, d = day.split("-")
    months = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec".split()
    return f"{int(d)} {months[int(m) - 1]} {y}"


def page(versions, days):
    latest = versions[0][0] if versions else ""
    index, body = [], []
    for n, (version, blocks) in enumerate(versions):
        anchor = "v" + version
        day = days.get(version)
        when = f'<time datetime="{day}">{human(day)}</time>' if day else ""
        badge = '<span class="cl-latest">latest</span>' if n == 0 else ""
        index.append(f'<a href="#{anchor}">{html.escape(version)}</a>')
        parts = []
        for kind, content in blocks:
            if kind == "ul":
                parts.append("<ul>" + "".join(f"<li>{inline(i)}</li>" for i in content) + "</ul>")
            else:
                parts.append(f"<p>{inline(content)}</p>")
        count = sum(len(c) for k, c in blocks if k == "ul")
        changes = f'{count} change{"s" if count != 1 else ""}' if count else ""
        body.append(f"""
<article class="cl-entry" id="{anchor}">
  <header class="cl-head">
    <h2><a href="#{anchor}">v{html.escape(version)}</a></h2>{badge}
    <span class="cl-meta">{when}{" · " if when and changes else ""}{changes}</span>
    <a class="cl-rel" href="{REPO}/releases/tag/v{html.escape(version)}">release <span class="nf" aria-hidden="true">&#xF09B;</span></a>
  </header>
  <div class="cl-body">{"".join(parts)}</div>
</article>""")
    first = days.get(versions[-1][0]) if versions else None
    since = f" since {human(first)}" if first else ""
    return f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Changelog · brash</title>
<meta name="description" content="What changed in each version of brash, the shell with a command bar: {len(versions)} releases, newest first.">
<link rel="canonical" href="https://brash.qtx.es/changelog.html">
<meta name="theme-color" content="#0b0e14">
<meta name="color-scheme" content="dark">
<meta property="og:site_name" content="brash">
<meta property="og:title" content="brash · changelog">
<meta property="og:description" content="What changed in each version of brash.">
<meta property="og:type" content="website">
<meta property="og:url" content="https://brash.qtx.es/changelog.html">
<meta property="og:image" content="https://brash.qtx.es/og.png">
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="favicon.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="apple-touch-icon.png">
<link rel="alternate" type="text/markdown" href="{REPO}/blob/main/CHANGELOG.md">
<link rel="preload" href="fonts/jetbrains-mono.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="style.css">
</head>
<body>

<header class="nav">
  <div class="wrap nav-in">
    <a class="brand" href="./" aria-label="brash, home"><img src="logo.svg" alt="brash" width="88" height="24"></a>
    <nav aria-label="Sections">
      <a href="./#features">Features</a>
      <a href="./#themes">Themes</a>
      <a href="./#install">Install</a>
      <a href="changelog.html" aria-current="page">Changelog</a>
      <a href="{REPO}/blob/main/GUIDE.md">Guide</a>
    </nav>
    <a class="gh" href="{REPO}" aria-label="brash on GitHub"><span class="nf" aria-hidden="true">&#xF09B;</span><span class="gh-text">GitHub</span></a>
  </div>
</header>

<main id="top">
<section class="cl-hero">
  <div class="glow" aria-hidden="true"></div>
  <div class="wrap">
    <p class="kicker">Changelog</p>
    <h1>What is new in brash.</h1>
    <p class="sub">{len(versions)} releases{since}, newest first. Inside brash, <code>brash-update</code> shows what
      came after your version and asks before installing it.</p>
    <div class="cta">
      <a class="btn primary" href="./#install">Install v{html.escape(latest)}</a>
      <a class="btn" href="{REPO}/releases">All releases on GitHub</a>
    </div>
  </div>
</section>

<div class="wrap cl-layout">
  <nav class="cl-index" aria-label="Versions">
    <p>Versions</p>
    <div>{"".join(index)}</div>
  </nav>
  <div class="cl-list">{"".join(body)}
  </div>
</div>
</main>

<footer class="foot">
  <div class="wrap foot-in">
    <img src="logo.svg" alt="brash" width="66" height="18">
    <p>MIT or Apache-2.0 · <a href="{REPO}">GitHub</a> · <a href="https://crates.io/crates/brash-cli">crates.io</a> ·
      <a href="{REPO}/blob/main/CHANGELOG.md">CHANGELOG.md</a> · <a href="{REPO}/issues">Issues</a></p>
  </div>
</footer>

</body>
</html>
"""


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: build-changelog.py OUT.html")
    text = open(os.path.join(ROOT, "CHANGELOG.md"), encoding="utf-8").read()
    versions = parse(text)
    if not versions:
        sys.exit("CHANGELOG.md has no ## VERSION headings")
    with open(sys.argv[1], "w", encoding="utf-8") as f:
        f.write(page(versions, dates()))


if __name__ == "__main__":
    main()
