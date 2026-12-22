"""LaTeX stage: resolved AST -> chapter .tex files + stand-alone bundle (class, fonts, images, bib) -> PDF."""
from __future__ import annotations

import json
import os
import pathlib
import re
import shutil

from . import content, dist, tokens
from .common import BUILD_DIR, PROBLEMS, REPO_ROOT, SITE_DIR, BuildError, Chapter, Config, log, require_tool, run

LATEX_DIR = BUILD_DIR / "latex"
PDF_DIR = BUILD_DIR / "pdf"
PLEX_DIR = pathlib.Path("/usr/share/fonts/truetype/ibm-plex")
PLEX_FILES = [f"IBMPlexSans-{s}.ttf" for s in ("Regular", "Italic", "SemiBold", "SemiBoldItalic")] + \
             [f"IBMPlexSerif-{s}.ttf" for s in ("Medium", "MediumItalic", "SemiBold", "SemiBoldItalic")] + \
             [f"IBMPlexMono-{s}.ttf" for s in ("Regular", "Italic", "Medium", "MediumItalic", "SemiBold", "SemiBoldItalic")]

TOKEN_TO_ROLE = {"Alert": "err", "Annotation": "com", "Attribute": "typ", "BaseN": "num", "BuiltIn": "typ",
                 "Char": "str", "Comment": "com", "CommentVar": "com", "Constant": "num", "ControlFlow": "kw",
                 "DataType": "typ", "DecVal": "num", "Documentation": "com", "Error": "err", "Extension": "typ",
                 "Float": "num", "Function": "fn", "Import": "kw", "Information": "com", "Keyword": "kw",
                 "Operator": "op", "Other": "op", "Preprocessor": "pre", "RegionMarker": "com",
                 "SpecialChar": "str", "SpecialString": "str", "String": "str", "Variable": "fn",
                 "VerbatimString": "str", "Warning": "err"}


def tex_escape(s: str) -> str:
    return "".join({"\\": r"\textbackslash{}", "&": r"\&", "%": r"\%", "$": r"\$", "#": r"\#", "_": r"\_",
                    "{": r"\{", "}": r"\}", "~": r"\textasciitilde{}", "^": r"\textasciicircum{}"}.get(c, c)
                   for c in s)


def highlight_theme(path: pathlib.Path) -> None:
    syn = tokens.SYNTAX["light"]
    styles = {}
    for tok, role in TOKEN_TO_ROLE.items():
        styles[tok] = {"text-color": tokens.hexs(syn[role]).lower(), "background-color": None,
                       "bold": tok in ("Keyword", "ControlFlow", "Alert", "Error"),
                       "italic": tok in ("Comment", "Documentation", "Annotation", "CommentVar", "Information"),
                       "underline": False}
    path.write_text(json.dumps({"text-color": None, "background-color": None, "line-number-color": "#5b6068",
                                "line-number-background-color": None, "text-styles": styles}), encoding="utf-8")


def highlighting_tex(work: pathlib.Path) -> str:
    theme = work / "guide.theme"
    highlight_theme(theme)
    tpl = work / "hl.tpl"
    tpl.write_text("$highlighting-macros$\n", encoding="utf-8")
    doc = "```c\nint x;\n```\n"
    proc = run(["pandoc", "-f", "markdown", "-t", "latex", "-s", f"--template={tpl}",
                f"--highlight-style={theme}"], input_text=doc)
    macros = proc.stdout
    # map pandoc's Shaded environment to the class's hairline code panel
    macros = re.sub(r"\\newenvironment\{Shaded\}\{[^\n]*\}\{[^\n]*\}", r"\\newenvironment{Shaded}{\\begin{sfCode}}{\\end{sfCode}}", macros)
    macros = re.sub(r"\\renewenvironment\{Shaded\}\{[^\n]*\}\{[^\n]*\}", r"\\renewenvironment{Shaded}{\\begin{sfCode}}{\\end{sfCode}}", macros)
    macros = re.sub(r"\\usepackage\{framed\}\n", "", macros)
    macros = re.sub(r"\\definecolor\{shadecolor\}[^\n]*\n", "", macros)
    if "sfCode" not in macros:
        raise BuildError("could not map pandoc's Shaded environment to sfCode; pandoc output changed")
    return macros


def latex_main(cfg: Config, chapters: list[Chapter], has_bib: bool, has_index: bool) -> str:
    inputs = "\n".join(f"\\input{{chapters/{c.slug}}}" for c in chapters)
    lic = cfg.license_file.read_text(encoding="utf-8").replace("\r\n", "\n").strip().split("\n\n")
    copyright_line = next((p.strip() for p in lic if p.lower().startswith("copyright")), "")
    sha = cfg.git["sha"]
    keywords = "OpenFOAM, CFD, ORION, user guide"
    bib = ("\\usepackage[backend=biber,style=authoryear,maxcitenames=2,maxbibnames=6,uniquename=false,"
           "giveninits=true]{biblatex}\n\\addbibresource{bibliography.bib}\n") if has_bib else ""
    back = "\\backmatter\n"
    if has_bib:
        back += "\\printbibliography[heading=bibintoc,title={Bibliography}]\n"
    if has_index:
        back += "\\printindex\n"
    return rf"""%% ORION User Guide v{cfg.version}: stand-alone LaTeX source. Build with
%%   latexmk -xelatex main.tex        (see README.txt; needs XeLaTeX, biber, makeindex)
\documentclass[{cfg.paper}]{{orionguide}}
{bib}\input{{highlighting.tex}}
\renewcommand{{\guidetitle}}{{{tex_escape(cfg.title)}}}
\renewcommand{{\guidesubtitle}}{{{tex_escape(cfg.subtitle)}}}
\renewcommand{{\guideauthor}}{{{tex_escape(', '.join(cfg.authors))}}}
\renewcommand{{\guideversion}}{{{cfg.version}}}
\renewcommand{{\guidedate}}{{{cfg.git['date']}}}
\renewcommand{{\guidecommit}}{{{sha}}}
\renewcommand{{\guideCopyright}}{{{tex_escape(copyright_line.replace('(c)', '\u00a9'))}}}
\renewcommand{{\guideLicenseURL}}{{{cfg.repository}/blob/{cfg.edit_branch}/LICENSE}}
\hypersetup{{pdftitle={{{tex_escape(cfg.title)}}},pdfauthor={{{tex_escape(', '.join(cfg.authors))}}},
  pdfsubject={{{tex_escape(cfg.subtitle)}}},pdfkeywords={{{keywords}}},pdfcreator={{XeLaTeX (orionguide)}},
  pdflang={{en-GB}}}}
\begin{{document}}
\sfMakeTitle
\sfColophon
\frontmatter
\tableofcontents
\listoffigures
\listoftables
{inputs}
{back}\end{{document}}
"""


LATEXMKRC = r"""# latexmk configuration for the ORION User Guide bundle.
$pdf_mode = 5;                      # xelatex
$xelatex = 'xelatex -interaction=nonstopmode -halt-on-error -file-line-error %O %S';
$bibtex_use = 2;                    # run biber when the .bcf asks for it
add_cus_dep('idx', 'ind', 0, 'makeindex_run');
sub makeindex_run { my ($base) = @_; return system("makeindex -s orionguide.ist -o \"$base.ind\" \"$base.idx\""); }
"""

README_TXT = """ORION User Guide - LaTeX source bundle
===========================================

Build (TeX Live 2022 or newer with XeLaTeX, biber and makeindex):

    latexmk -xelatex main.tex

The result is main.pdf. Everything the document needs is in this folder: the book class
(orionguide.cls), the IBM Plex fonts (fonts/, SIL Open Font License 1.1, no system fonts
needed), the images (img/), the logos (brand/) and the bibliography (bibliography.bib).
Screenshots are the light-theme variants.

ORION and this guide are released under the MIT License (LICENSE.txt). OpenFOAM is a
separate GPL program, driven by ORION as an external process.
"""


def build_latex(cfg: Config, chapters: list[Chapter], facts: dict, toks: dict) -> pathlib.Path:
    require_tool("rsvg-convert", "Install librsvg2-bin (apt) to convert SVG figures for the PDF.")
    if LATEX_DIR.exists():
        shutil.rmtree(LATEX_DIR)
    LATEX_DIR.mkdir(parents=True)
    (LATEX_DIR / "chapters").mkdir()
    has_bib = bool(facts["cited"]) and cfg.bibliography.exists()
    blocks, api = content.resolve(cfg, chapters, "latex", with_refs_chapter=False, facts=facts)
    PROBLEMS.raise_if_any("content resolution (latex)")
    chunks = content.split_chapters(blocks)
    by = {c.slug: c for c in chapters}
    has_index = False
    ordered: list[Chapter] = []
    extra = ["--top-level-division=chapter"] + (["--biblatex"] if has_bib else [])
    for cid, chunk in chunks:
        tex = content.pandoc_render(chunk, api, "latex", extra)
        if "\\index{" in tex:
            has_index = True
        (LATEX_DIR / "chapters" / f"{cid}.tex").write_text(tex, encoding="utf-8")
        ordered.append(by[cid])

    (LATEX_DIR / "main.tex").write_text(latex_main(cfg, ordered, has_bib, has_index), encoding="utf-8")
    work = BUILD_DIR / "work" / "latex"
    work.mkdir(parents=True, exist_ok=True)
    (LATEX_DIR / "highlighting.tex").write_text(highlighting_tex(work), encoding="utf-8")
    for f in ("orionguide.cls", "orionguide.ist"):
        shutil.copy2(SITE_DIR / "latex" / f, LATEX_DIR / f)
    if has_bib:
        shutil.copy2(cfg.bibliography, LATEX_DIR / "bibliography.bib")
    (LATEX_DIR / "latexmkrc").write_text(LATEXMKRC, encoding="utf-8")
    (LATEX_DIR / "README.txt").write_text(README_TXT, encoding="utf-8")
    shutil.copy2(cfg.license_file, LATEX_DIR / "LICENSE.txt")

    fonts = LATEX_DIR / "fonts"
    fonts.mkdir()
    for name in PLEX_FILES:
        src = PLEX_DIR / name
        if not src.exists():
            raise BuildError(f"{src} not found: install the IBM Plex fonts (apt install fonts-ibm-plex)")
        shutil.copy2(src, fonts / name)
    shutil.copy2(SITE_DIR / "static/fonts/licenses/IBMPlex-OFL.txt", fonts / "IBMPlex-OFL.txt")

    brand = LATEX_DIR / "brand"
    brand.mkdir()
    for svg, pdf in (("benny-light.svg", "benny-light.pdf"), ("mark-light.svg", "mark.pdf"),
                     ("logo-light.svg", "logo-light.pdf")):
        run(["rsvg-convert", "-f", "pdf", "-o", str(brand / pdf), str(SITE_DIR / "static/img" / svg)])

    dist.DIST.mkdir(parents=True, exist_ok=True)
    zpath = dist.DIST / dist.LATEX_NAME
    dist.zip_tree(LATEX_DIR, zpath, prefix="ORION-User-Guide-latex/")
    log(f"latex bundle: {len(list((LATEX_DIR / 'chapters').glob('*.tex')))} chapter file(s), zip {zpath.stat().st_size / 1048576:.1f} MB")
    return zpath


def build_pdf(cfg: Config) -> pathlib.Path:
    for tool, hint in (("xelatex", "apt install texlive-xetex texlive-latex-extra texlive-fonts-recommended texlive-science"),
                       ("latexmk", "apt install latexmk"), ("biber", "apt install biber"),
                       ("makeindex", "apt install texlive-binaries")):
        require_tool(tool, f"Install it for the PDF build ({hint}).")
    work = PDF_DIR / "work"
    if PDF_DIR.exists():
        shutil.rmtree(PDF_DIR)
    shutil.copytree(LATEX_DIR, work)
    env = {"FORCE_SOURCE_DATE": "1"}
    p = run(["git", "log", "-1", "--format=%ct"], cwd=REPO_ROOT, check=False)
    if p.returncode == 0 and p.stdout.strip():
        env["SOURCE_DATE_EPOCH"] = p.stdout.strip()
    log("compiling the PDF (latexmk -xelatex) ...")
    proc = run(["latexmk", "-xelatex", "-interaction=nonstopmode", "-halt-on-error", "-file-line-error", "main.tex"],
               cwd=work, env=env, check=False)
    (PDF_DIR / "latexmk.log").write_text(proc.stdout + "\n" + proc.stderr, encoding="utf-8")
    pdf = work / "main.pdf"
    if proc.returncode != 0 or not pdf.exists():
        tail = "\n".join((proc.stdout + proc.stderr).splitlines()[-40:])
        raise BuildError(f"LaTeX failed (full log: {PDF_DIR / 'latexmk.log'}):\n{tail}")
    out = PDF_DIR / "ORION-User-Guide.pdf"
    shutil.copy2(pdf, out)
    shutil.copy2(work / "main.log", PDF_DIR / "main.log")
    check_log(PDF_DIR / "main.log")
    dist.DIST.mkdir(parents=True, exist_ok=True)
    shutil.copy2(out, dist.DIST / dist.PDF_NAME)
    log(f"pdf: {out.relative_to(BUILD_DIR.parent)} ({out.stat().st_size / 1048576:.1f} MB)")
    return out


def check_log(logfile: pathlib.Path) -> None:
    """Report overfull boxes, undefined references and missing glyphs from the TeX log."""
    text = logfile.read_text(encoding="utf-8", errors="ignore")
    found = [(float(m.group(1)), m.group(2)) for m in
             re.finditer(r"Overfull \\hbox \(([\d.]+)pt too wide\) (in paragraph|in alignment|detected)", text)]
    overfull = [o for o, _ in found]
    # a wide *paragraph* line really runs into the margin; boxes TeX measures inside tables and
    # display math ("in alignment", "detected at line") are reported as one warning (checked on the pages)
    bad = [o for o, kind in found if o > 10 and kind == "in paragraph"]
    boxes = [o for o, kind in found if o > 10 and kind != "in paragraph"]
    if boxes:
        PROBLEMS.warn(f"LaTeX: {len(boxes)} wide box(es) inside tables or display math (largest {max(boxes):.0f}pt); "
                      f"see {logfile.name}")
    undefined = re.findall(r"(?:Reference|Citation) `([^']+)' on page \d+ undefined", text)
    missing = set(re.findall(r"Missing character: There is no (.+?) in font", text))
    log(f"tex log: {len(overfull)} overfull hbox(es) ({len(bad)} wider than 10pt), "
        f"{len(undefined)} undefined reference(s), {len(missing)} missing glyph(s)")
    for u in sorted(set(undefined)):
        PROBLEMS.error(f"LaTeX: undefined reference/citation '{u}'")
    for o in bad:
        PROBLEMS.error(f"LaTeX: overfull hbox of {o}pt (text running into the margin); see {logfile.name}")
    for m in sorted(missing):
        PROBLEMS.warn(f"LaTeX: missing glyph {m}")
