#!/usr/bin/env python3
"""Maintainer tool: regenerate the logo files (mark, outlined wordmarks, favicon).

The mark: three streamlines deflected by a body, one stroke width, in the brand blue and ink.
"ORION" is IBM Plex Serif Medium and "Benny" is Instrument Sans 700 (the name wordmark),
both converted to outlines so they render identically everywhere. Outputs are committed.

    python3 docs/user-guide/site/tools/make_logo.py     # needs fonttools, brotli, fonts-ibm-plex, npm cache
"""
import pathlib
import sys

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

SITE = pathlib.Path(__file__).resolve().parents[1]
PLEX_SERIF = "/usr/share/fonts/truetype/ibm-plex/IBMPlexSerif-Medium.ttf"
INSTRUMENT = sys.argv[1] if len(sys.argv) > 1 else "instrument-sans-latin-700-normal.woff2"

DARK = dict(bg="#08090A", ink="#E8EAED", blue="#6FA8FF")
LIGHT = dict(bg="#FFFFFF", ink="#0B0C0E", blue="#2F6FEB")

STREAMS = ('<path d="M6 17H22C32 17 33 12 40 12C47 12 49 17 58 17"/>'
           '<path d="M6 47H22C32 47 33 52 40 52C47 52 49 47 58 47"/>'
           '<path d="M6 32H20M52 32H58"/>')


def mark(ink: str, blue: str, sw: float = 3.5) -> str:
    return (f'<g fill="none" stroke="{blue}" stroke-width="{sw}" stroke-linecap="round" '
            f'stroke-linejoin="round">{STREAMS}</g><circle cx="37" cy="32" r="8.5" fill="{ink}"/>')


def outline(font_path: str, text: str, size: float, tracking: float = 0.0):
    font = TTFont(font_path)
    gs, cmap, hmtx = font.getGlyphSet(), font.getBestCmap(), font["hmtx"]
    k = size / font["head"].unitsPerEm
    x, paths = 0.0, []
    for ch in text:
        name = cmap[ord(ch)]
        pen = SVGPathPen(gs, ntos=lambda v: f"{v:.2f}".rstrip("0").rstrip("."))
        gs[name].draw(TransformPen(pen, (k, 0, 0, -k, x, 0)))
        paths.append(pen.getCommands())
        x += hmtx[name][0] * k + tracking
    return " ".join(paths), x - tracking


def main() -> None:
    img = SITE / "static/img"
    img.mkdir(parents=True, exist_ok=True)
    (SITE / "templates/partials").mkdir(parents=True, exist_ok=True)

    # header mark only (the product name is live text in the page)
    (SITE / "templates/partials/logo.svg.html").write_text(
        '<svg class="logo" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" aria-hidden="true" focusable="false">'
        '<g fill="none" stroke="var(--blue)" stroke-width="3.5" stroke-linecap="round" stroke-linejoin="round">'
        + STREAMS + '</g><circle cx="37" cy="32" r="8.5" fill="var(--ink)"/></svg>\n', encoding="utf-8")

    # ORION wordmark (mark + outlined serif name) for the PDF title page
    size = 40.0
    p, w = outline(PLEX_SERIF, "ORION", size, -0.2)
    for tag, c in (("light", LIGHT), ("dark", DARK)):
        total = 76 + w
        (img / f"logo-{tag}.svg").write_text(
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {total:.1f} 64" role="img" aria-label="ORION">'
            f'{mark(c["ink"], c["blue"])}<g transform="translate(76 44)"><path fill="{c["ink"]}" d="{p}"/></g></svg>\n',
            encoding="utf-8")
    fav = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><title>ORION</title>'
           f'<rect width="64" height="64" rx="12" fill="{DARK["bg"]}"/>{mark(DARK["ink"], DARK["blue"], 4)}</svg>\n')
    (img / "favicon.svg").write_text(fav, encoding="utf-8")
    (img / "mark-light.svg").write_text(
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">{mark(LIGHT["ink"], LIGHT["blue"])}</svg>\n', encoding="utf-8")

    # "Benny" name wordmark, Instrument Sans 700, letter-spacing -0.025em
    size = 40.0
    bp, bw = outline(INSTRUMENT, "Benny", size, -0.025 * size)
    cap = size * 0.75
    vb = f"0 {-cap:.1f} {bw:.1f} {cap + size * 0.25:.1f}"
    (SITE / "templates/partials/benny.svg.html").write_text(
        f'<svg class="benny" xmlns="http://www.w3.org/2000/svg" viewBox="{vb}" role="img" aria-label="Benny" '
        f'focusable="false"><path fill="currentColor" d="{bp}"/></svg>\n', encoding="utf-8")
    for tag, c in (("light", LIGHT), ("dark", DARK)):
        (img / f"benny-{tag}.svg").write_text(
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb}" role="img" aria-label="Benny">'
            f'<path fill="{c["ink"]}" d="{bp}"/></svg>\n', encoding="utf-8")
    print("logo files written")


if __name__ == "__main__":
    main()
