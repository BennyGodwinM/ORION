"""Content stage: Markdown chapters -> one resolved Pandoc AST per target (html / latex)."""
from __future__ import annotations

import copy
import json
import pathlib
import os
import re
import shutil
import subprocess
from typing import Any, Iterator

import yaml

from .common import (PLACEHOLDER_DIR, asset, BUILD_DIR, PROBLEMS, REPO_ROOT, SITE_DIR, SRC_DIR, BuildError, Chapter, Config,
                     log, read_front_matter, run)

MD_FORMAT = ("markdown-auto_identifiers-implicit_header_references+smart+fenced_divs"
             "+bracketed_spans+pipe_tables+footnotes+definition_lists+tex_math_dollars"
             "+implicit_figures+link_attributes+fenced_code_attributes+raw_html+yaml_metadata_block")
REMOTE = re.compile(r"^(?:[a-zA-Z][a-zA-Z0-9+.-]*:|//)")
XREF_PREFIX = re.compile(r"^(fig|tbl|eq|sec|ch):")


# ---------------------------------------------------------------- generic AST walking
def walk(node: Any) -> Iterator[dict]:
    """Yield every AST element (dicts with a 't' key), depth first."""
    if isinstance(node, dict):
        if "t" in node:
            yield node
        for v in node.values():
            yield from walk(v)
    elif isinstance(node, list):
        for v in node:
            yield from walk(v)


def inlines_text(inl: Any) -> str:
    out = []
    for n in walk(inl):
        t = n["t"]
        if t == "Str":
            out.append(n["c"])
        elif t in ("Space", "SoftBreak", "LineBreak"):
            out.append(" ")
        elif t in ("Code", "Math"):
            out.append(n["c"][1])
    return re.sub(r"\s+", " ", "".join(out)).strip()


# ---------------------------------------------------------------- chapter conversion
def convert_chapter(cfg: Config, ch: Chapter) -> dict:
    """Run pandoc (markdown -> JSON) with chapter.lua; returns the pandoc JSON document."""
    kind = ch.kind
    cmd = ["pandoc", "-f", MD_FORMAT, "-t", "json",
           "--lua-filter", str(SITE_DIR / "filters" / "chapter.lua"),
           "-M", f"guide-slug={ch.slug}", "-M", f"guide-kind={kind}", "-M", f"guide-file={ch.file or ''}",
           "--resource-path", os.pathsep.join([str(SRC_DIR), str(PLACEHOLDER_DIR)]), str(ch.path)]
    proc = run(cmd, check=False)
    if proc.returncode != 0:
        PROBLEMS.error(f"{ch.file or ch.slug}: pandoc failed: {proc.stderr.strip()}")
        return {"pandoc-api-version": [1, 23, 1], "meta": {}, "blocks": []}
    for line in proc.stderr.splitlines():
        if line.strip():
            PROBLEMS.warn(f"{ch.file or ch.slug}: {line.strip()}")
    return json.loads(proc.stdout)


def license_markdown(cfg: Config) -> str:
    """Back-matter License page, generated from the repository's LICENSE file at build time."""
    if not cfg.license_file.exists():
        raise BuildError(f"license file not found: {cfg.license_file}")
    raw = cfg.license_file.read_text(encoding="utf-8").replace("\r\n", "\n").strip()
    paras = [re.sub(r"\s*\n\s*", " ", p.strip()) for p in re.split(r"\n\s*\n", raw)]

    def esc(s: str) -> str:
        return re.sub(r"([\\`*_{}\[\]<>#|~$^])", r"\\\1", s)

    heading = paras[0] if len(paras[0]) < 60 else "License text"
    body = paras[1:] if len(paras[0]) < 60 else paras
    repo = cfg.repository
    out = [
        "---", "title: License", "summary: The ORION licence, and how it relates to OpenFOAM.", "---", "",
        f"ORION is free software released under the **{esc(heading)}**. The complete text is "
        "reproduced below, generated from the [`LICENSE`](" + f"{repo}/blob/{cfg.edit_branch}/LICENSE"
        ") file at the root of the repository when this guide was built.", "",
        f"## {esc(heading)}", "", "::: {.license-text}",
    ]
    for p in body:
        out += [esc(p), ""]
    out += [":::", "",
            "## OpenFOAM is a separate program", "",
            "ORION does not contain, link against or redistribute OpenFOAM. OpenFOAM is a separate "
            "program published under the GNU General Public License (GPL), and ORION drives it as an "
            "external process (under WSL2 on Windows). The MIT License above covers ORION and this "
            "guide only; your use of OpenFOAM is governed by OpenFOAM's own licence, which you accept "
            "when you install it.", "",
            "## Fonts and other components of this guide", "",
            "The typefaces shipped with the guide are Inter and JetBrains Mono, both under the SIL Open "
            "Font License 1.1, and Latin Modern Math under the GUST Font License. Their licence texts are "
            "in `docs/user-guide/site/static/fonts/licenses/` and are included in the downloadable "
            "bundles. The guide's web pages make no network requests and carry no analytics.", ""]
    return "\n".join(out)


def prepare_chapters(cfg: Config, need_bib: bool) -> list[Chapter]:
    """Convert every chapter. Appends the generated License appendix. Returns the book order."""
    gen = BUILD_DIR / "gen"
    gen.mkdir(parents=True, exist_ok=True)
    lic = gen / "license.md"
    lic.write_text(license_markdown(cfg), encoding="utf-8")
    license_ch = Chapter(slug="license", title_md="License", file=None, path=lic, part_index=None,
                         kind="appendix", generated=True, page="license.html",
                         summary="The ORION licence, and how it relates to OpenFOAM.")
    cfg.appendices = [c for c in cfg.appendices if c.slug != "license"] + [license_ch]

    chapters = cfg.all_chapters()
    for ch in chapters:
        doc = convert_chapter(cfg, ch)
        ch.blocks = doc["blocks"]
        ch.api_version = doc["pandoc-api-version"]  # type: ignore[attr-defined]
        head = ch.blocks[0] if ch.blocks else None
        if head and head["t"] == "Header":
            ch.title_plain = inlines_text(head["c"][2])
    return chapters


# ---------------------------------------------------------------- validation
def link_map(chapters: list[Chapter]) -> dict[str, str]:
    """File names a Markdown link may use -> chapter slug: `99-name.md` and the stable `name.md`."""
    out: dict[str, str] = {}
    for c in chapters:
        if c.file:
            out[c.file] = c.slug
            out[f"{c.slug}.md"] = c.slug
    return out


def bib_keys(cfg: Config) -> set[str]:
    if not cfg.bibliography.exists():
        return set()
    text = cfg.bibliography.read_text(encoding="utf-8")
    return set(re.findall(r"^@\w+\s*\{\s*([^,\s]+)\s*,", text, re.M))


SCREEN_RE = re.compile(r"^img/screens/(.+)-(dark|light)\.png$")
_WARNED: set[str] = set()


def make_placeholder(url: str, where: str) -> bool:
    """Draw a labelled stand-in for a screenshot that has not been captured yet.

    Only `img/screens/<name>-<dark|light>.png` qualifies. Both theme variants are made so the
    theme-aware picture works. It is a warning, not an error, unless GUIDE_STRICT_IMAGES=1
    (`build.py --strict-images`), which the release build should use.
    """
    m = SCREEN_RE.match(url)
    if not m:
        return False
    name = m.group(1)
    if os.environ.get("GUIDE_STRICT_IMAGES") == "1":
        return False
    from PIL import Image, ImageDraw, ImageFont
    pal = {"dark": ("#08090A", "#0F1114", "#1C1F24", "#E8EAED", "#8A9099", "#6FA8FF"),
           "light": ("#FFFFFF", "#F6F7F9", "#E3E5E9", "#0B0C0E", "#5B6068", "#1F5FD0")}
    for theme, (bg, surf, hair, text, muted, blue) in pal.items():
        out = PLACEHOLDER_DIR / f"img/screens/{name}-{theme}.png"
        if out.exists() or (SRC_DIR / out.relative_to(PLACEHOLDER_DIR)).is_file():
            continue
        out.parent.mkdir(parents=True, exist_ok=True)
        w, h = 1280, 720
        im = Image.new("RGB", (w, h), bg)
        d = ImageDraw.Draw(im)
        d.rounded_rectangle((24, 24, w - 24, h - 24), radius=12, fill=surf, outline=hair, width=2)

        def font(size: int, mono: bool = False):
            for f in (("IBMPlexMono-Regular.ttf" if mono else "IBMPlexSans-Regular.ttf"),):
                for base in ("/usr/share/fonts/truetype/ibm-plex/", ""):
                    try:
                        return ImageFont.truetype(base + f, size)
                    except OSError:
                        pass
            return ImageFont.load_default(size)

        d.text((w // 2, h // 2 - 60), "SCREENSHOT NOT CAPTURED YET", font=font(30, True), fill=blue, anchor="mm")
        d.text((w // 2, h // 2), "Placeholder image; the real screen replaces it when captured.",
               font=font(26), fill=text, anchor="mm")
        d.text((w // 2, h // 2 + 56), f"src/img/screens/{name}-{theme}.png", font=font(22, True),
               fill=muted, anchor="mm")
        im.save(out, optimize=True)
    if url not in _WARNED:
        _WARNED.add(url)
        PROBLEMS.warn(f"{where}: screenshot not captured yet, using a placeholder: src/{url}")
    return True


def validate(cfg: Config, chapters: list[Chapter]) -> dict[str, Any]:
    """Missing images, alt text, unknown citation keys, broken .md links. Returns facts."""
    keys = bib_keys(cfg)
    images: set[str] = set()
    cited: set[str] = set()
    file_to_slug = link_map(chapters)
    for ch in chapters:
        where = ch.file or ch.slug
        for el in walk(ch.blocks):
            t = el["t"]
            if t == "Image":
                attr, alt, target = el["c"]
                url = target[0]
                kv = dict(attr[2])
                if REMOTE.match(url):
                    PROBLEMS.error(f"{where}: remote image '{url}' - the guide must work offline; "
                                   f"store it under src/img/")
                    continue
                if not (SRC_DIR / url).is_file() and not make_placeholder(url, where):
                    PROBLEMS.error(f"{where}: image not found: src/{url}")
                else:
                    images.add(url)
                if not inlines_text(alt) and not kv.get("fig-alt"):
                    PROBLEMS.error(f"{where}: image '{url}' has no alt text / caption")
            elif t == "Cite":
                for cit in el["c"][0]:
                    cid = cit["citationId"]
                    if not XREF_PREFIX.match(cid):
                        cited.add(cid)
            elif t == "Link":
                url = el["c"][2][0]
                m = re.match(r"^([^#:]+\.md)(#.*)?$", url)
                if m and m.group(1) not in file_to_slug:
                    PROBLEMS.error(f"{where}: link to '{m.group(1)}', which is not a chapter in guide.yaml")
    missing = sorted(k for k in cited if k not in keys)
    if cited and not cfg.bibliography.exists():
        PROBLEMS.error(f"citations used ({', '.join(sorted(cited))}) but {cfg.bibliography.name} is missing")
    elif missing:
        PROBLEMS.error(f"citation keys not in {cfg.bibliography.name}: {', '.join(missing)}")
    return {"images": images, "cited": cited}


# ---------------------------------------------------------------- per-target AST preparation
def _variant(url: str, want: str) -> str | None:
    """The -dark/-light sibling of a screenshot path, if it exists."""
    m = re.match(r"^(.*)-(dark|light)(\.[A-Za-z0-9]+)$", url)
    if not m:
        return None
    cand = f"{m.group(1)}-{want}{m.group(3)}"
    return cand if asset(cand).is_file() else None


def rewrite_links(blocks: list[Any], file_to_slug: dict[str, str], target: str) -> None:
    for el in walk(blocks):
        if el["t"] != "Link":
            continue
        tgt = el["c"][2]
        m = re.match(r"^([^#:]+\.md)(#(.*))?$", tgt[0])
        if m and m.group(1) in file_to_slug:
            slug = file_to_slug[m.group(1)]
            frag = m.group(3)
            if target == "html":
                tgt[0] = f"{slug}.html" + (f"#{frag}" if frag else "")
            else:
                tgt[0] = "#" + (frag or slug)


def latex_images(blocks: list[Any], out_img: pathlib.Path) -> None:
    """Print build: light screenshots, SVG -> PDF, copy to the bundle's img/ directory."""
    out_img.mkdir(parents=True, exist_ok=True)
    cache: dict[str, str] = {}
    for el in walk(blocks):
        if el["t"] != "Image":
            continue
        url = el["c"][2][0]
        if url in cache:
            el["c"][2][0] = cache[url]
            continue
        use = url
        if re.search(r"-dark\.[A-Za-z0-9]+$", url):
            light = _variant(url, "light")
            if light:
                use = light
            else:
                PROBLEMS.warn(f"print build: no -light variant for {url}; using the dark screenshot")
        src = asset(use)
        rel = pathlib.PurePosixPath(use)
        if src.suffix.lower() == ".svg":
            dst_rel = rel.with_suffix(".pdf")
            dst = out_img.parent / dst_rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            run(["rsvg-convert", "-f", "pdf", "-o", str(dst), str(src)])
        else:
            dst_rel = rel
            dst = out_img.parent / dst_rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, dst)
        cache[url] = str(dst_rel)
        el["c"][2][0] = str(dst_rel)


def book_blocks(cfg: Config, chapters: list[Chapter], target: str) -> tuple[list[Any], list[tuple[Chapter, int]]]:
    """Concatenate chapters (deep-copied) in book order, with LaTeX structure commands."""
    blocks: list[Any] = []
    first_numbered_seen = False
    appendix_seen = False
    part_done: set[int] = set()
    raw = lambda s: {"t": "RawBlock", "c": ["latex", s]}  # noqa: E731
    if target == "latex":
        blocks.append(raw("\\frontmatter"))
    for ch in chapters:
        if target == "latex":
            if ch.kind == "chapter" and not first_numbered_seen:
                blocks.append(raw("\\mainmatter"))
                first_numbered_seen = True
            if ch.kind == "appendix" and not appendix_seen:
                blocks.append(raw("\\appendix"))
                appendix_seen = True
            if ch.part_index is not None and ch.part_index not in part_done and ch.kind == "chapter":
                part_done.add(ch.part_index)
                blocks.append(raw("\\part{" + cfg.parts[ch.part_index].title.replace("&", "\\&") + "}"))
        blocks.extend(copy.deepcopy(ch.blocks))
    return blocks, []


def resolve(cfg: Config, chapters: list[Chapter], target: str, *, with_refs_chapter: bool,
            facts: dict[str, Any]) -> tuple[list[Any], list[int]]:
    """Merge + run guide.lua (+ citeproc for html). Returns (blocks, api_version)."""
    work = BUILD_DIR / "work" / target
    work.mkdir(parents=True, exist_ok=True)
    file_to_slug = link_map(chapters)
    ordered = list(chapters)
    blocks, _ = book_blocks(cfg, ordered, target)
    rewrite_links(blocks, file_to_slug, target)
    api = getattr(chapters[0], "api_version", [1, 23, 1])
    if target == "latex":
        latex_images(blocks, BUILD_DIR / "latex" / "img")
    if target == "html" and with_refs_chapter:
        refs = [
            {"t": "Header", "c": [1, ["bibliography", ["guide-chapter", "unnumbered", "back"],
                                      [["data-file", ""]]], [{"t": "Str", "c": "Bibliography"}]]},
            {"t": "Div", "c": [["refs", [], []], []]},
        ]
        blocks.extend(refs)
    doc = {"pandoc-api-version": api, "meta": {}, "blocks": blocks}
    meta = {"lang": "en-GB", "link-citations": True}
    if facts["cited"] and cfg.bibliography.exists():
        meta["bibliography"] = str(cfg.bibliography)
    (work / "meta.yaml").write_text(yaml.safe_dump(meta), encoding="utf-8")
    errfile = work / "errors.txt"
    errfile.write_text("", encoding="utf-8")
    cmd = ["pandoc", "-f", "json", "-t", "json", "--metadata-file", str(work / "meta.yaml"),
           "--lua-filter", str(SITE_DIR / "filters" / "guide.lua")]
    if target == "html" and "bibliography" in meta:
        cmd.append("--citeproc")
    proc = run(cmd, input_text=json.dumps(doc), env={"GUIDE_TARGET": target,
                                                      "GUIDE_ERRORS_FILE": str(errfile)}, check=False)
    if proc.returncode != 0:
        raise BuildError(f"pandoc (resolve, {target}) failed:\n{proc.stderr}")
    for line in errfile.read_text(encoding="utf-8").splitlines():
        if line.strip():
            PROBLEMS.error(line.strip())
    for line in proc.stderr.splitlines():
        if line.strip():
            if "not found" in line.lower() and "citation" in line.lower():
                PROBLEMS.error(f"citeproc: {line.strip()}")
            else:
                PROBLEMS.warn(f"pandoc: {line.strip()}")
    out = json.loads(proc.stdout)
    return out["blocks"], out["pandoc-api-version"]


def split_chapters(blocks: list[Any]) -> list[tuple[str, list[Any]]]:
    """Split the resolved book into (chapter id, blocks) chunks at each level-1 header.

    LaTeX structure commands (\\part, \\appendix, ...) sit just before a chapter's header and
    travel with that chapter.
    """
    starts = [i for i, b in enumerate(blocks) if b["t"] == "Header" and b["c"][0] == 1]
    los = []
    for n, s in enumerate(starts):
        floor = starts[n - 1] + 1 if n else 0
        lo = s
        while lo > floor and blocks[lo - 1]["t"] == "RawBlock":
            lo -= 1
        los.append(lo)
    chunks = []
    for n, s in enumerate(starts):
        hi = los[n + 1] if n + 1 < len(starts) else len(blocks)
        chunks.append((blocks[s]["c"][1][0], blocks[los[n]:hi]))
    return chunks


def pandoc_render(blocks: list[Any], api: list[int], fmt: str, extra: list[str]) -> str:
    doc = {"pandoc-api-version": api, "meta": {}, "blocks": blocks}
    proc = run(["pandoc", "-f", "json", "-t", fmt, "--wrap=none", *extra], input_text=json.dumps(doc),
               check=False)
    if proc.returncode != 0:
        raise BuildError(f"pandoc render to {fmt} failed:\n{proc.stderr}")
    for line in proc.stderr.splitlines():
        if line.strip():
            PROBLEMS.warn(f"pandoc: {line.strip()}")
    return proc.stdout
