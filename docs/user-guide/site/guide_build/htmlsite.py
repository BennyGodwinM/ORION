"""HTML stage: resolved AST -> pandoc HTML fragments -> post-processed pages in a Jinja layout."""
from __future__ import annotations

import dataclasses
import datetime
import hashlib
import html as htmllib
import json
import pathlib
import re
import shutil
import urllib.parse
from typing import Any

from bs4 import BeautifulSoup, NavigableString, Tag
from jinja2 import Environment, FileSystemLoader, select_autoescape
from PIL import Image

from . import content, tokens
from .common import (asset, BUILD_DIR, PROBLEMS, SITE_DIR, SRC_DIR, BuildError, Chapter, Config, log)

HTML_DIR = BUILD_DIR / "html"
STOP = set("the a an and or of to in is are for on with as at by it this that be from can you your "
           "if not use used using when which will".split())


@dataclasses.dataclass
class Page:
    chapter: Chapter
    html: str = ""
    toc: list[dict] = dataclasses.field(default_factory=list)
    sections: list[dict] = dataclasses.field(default_factory=list)
    index_entries: list[dict] = dataclasses.field(default_factory=list)


def text_of(tag: Tag) -> str:
    return re.sub(r"\s+", " ", tag.get_text(" ", strip=True)).strip()


def heading_text(h: Tag) -> str:
    h = BeautifulSoup(str(h), "html.parser")
    for x in h.select(".header-section-number, .headerlink"):
        x.decompose()
    return text_of(h)


# ---------------------------------------------------------------- post-processing of a page fragment
def postprocess(ch: Chapter, fragment: str, edit_base: str | None) -> Page:
    soup = BeautifulSoup(fragment, "html.parser")
    page = Page(chapter=ch)

    h1 = soup.find("h1")
    if h1:
        ch.number = ch.number or h1.get("data-number", "")
        ch.title_html = "".join(str(c) for c in h1.contents)  # type: ignore[attr-defined]
        ch.title_plain = text_of(h1)
        h1.decompose()
    else:
        ch.title_html = htmllib.escape(ch.title_plain)  # type: ignore[attr-defined]

    # headings: permalink anchors; data-number kept; collect the in-page TOC
    for h in soup.find_all(re.compile(r"^h[1-6]$")):
        lvl = int(h.name[1])
        hid = h.get("id")
        if hid and lvl <= 4:
            a = soup.new_tag("a", href=f"#{hid}", attrs={"class": "headerlink", "aria-label": "Link to this section"})
            a.string = "#"
            h.append(a)
        if hid and lvl in (2, 3):
            page.toc.append({"level": lvl, "id": hid, "text": heading_text(h), "number": h.get("data-number", "")})

    # code blocks
    for pre in soup.find_all("pre"):
        wrapper = pre.find_parent("div", class_="sourceCode") or pre
        lang = ""
        code = pre.find("code")
        classes = (pre.get("class") or []) + ((code.get("class") or []) if code else [])
        for c in classes:
            if c not in ("sourceCode", "numberSource") and not c.startswith("cb"):
                lang = c
                break
        label = {"cpp": "C++", "powershell": "PowerShell", "bash": "Shell", "sh": "Shell", "yaml": "YAML",
                 "json": "JSON", "python": "Python", "rust": "Rust", "toml": "TOML", "xml": "XML",
                 "markdown": "Markdown", "text": "Text", "cmake": "CMake", "c": "C", "latex": "LaTeX"}.get(
                     lang.lower(), lang.capitalize() if lang else "Code")
        box = soup.new_tag("div", attrs={"class": "codeblock"})
        head = soup.new_tag("div", attrs={"class": "codeblock-head"})
        lab = soup.new_tag("span", attrs={"class": "codeblock-lang"})
        lab.string = label
        head.append(lab)
        box.append(head)
        wrapper.replace_with(box)
        box.append(wrapper)

    # tables
    for table in soup.find_all("table"):
        for cg in table.find_all("colgroup"):
            cg.decompose()   # let the browser size columns; pandoc's guesses squeeze the last column
        wrap = soup.new_tag("div", attrs={"class": "table-wrap"})
        table.replace_with(wrap)
        wrap.append(table)
        for th in table.find_all("th"):
            if not th.get("scope"):
                th["scope"] = "col" if th.find_parent("thead") else "row"

    # callouts
    for div in soup.select("div.admonition"):
        div["role"] = "note"
        title = div.get("data-title") or div.get("data-kind", "").capitalize()
        div["aria-label"] = title
        for k in ("data-title", "data-kind"):
            div.attrs.pop(k, None)

    # figures: alt text, themed <picture>, full-size link
    for fig in soup.find_all("figure"):
        img = fig.find("img")
        cap = fig.find("figcaption")
        if cap and cap.get("aria-hidden"):
            del cap["aria-hidden"]
        if not img:
            continue
        kv_alt = img.attrs.pop("data-fig-alt", None) or img.attrs.pop("fig-alt", None)
        alt = kv_alt or img.get("alt") or (text_of(cap) if cap else "")
        img["alt"] = alt
        src = img.get("src", "")
        if src.lower().endswith(".svg") and asset(src).is_file():
            _inline_svg(soup, img, alt, fig.get("id") or ch.slug)
            fig["class"] = fig.get("class", []) + ["svg-figure"]
        else:
            _themed_image(soup, img, ch)

    # standalone inline images keep their alt; make sure they are lazy
    for img in soup.find_all("img"):
        img["loading"] = "lazy"
        img["decoding"] = "async"

    # links
    for a in soup.find_all("a", href=True):
        href = a["href"]
        if href.startswith("#ref-") and not soup.find(id=href[1:]):
            a["href"] = href = f"bibliography.html{href}"   # citations point at the bibliography page
        if re.match(r"^(https?:)?//", href):
            a["class"] = a.get("class", []) + ["external"]
            a["rel"] = "noopener"

    # MathML: single-character identifiers are italic (the font has no math-italic alphabet)
    for mi in soup.find_all('mi'):
        if not mi.get('mathvariant') and len(mi.get_text()) == 1 and mi.get_text().isalpha():
            mi['class'] = mi.get('class', []) + ['v']

    # footnotes
    for sec in soup.select("section.footnotes"):
        sec["aria-label"] = "Footnotes"

    # index terms
    last_head: dict[str, str] = {"id": ch.slug, "text": ch.title_plain}
    for el in soup.find_all(True):
        if re.fullmatch(r"h[1-6]", el.name) and el.get("id"):
            last_head = {"id": el["id"], "text": heading_text(el)}
        elif el.name == "span" and "idx" in (el.get("class") or []) and el.get("data-term"):
            page.index_entries.append({"term": el["data-term"], "page": ch.page, "id": el.get("id", ""),
                                       "where": last_head["text"], "slug": ch.slug})

    # search sections
    cur = {"id": ch.slug, "title": ch.title_plain, "text": []}
    secs = [cur]
    for el in soup.children:
        if isinstance(el, NavigableString):
            continue
        if re.fullmatch(r"h[1-3]", el.name or "") and el.get("id"):
            cur = {"id": el["id"], "title": heading_text(el), "text": []}
            secs.append(cur)
            continue
        t = BeautifulSoup(str(el), "html.parser")
        for x in t.select(".headerlink, .codeblock-head, .eq-number, annotation"):
            x.decompose()
        cur["text"].append(text_of(t))
    for s in secs:
        body = " ".join(s["text"]).strip()
        if body or s["title"]:
            page.sections.append({"id": s["id"], "title": s["title"], "text": body})

    page.html = str(soup)
    return page


def _inline_svg(soup: BeautifulSoup, img: Tag, alt: str, uid: str) -> None:
    """Inline an SVG figure so `currentColor` follows the page theme (an <img> cannot)."""
    text = asset(img["src"]).read_text(encoding="utf-8")
    text = re.sub(r"<\?xml[^>]*\?>|<!DOCTYPE[^>]*>|<!--.*?-->", "", text, flags=re.S).strip()
    prefix = re.sub(r"[^a-zA-Z0-9]+", "-", uid).strip("-") + "-"
    ids = set(re.findall(r'\bid="([^"]+)"', text))
    for i in ids:
        text = text.replace(f'id="{i}"', f'id="{prefix}{i}"').replace(f"url(#{i})", f"url(#{prefix}{i})")
        text = text.replace(f'href="#{i}"', f'href="#{prefix}{i}"')
    frag = BeautifulSoup(text, "html.parser").find("svg")
    if frag is None:
        PROBLEMS.error(f"{img['src']}: not a valid SVG")
        return
    for a in ("width", "height", "role", "aria-labelledby", "aria-label"):
        frag.attrs.pop(a, None)
    frag["role"] = "img"
    frag["aria-label"] = alt
    frag["focusable"] = "false"
    frag["class"] = ["figure-svg"]
    if img.get("style"):
        frag["style"] = img["style"]
    if not frag.get("viewbox"):
        PROBLEMS.warn(f"{img['src']}: SVG has no viewBox; it may not scale")
    for t in frag.find_all("title"):
        t.decompose()
    img.replace_with(frag)


def _themed_image(soup: BeautifulSoup, img: Tag, ch: Chapter) -> None:
    src = img.get("src", "")
    m = re.match(r"^(.*)-(dark|light)(\.[A-Za-z0-9]+)$", src)
    # intrinsic size avoids layout shift
    f = asset(src)
    if f.is_file() and f.suffix.lower() in (".png", ".jpg", ".jpeg", ".webp", ".gif"):
        try:
            with Image.open(f) as im:
                img["width"], img["height"] = str(im.width), str(im.height)
        except Exception:  # pragma: no cover
            pass
    if f.is_file() and f.suffix.lower() == ".svg":
        img.attrs.pop("width", None)
    if not m:
        return
    dark = f"{m.group(1)}-dark{m.group(3)}"
    light = f"{m.group(1)}-light{m.group(3)}"
    have_dark, have_light = asset(dark).is_file(), asset(light).is_file()
    if not (have_dark and have_light):
        return
    pic = soup.new_tag("picture", attrs={"data-themed": "1"})
    s_dark = soup.new_tag("source", attrs={"media": "(prefers-color-scheme: dark)", "srcset": dark,
                                           "data-theme-source": "dark"})
    s_light = soup.new_tag("source", attrs={"media": "(prefers-color-scheme: light)", "srcset": light,
                                            "data-theme-source": "light"})
    # html[data-theme] is set before first paint by the inline script, so no flash for a stored choice
    img["src"] = light
    img.replace_with(pic)
    pic.extend([s_dark, s_light, img])
    # "open full size" link around the picture
    link = soup.new_tag("a", href=light, attrs={"class": "figure-link", "data-themed-link": "1"})
    pic.replace_with(link)
    link.append(pic)


# ---------------------------------------------------------------- page assembly
def _env() -> Environment:
    env = Environment(loader=FileSystemLoader(str(SITE_DIR / "templates")),
                      autoescape=select_autoescape(["html"]), trim_blocks=True, lstrip_blocks=True)
    return env


class PartView:
    def __init__(self, number: str, title: str, chapters: list[Chapter]):
        self.number, self.title, self.chapters = number, title, chapters

    def open_for(self, page: Any) -> bool:
        ch = getattr(page, "chapter", None) if not isinstance(page, dict) else page.get("chapter")
        return bool(ch) and any(c.slug == ch.slug for c in self.chapters)


class PageView(dict):
    """dict with attribute access for Jinja."""
    __getattr__ = dict.get


def build_index_html(entries: list[dict]) -> str:
    """Alphabetical index page body from the collected [term]{.idx} spans."""
    tree: dict[str, dict] = {}
    for e in entries:
        parts = [p.strip() for p in e["term"].split("!") if p.strip()]
        node = tree
        for i, p in enumerate(parts):
            key = p.lower()
            node = node.setdefault(key, {"label": p, "refs": [], "kids": {}})
            if i == len(parts) - 1:
                node["refs"].append(e)
            node = node["kids"]

    def render(nodes: dict[str, dict]) -> str:
        out = ["<ul>"]
        for key in sorted(nodes):
            n = nodes[key]
            refs = []
            seen = set()
            for r in n["refs"]:
                href = f"{r['page']}#{r['id']}" if r["id"] else r["page"]
                if href in seen:
                    continue
                seen.add(href)
                refs.append(f'<a href="{htmllib.escape(href)}">{htmllib.escape(r["where"])}</a>')
            out.append(f"<li><span class=\"index-term\">{htmllib.escape(n['label'])}</span>"
                       + (": " + ", ".join(refs) if refs else "")
                       + (render(n["kids"]) if n["kids"] else "") + "</li>")
        out.append("</ul>")
        return "".join(out)

    letters: dict[str, dict] = {}
    for key, n in tree.items():
        first = key[0].upper() if key[0].isalpha() else "#"
        letters.setdefault(first, {})[key] = n
    body = []
    for L in sorted(letters):
        body.append(f'<h2 id="index-{L if L != "#" else "sym"}" class="index-letter">{L}</h2>'
                    f'<div class="index-list">{render(letters[L])}</div>')
    return "".join(body)


def tokenize(text: str) -> list[str]:
    return [t for t in re.findall(r"[a-z0-9_À-ɏͰ-Ͽ]+", text.lower())
            if (len(t) > 1 or t.isdigit())]


def build_search(pages: list[Page]) -> str:
    docs: list[list[str]] = []
    terms: dict[str, dict[int, int]] = {}
    for p in pages:
        for s in p.sections:
            doc_id = len(docs)
            snippet = s["text"][:180].rsplit(" ", 1)[0] + ("..." if len(s["text"]) > 180 else "") \
                if s["text"] else ""
            url = p.chapter.page + (f"#{s['id']}" if s["id"] != p.chapter.slug else "")
            docs.append([url, s["title"], p.chapter.title_plain, snippet])
            for tok in tokenize(s["text"]):
                if tok in STOP:
                    continue
                terms.setdefault(tok, {}).setdefault(doc_id, 0)
                terms[tok][doc_id] += 1
            for tok in tokenize(s["title"] + " " + p.chapter.title_plain):
                terms.setdefault(tok, {}).setdefault(doc_id, 0)
                terms[tok][doc_id] += 8
    flat = {t: [x for d, n in sorted(v.items()) for x in (d, min(n, 40))] for t, v in terms.items()}
    data = {"docs": docs, "terms": flat}
    return "window.__SEARCH_INDEX=" + json.dumps(data, ensure_ascii=False, separators=(",", ":")) + ";\n"


def split_part_view(cfg: Config) -> list[PartView]:
    return [PartView(p.number, p.title, p.chapters) for p in cfg.parts if p.chapters]


def license_info(cfg: Config) -> tuple[str, str]:
    first = cfg.license_file.read_text(encoding="utf-8").strip().splitlines()[0].strip()
    name = first if len(first) < 60 else "License"
    return name, f"{cfg.repository}/blob/{cfg.edit_branch}/{cfg.license_file.name}"


def copy_static(cfg: Config, toks: dict) -> str:
    dst = HTML_DIR / "static"
    shutil.copytree(SITE_DIR / "static", dst, dirs_exist_ok=True)
    css = tokens.tokens_css(toks)
    (dst / "css" / "tokens.css").write_text(css, encoding="utf-8")
    # one stylesheet to request: tokens + guide
    guide = (dst / "css" / "guide.css").read_text(encoding="utf-8")
    (dst / "css" / "guide.css").write_text(css + "\n" + guide, encoding="utf-8")
    (dst / "css" / "tokens.css").unlink()
    h = hashlib.sha1()
    for f in sorted(dst.rglob("*")):
        if f.is_file() and f.suffix in (".css", ".js"):
            h.update(f.read_bytes())
    return h.hexdigest()[:8]


def build_html(cfg: Config, chapters: list[Chapter], facts: dict[str, Any], toks: dict,
               downloads: dict[str, pathlib.Path]) -> pathlib.Path:
    if HTML_DIR.exists():
        shutil.rmtree(HTML_DIR)
    HTML_DIR.mkdir(parents=True)
    asset_version = copy_static(cfg, toks)

    has_refs = bool(facts["cited"]) and cfg.bibliography.exists()
    blocks, api = content.resolve(cfg, chapters, "html", with_refs_chapter=has_refs, facts=facts)
    PROBLEMS.raise_if_any("content resolution")
    chunks = content.split_chapters(blocks)
    by_slug = {c.slug: c for c in chapters}

    back: list[Chapter] = []
    pages: list[Page] = []
    for cid, chunk in chunks:
        ch = by_slug.get(cid)
        if ch is None:  # generated bibliography
            ch = Chapter(slug=cid, title_md="Bibliography", file=None, path=pathlib.Path(), part_index=None,
                         kind="back", generated=True, page=f"{cid}.html")
            back.append(ch)
        ch.title_plain = content.inlines_text(chunk[0]["c"][2])
        frag = content.pandoc_render(chunk, api, "html5", ["--mathml"])
        header = chunk[0]
        ch.number = dict(header["c"][1][2]).get("data-number", "")
        edit = f"{cfg.repository}/edit/{cfg.edit_branch}/docs/user-guide/src/{ch.file}" if ch.file else None
        page = postprocess(ch, frag, edit)
        page.chapter.edit_url = edit  # type: ignore[attr-defined]
        pages.append(page)

    # index page (generated from the collected terms)
    entries = [e for p in pages for e in p.index_entries]
    if entries:
        ich = Chapter(slug="book-index", title_md="Index", file=None, path=pathlib.Path(), part_index=None,
                      kind="back", generated=True, page="book-index.html")
        ich.title_plain = "Index"
        ich.title_html = "Index"  # type: ignore[attr-defined]
        ip = Page(chapter=ich, html=build_index_html(entries),
                  toc=[], sections=[{"id": "book-index", "title": "Index",
                                     "text": " ".join(sorted({e["term"] for e in entries}))}])
        ich.edit_url = None  # type: ignore[attr-defined]
        pages.append(ip)
        back.append(ich)

    # ordered navigation
    book_order: list[Page] = []
    page_of = {p.chapter.slug: p for p in pages}
    for c in chapters:
        if c.slug in page_of:
            book_order.append(page_of[c.slug])
    for c in back:
        book_order.append(page_of[c.slug])
    # chapter order for prev/next: front, parts, appendices, back == chapters list + back
    nav = PageView(front=[c for c in cfg.front], parts=split_part_view(cfg),
                   appendices=[c for c in cfg.appendices], back=back)
    for c in nav.front + [c for p in cfg.parts for c in p.chapters] + nav.appendices:
        c.number = c.number or ""
    # numbers/labels for appendix letters come from the headers (already set above)

    env = _env()
    lic_name, lic_url = license_info(cfg)
    theme_colors = {"light": tokens.hexs(toks["light"]["bg"]), "dark": tokens.hexs(toks["dark"]["bg"])}
    dl = []
    for key, (label, fname) in {"pdf": ("Download PDF", "ORION-User-Guide.pdf"),
                                "latex": ("LaTeX source (zip)", "ORION-User-Guide-latex.zip")}.items():
        if key in downloads:
            size = downloads[key].stat().st_size
            dest = HTML_DIR / "downloads" / fname
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(downloads[key], dest)
            dl.append({"href": f"downloads/{fname}", "label": label, "meta": f"{size / 1048576:.1f} MB"})

    def render_page(tpl: str, path: str, **ctx: Any) -> None:
        ctx.setdefault("cfg", cfg)
        out = env.get_template(tpl).render(nav=nav, license_name=lic_name, license_url=lic_url,
                                           theme_colors=theme_colors, asset_version=asset_version, **ctx)
        (HTML_DIR / path).write_text(out, encoding="utf-8")

    for i, p in enumerate(book_order):
        c = p.chapter
        part = cfg.parts[c.part_index] if c.part_index is not None else None
        pv = PageView(chapter=c, html=p.html, toc=p.toc, is_home=False, file=c.page,
                      part=part, prev=book_order[i - 1].chapter if i > 0 else None,
                      next=book_order[i + 1].chapter if i + 1 < len(book_order) else None,
                      edit_url=getattr(c, "edit_url", None), body_class="page-chapter",
                      description=c.summary or cfg.description,
                      doc_title=f"{(c.number + ' ') if c.number else ''}{c.title_plain} - {cfg.title}")
        # prev for the first page is Home
        render_page("page.html", c.page, page=pv)

    first = book_order[0].chapter if book_order else None
    # pair the first chapter's prev with the home page
    render_page("home.html", "index.html",
                page=PageView(chapter=None, toc=[], is_home=True, file="index.html", body_class="page-home",
                              description=cfg.description, doc_title=cfg.title, html=""),
                first=first, downloads=dl)

    # search index, 404, sitemap
    (HTML_DIR / "search-index.js").write_text(build_search(pages), encoding="utf-8")
    base_path = urllib.parse.urlparse(cfg.site_url).path if cfg.site_url else ""
    home_href = (base_path or "") + "index.html" if cfg.site_url else "index.html"
    (HTML_DIR / "404.html").write_text(
        env.get_template("404.html").render(cfg=cfg, tokens_css=tokens.tokens_css(toks),
                                            home_href=home_href), encoding="utf-8")
    if cfg.site_url:
        urls = ["index.html"] + [p.chapter.page for p in book_order]
        stamp = cfg.git["date"] or datetime.date.today().isoformat()
        sm = ['<?xml version="1.0" encoding="UTF-8"?>',
              '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">']
        for u in urls:
            sm.append(f"  <url><loc>{htmllib.escape(cfg.site_url + u)}</loc><lastmod>{stamp}</lastmod></url>")
        sm.append("</urlset>")
        (HTML_DIR / "sitemap.xml").write_text("\n".join(sm) + "\n", encoding="utf-8")
        (HTML_DIR / "robots.txt").write_text(f"User-agent: *\nAllow: /\nSitemap: {cfg.site_url}sitemap.xml\n",
                                             encoding="utf-8")
    (HTML_DIR / ".nojekyll").write_text("", encoding="utf-8")

    copy_images(facts, pages)
    return HTML_DIR


def copy_images(facts: dict[str, Any], pages: list[Page]) -> None:
    used: set[str] = set()
    for u in facts["images"]:
        used.add(u)
        m = re.match(r"^(.*)-(dark|light)(\.[A-Za-z0-9]+)$", u)
        if m:
            for v in ("dark", "light"):
                cand = f"{m.group(1)}-{v}{m.group(3)}"
                if asset(cand).is_file():
                    used.add(cand)
    for u in sorted(used):
        dst = HTML_DIR / u
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(asset(u), dst)


# ---------------------------------------------------------------- post-build verification
def check_site(cfg: Config) -> None:
    """Every local reference in every page must resolve (files and #fragments)."""
    files = sorted(HTML_DIR.rglob("*.html"))
    ids: dict[pathlib.Path, set[str]] = {}
    soups: dict[pathlib.Path, BeautifulSoup] = {}
    for f in files:
        s = BeautifulSoup(f.read_text(encoding="utf-8"), "html.parser")
        soups[f] = s
        ids[f] = {t["id"] for t in s.find_all(id=True)} | {t["name"] for t in s.find_all("a", attrs={"name": True})}
    n = 0
    for f, s in soups.items():
        rel = f.relative_to(HTML_DIR)
        for tag, attr in (("a", "href"), ("img", "src"), ("link", "href"), ("script", "src"),
                          ("source", "srcset")):
            for t in s.find_all(tag, attrs={attr: True}):
                ref = t[attr].strip()
                if tag == "source":
                    ref = ref.split()[0]
                if not ref or re.match(r"^(?:[a-zA-Z][a-zA-Z0-9+.-]*:|//)", ref):
                    continue
                n += 1
                if ref.startswith("/") and f.name != "404.html":
                    PROBLEMS.error(f"{rel}: root-relative reference '{ref}' (the site must be relocatable)")
                    continue
                path, _, frag = ref.partition("#")
                path = urllib.parse.unquote(path.split("?")[0])
                target = (f.parent / path).resolve() if path else f
                if f.name == "404.html" and (path or ref.startswith("/")):
                    continue
                if ref.startswith("gantt/"):
                    continue  # the project Gantt chart lives beside the guide on the Pages branch
                if not target.exists():
                    PROBLEMS.error(f"{rel}: broken link '{ref}' (no such file in the built site)")
                elif frag and target.suffix == ".html":
                    if target not in ids:
                        continue
                    if urllib.parse.unquote(frag) not in ids[target]:
                        PROBLEMS.error(f"{rel}: broken link '{ref}' (no element with id '{frag}')")
    for f, s in soups.items():
        for img in s.find_all("img"):
            if not (img.get("alt") or "").strip():
                PROBLEMS.error(f"{f.relative_to(HTML_DIR)}: <img src='{img.get('src')}'> has no alt text")
        for fig in s.find_all("figure"):
            cap = fig.find("figcaption")
            if not cap or not text_of(cap):
                PROBLEMS.error(f"{f.relative_to(HTML_DIR)}: a figure has no caption")
    log(f"link check: {n} local references in {len(files)} pages")
    PROBLEMS.raise_if_any("site verification")
