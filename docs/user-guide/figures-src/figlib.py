"""Shared SVG helpers for the User Guide figures.

Colour: shapes and text use currentColor; the one accent is var(--accent), #2F6FEB on a light
page and #4C8DFF on a dark page; amber marks one highlighted element (docs/design/brand.md).
A host page may set --sf-ink, --sf-accent and --sf-soft on the element that holds the SVG
(when it is inlined) to override the prefers-color-scheme switch.
"""
import os

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "src", "img", "figures")

STYLE = """<style>
.sf-fig{color:#0B0C0E;color:var(--sf-ink,#0B0C0E);--accent:var(--sf-accent,#2F6FEB);--soft:var(--sf-soft,#5B6068);--amber:#A85F00}
@media (prefers-color-scheme:dark){.sf-fig{color:#E8EAED;color:var(--sf-ink,#E8EAED);--accent:var(--sf-accent,#4C8DFF);--soft:var(--sf-soft,#8A9099);--amber:#F5A524}}
.sf-fig text{fill:currentColor;font:13px "IBM Plex Sans",system-ui,-apple-system,"Segoe UI",Roboto,sans-serif}
.sf-fig .s{font-size:11px;fill:#5B6068;fill:var(--soft)}
.sf-fig .m{font-family:"IBM Plex Mono",ui-monospace,Consolas,monospace}
.sf-fig .amb{fill:#A85F00;fill:var(--amber)}
.sf-fig .ambl{fill:none;stroke:#A85F00;stroke:var(--amber);stroke-width:1.6}
.sf-fig .b{font-weight:600}
.sf-fig .a{fill:#2F6FEB;fill:var(--accent)}
.sf-fig .ln{fill:none;stroke:currentColor;stroke-width:1.2}
.sf-fig .thin{fill:none;stroke:currentColor;stroke-width:1;stroke-opacity:.55}
.sf-fig .grid{fill:none;stroke:currentColor;stroke-width:1;stroke-opacity:.15}
.sf-fig .acc{fill:none;stroke:#2F6FEB;stroke:var(--accent);stroke-width:1.6}
.sf-fig .acc3{stroke-width:2.4}
.sf-fig .accf{fill:#2F6FEB;fill:var(--accent);stroke:none}
.sf-fig .dash{stroke-dasharray:6 4}
.sf-fig .box{fill:none;stroke:currentColor;stroke-width:1.2}
.sf-fig .tint{fill:#2F6FEB;fill:var(--accent);fill-opacity:.16;stroke:none}
.sf-fig .grey{fill:currentColor;fill-opacity:.08;stroke:none}
.sf-fig .body{fill:currentColor;fill-opacity:.25;stroke:currentColor;stroke-width:2.5}
</style>"""

DEFS = """<defs>
<marker id="ar" viewBox="0 0 10 10" refX="9" refY="5" markerUnits="userSpaceOnUse" markerWidth="9" markerHeight="9" orient="auto-start-reverse"><path d="M0 0L10 5L0 10z" fill="currentColor"/></marker>
<marker id="aa" viewBox="0 0 10 10" refX="9" refY="5" markerUnits="userSpaceOnUse" markerWidth="9" markerHeight="9" orient="auto-start-reverse"><path d="M0 0L10 5L0 10z" class="accf"/></marker>
</defs>"""


def fig(name, w, h, title, desc, body, defs=True):
    svg = (
        f'<svg xmlns="http://www.w3.org/2000/svg" class="sf-fig" viewBox="0 0 {w} {h}" '
        f'width="{w}" height="{h}" role="img" aria-labelledby="t d">\n'
        f'<title id="t">{title}</title>\n<desc id="d">{desc}</desc>\n{STYLE}\n'
        + (DEFS + "\n" if defs else "")
        + body.strip()
        + "\n</svg>\n"
    )
    os.makedirs(OUT, exist_ok=True)
    path = os.path.join(OUT, name + ".svg")
    with open(path, "w", encoding="utf-8") as f:
        f.write(svg)
    return path


def t(x, y, s, cls="", anchor="start", extra=""):
    c = f' class="{cls}"' if cls else ""
    return f'<text x="{x}" y="{y}" text-anchor="{anchor}"{c}{extra}>{s}</text>'


def line(x1, y1, x2, y2, cls="ln", arrow=None, extra=""):
    m = ""
    if arrow == "end":
        m = ' marker-end="url(#ar)"'
    elif arrow == "acc":
        m = ' marker-end="url(#aa)"'
    elif arrow == "both":
        m = ' marker-start="url(#ar)" marker-end="url(#ar)"'
    return f'<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" class="{cls}"{m}{extra}/>'
