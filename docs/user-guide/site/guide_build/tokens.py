"""Design tokens for the guide: the Benny brand (docs/design/brand.md) + the app's status colours.

Colours are parsed from docs/design/brand.md (the single source; the app adopts the same values)
and, for the error/warning status colours, from crates/app/src/theme.rs. Derived web tokens are mixes
of those. `python3 docs/user-guide/build.py --check-contrast` prints the whole contrast table; the
build fails if any foreground/background pair misses its WCAG 2.2 threshold (4.5:1 text, 3:1 UI).
"""
from __future__ import annotations

import re

from .common import BRAND_MD, THEME_RS, BuildError

Rgb = tuple[int, int, int]


def _rgb(h: str) -> Rgb:
    h = h.lstrip("#")
    return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16))


def parse_brand() -> dict[str, dict[str, Rgb]]:
    if not BRAND_MD.exists():
        raise BuildError(f"{BRAND_MD} not found: the guide's colours come from the brand spec")
    rows: dict[str, list[list[str]]] = {}
    for line in BRAND_MD.read_text(encoding="utf-8").splitlines():
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if len(cells) == 3 and not set(cells[0]) <= set("- "):
            rows[cells[0].lower()] = [re.findall(r"#[0-9A-Fa-f]{6}", c) for c in cells]
    def need(prefix: str) -> list[list[str]]:
        for k, v in rows.items():
            if k.startswith(prefix):
                return v
        raise BuildError(f"brand.md colour table has no '{prefix}' row")
    out: dict[str, dict[str, Rgb]] = {"dark": {}, "light": {}}
    for mode, col in (("dark", 1), ("light", 2)):
        t = out[mode]
        t["bg"] = _rgb(need("background")[col][0])
        t["surface"] = _rgb(need("surface")[col][0])
        t["hairline"] = _rgb(need("border")[col][0])
        t["ink"] = _rgb(need("text")[col][0])
        t["mid"] = _rgb(need("muted")[col][0])
        t["link"] = _rgb(need("blue text")[col][0])
        blue = need("blue fill")
        t["blue"] = _rgb(blue[col][0])
        t["on_blue"] = _rgb(blue[0][0 if mode == "dark" else 1])
        amber = need("amber")[col]
        t["amber"] = _rgb(amber[0])
        t["amber_fill"] = _rgb(amber[-1])
    # chart categorical colours
    txt = BRAND_MD.read_text(encoding="utf-8")
    for mode in ("dark", "light"):
        m = re.search(rf"{mode}:\s*((?:`#[0-9A-Fa-f]{{6}}`\s*)+)", txt)
        cols = re.findall(r"#[0-9A-Fa-f]{6}", m.group(1)) if m else []
        for i, c in enumerate(cols):
            out[mode][f"chart{i + 1}"] = _rgb(c)
    # status colours from the app's token file
    src = THEME_RS.read_text(encoding="utf-8") if THEME_RS.exists() else ""
    for mode, name in (("dark", "DARK"), ("light", "LIGHT")):
        m = re.search(rf"pub const {name}: Tokens = Tokens \{{(.*?)\n\}};", src, re.S)
        body = re.sub(r"//[^\n]*", "", m.group(1)) if m else ""
        for f in ("error", "warn"):
            fm = re.search(rf"\b{f}:\s*\(\s*0x([0-9A-Fa-f]{{2}}),\s*0x([0-9A-Fa-f]{{2}}),\s*0x([0-9A-Fa-f]{{2}})\s*\)", body)
            if not fm:
                raise BuildError(f"theme.rs {name} has no `{f}` token")
            out[mode][f] = (int(fm.group(1), 16), int(fm.group(2), 16), int(fm.group(3), 16))
    return out


def hexs(c: Rgb) -> str:
    return "#%02X%02X%02X" % c


def mix(a: Rgb, b: Rgb, t: float) -> Rgb:
    """t of `a` over `b` (t=0 gives b)."""
    return tuple(round(a[i] * t + b[i] * (1 - t)) for i in range(3))  # type: ignore[return-value]


def luminance(c: Rgb) -> float:
    def ch(v: int) -> float:
        v = v / 255.0
        return v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4
    return 0.2126 * ch(c[0]) + 0.7152 * ch(c[1]) + 0.0722 * ch(c[2])


def contrast(a: Rgb, b: Rgb) -> float:
    la, lb = luminance(a) + 0.05, luminance(b) + 0.05
    return la / lb if la > lb else lb / la


# Syntax colours (not in the brand table; chosen from its hues to hold 4.5:1 on the code surface).
SYNTAX = {
    "dark": {"kw": (0x6F, 0xA8, 0xFF), "str": (0x2C, 0xC4, 0xA8), "num": (0xF5, 0xA5, 0x24),
             "com": (0x8A, 0x90, 0x99), "fn": (0xB4, 0xA5, 0xF8), "typ": (0x5B, 0x9B, 0xFF),
             "op": (0xE8, 0xEA, 0xED), "err": (0xFF, 0x8A, 0x80), "pre": (0xF0, 0x8E, 0x78)},
    "light": {"kw": (0x1F, 0x5F, 0xD0), "str": (0x0B, 0x74, 0x61), "num": (0xA8, 0x5F, 0x00),
              "com": (0x5B, 0x60, 0x68), "fn": (0x5B, 0x45, 0xC4), "typ": (0x1F, 0x5F, 0xD0),
              "op": (0x0B, 0x0C, 0x0E), "err": (0xB0, 0x1E, 0x1E), "pre": (0xB4, 0x3B, 0x1E)},
}


def derive(t: dict[str, Rgb], mode: str) -> dict[str, Rgb]:
    d = dict(t)
    # control boundary: the faintest mix of muted text over the background that holds 3:1 on both
    # the page and the surface (WCAG 1.4.11); brand hairlines are decorative and stay as specified.
    for pct in range(20, 101, 2):
        c = mix(t["mid"], t["bg"], pct / 100)
        if contrast(c, t["bg"]) >= 3.05 and contrast(c, t["surface"]) >= 3.05:
            d["control_border"] = c
            break
    d["control_hover"] = mix(t["mid"], t["surface"], 0.09)
    d["tint_blue"] = mix(t["blue"], t["bg"], 0.11)
    d["tint_amber"] = mix(t["amber_fill"], t["bg"], 0.07)
    d["tint_error"] = mix(t["error"], t["bg"], 0.11)
    d["tint_warn"] = mix(t["warn"], t["bg"], 0.07)
    d["code_bg"] = t["surface"]
    for k, v in SYNTAX[mode].items():
        d[f"syn_{k}"] = v
    return d


def checks() -> list[tuple[str, str, float, str]]:
    body, ui = 4.5, 3.0
    c = [
        ("ink", "bg", body, "body text on the page"),
        ("ink", "surface", body, "body text on a surface"),
        ("mid", "bg", body, "muted text on the page"),
        ("mid", "surface", body, "muted text on a surface"),
        ("link", "bg", body, "link text on the page"),
        ("link", "surface", body, "link text on a surface"),
        ("link", "bg", ui, "focus ring / current marker on the page"),
        ("link", "surface", ui, "focus ring on a surface"),
        ("on_blue", "blue", body, "text on the blue fill (primary button, current item)"),
        ("blue", "bg", ui, "blue fill as a UI mark against the page"),
        ("amber", "bg", body, "amber text on the page"),
        ("amber", "surface", body, "amber text on a surface"),
        ("error", "bg", body, "error text"), ("error", "surface", body, "error text on a surface"),
        ("warn", "bg", body, "warning text"), ("warn", "surface", body, "warning text on a surface"),
        ("control_border", "bg", ui, "control boundary on the page"),
        ("control_border", "surface", ui, "control boundary on a surface"),
        ("link", "tint_blue", body, "note title on its tint"), ("ink", "tint_blue", body, "note text on its tint"),
        ("amber", "tint_amber", body, "amber title on its tint"), ("ink", "tint_amber", body, "amber text on its tint"),
        ("warn", "tint_warn", body, "warning title on its tint"), ("ink", "tint_warn", body, "warning text on its tint"),
        ("error", "tint_error", body, "danger title on its tint"), ("ink", "tint_error", body, "danger text on its tint"),
        ("ink", "code_bg", body, "code text"), ("mid", "code_bg", body, "code secondary text"),
        ("link", "code_bg", body, "link in code surface"),
        ("mid", "control_hover", body, "muted text on hover"), ("ink", "control_hover", body, "text on hover"),
        ("link", "control_hover", body, "link on hover"),
    ]
    for k in SYNTAX["dark"]:
        c.append((f"syn_{k}", "code_bg", body, f"syntax colour {k} on code background"))
    return c


def check_all(toks: dict[str, dict[str, Rgb]]) -> tuple[list[str], list[str]]:
    lines, failures = [], []
    for mode in ("dark", "light"):
        d = derive(toks[mode], mode)
        lines.append(f"-- {mode} theme")
        for fg, bg, need, what in checks():
            r = contrast(d[fg], d[bg])
            ok = r >= need
            lines.append(f"  {'ok  ' if ok else 'FAIL'} {r:5.2f}:1 (need {need}) {fg} {hexs(d[fg])} on {bg} "
                         f"{hexs(d[bg])} - {what}")
            if not ok:
                failures.append(f"{mode}: {fg} on {bg} is {r:.2f}:1, needs {need}:1 ({what})")
    return lines, failures


def css_block(d: dict[str, Rgb], mode: str, indent: str = "  ") -> str:
    keys = ["bg", "surface", "hairline", "ink", "mid", "link", "blue", "on_blue", "amber", "amber_fill",
            "error", "warn", "control_border", "control_hover", "tint_blue", "tint_amber", "tint_error",
            "tint_warn", "code_bg"] + [k for k in d if k.startswith("chart")]
    rows = [f"{indent}--{k.replace('_', '-')}: {hexs(d[k])};" for k in keys]
    rows += [f"{indent}--syn-{k}: {hexs(d[f'syn_{k}'])};" for k in SYNTAX[mode]]
    rows.append(f"{indent}color-scheme: {mode};")
    return "\n".join(rows)


def tokens_css(toks: dict[str, dict[str, Rgb]]) -> str:
    """Dark is the default (the brand is dark-first); light follows the OS or the toggle."""
    light, dark = derive(toks["light"], "light"), derive(toks["dark"], "dark")
    return (
        "/* GENERATED by the guide build from docs/design/brand.md (+ theme.rs status colours). Do not edit. */\n"
        ":root {\n" + css_block(dark, "dark") + "\n}\n"
        "@media (prefers-color-scheme: light) {\n  :root:not([data-theme=\"dark\"]) {\n"
        + css_block(light, "light", "    ") + "\n  }\n}\n"
        ":root[data-theme=\"light\"] {\n" + css_block(light, "light") + "\n}\n"
        "@media print {\n  :root, :root[data-theme] {\n" + css_block(light, "light", "    ") + "\n  }\n}\n"
    )
