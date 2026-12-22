# ORION User Guide

The source of the ORION user guide and the build system that turns it into a web site, a
PDF book and a LaTeX bundle. The published site is
<https://bennygodwinm.github.io/ORION/>.

One command builds everything from the Markdown chapters:

```bash
python3 docs/user-guide/build.py --all      # run from the repository root
```

## Quick start

```bash
pip install -r docs/user-guide/requirements.txt
python3 docs/user-guide/build.py --html --serve     # build the site and preview it on http://127.0.0.1:8000/
python3 docs/user-guide/build.py --pdf              # the PDF (also builds the LaTeX bundle)
python3 docs/user-guide/build.py --all              # site + LaTeX bundle + PDF + downloadable zips
```

| Flag | What it does |
| --- | --- |
| `--html` | Builds the site into `_build/html/` (the default when no format is given). |
| `--latex` | Builds the stand-alone LaTeX bundle into `_build/latex/`. |
| `--pdf` | Compiles the PDF into `_build/pdf/` (implies `--latex`). |
| `--all` | HTML, LaTeX and PDF. The site then links the PDF and the LaTeX zip as downloads. |
| `--serve [--port N]` | Serves `_build/html/` locally after the build. |
| `--strict-images` | A missing screenshot fails the build instead of drawing a placeholder. Use it for releases. |
| `--check-contrast` | Prints the colour-contrast table of the design tokens and exits. |
| `--clean` | Deletes `_build/` first. |

The build **fails with a non-zero exit code** and a message naming the file when it finds: a missing
image (screenshots excepted, see below), an unresolved cross-reference or citation, a chapter listed in
`guide.yaml` that does not exist, a broken internal link or fragment, a figure without a caption or alt
text, a duplicate identifier, a colour pair below WCAG contrast, or personal data in the output.
Warnings (a placeholder screenshot, a pandoc warning) do not fail it; the total is printed at the end.

### Prerequisites

| Tool | Needed for | Notes |
| --- | --- | --- |
| Python 3.10+ and `pip install -r requirements.txt` | everything | PyYAML, Jinja2, BeautifulSoup, Pillow |
| pandoc 3.1 or newer | everything | The Lua filters rely on pandoc 3.1 behaviour |
| XeLaTeX, latexmk, biber, makeindex | `--pdf` | Debian/Ubuntu: `texlive-xetex texlive-latex-extra texlive-fonts-recommended texlive-science texlive-bibtex-extra biber latexmk` |
| `rsvg-convert` | `--latex`, `--pdf` | `librsvg2-bin`; converts the SVG figures and logos to PDF |
| IBM Plex TTFs | `--latex`, `--pdf` | Debian/Ubuntu: `fonts-ibm-plex`. They are bundled into the LaTeX zip so it compiles stand-alone |
| `zip` | `--all` | for the download bundles |

The HTML build needs only Python and pandoc. The guide works fully offline and never makes a network
request at build time or at view time (INT-22, VER-22): fonts are bundled, there is no CDN, no analytics.

## Outputs

| Path | Content |
| --- | --- |
| `_build/html/` | The site. Self-contained and relocatable: every link is relative, it works from `file://` and from any sub-path. |
| `_build/latex/` | The LaTeX bundle: `main.tex`, one `.tex` per chapter, the class `orionguide.cls`, fonts, images, `bibliography.bib`, `latexmkrc`. `latexmk -xelatex main.tex` inside it makes the PDF. |
| `_build/pdf/ORION-User-Guide.pdf` | The book. It uses the light theme and the `-light` screenshots. |
| `_build/dist/` | `ORION-User-Guide.pdf`, `ORION-User-Guide-latex.zip` and `ORION-User-Guide-site.zip`, the files attached to workflow runs and releases. |

`_build/` is git-ignored.

## The authoring contract

```text
docs/user-guide/
  guide.yaml          metadata and the ORDERED chapter list, grouped in Parts
  bibliography.bib    BibTeX; cite with [@key]
  src/NN-slug.md      one chapter per file
  src/img/screens/    <screen>-<state>-<theme>.png   (theme is dark or light; supply both)
  src/img/figures/    SVG diagrams
  site/               the build system and the site design (templates, CSS, JS, fonts, filters, LaTeX class)
  build.py            the one entry point
```

* **Chapters.** Each file starts with YAML front matter containing `title:` (optionally `summary:` and
  `status: DRAFT | REV A | VERIFIED`). The chapter title is taken from `title:`; a leading `# Heading`
  that repeats it is dropped and its `{#id}` kept as an alias, so `@sec:id` and `@ch:id` resolve to the
  chapter. Inside the file `#` is not used for the title; `##` starts a section, `###` a subsection.
  Numbers are added by the build.
* **`guide.yaml`.** `title`, `subtitle`, `authors`, `repository`, `edit_branch`, `site_url`,
  `license_file`, `bibliography`, `paper`, `front` (unnumbered front matter), `parts` (the five Parts and
  their chapter files in reading order) and `appendices`. The version is **not** set there: it is read from
  the workspace `Cargo.toml`. To add a chapter, create the file and append it to its Part.
* **Figures.** `![Caption](img/screens/s01-geometry-populated-dark.png){#fig:s01-populated width=90%}`.
  The caption is required; add `fig-alt="..."` for a longer description and `source="..."` to print a
  mono "Source:" line. Give the `-dark` path; the build finds the `-light` twin. The site shows the one
  matching the reader's theme, the PDF uses `-light`. SVG figures are inlined and should use
  `currentColor`.
* **Screenshots not captured yet.** A missing `img/screens/*-dark|light.png` is replaced by a labelled
  placeholder image and one warning. It is never written into `src/`. `--strict-images` (used for release
  tags in CI) turns it back into an error.
* **Cross-references.** `@fig:id`, `@tbl:id`, `@eq:id`, `@sec:id`, `@ch:slug` (`[-@fig:id]` for the bare
  number). The syntax is the one used by pandoc-crossref and the build resolves it itself with its own Lua
  filter, so pandoc-crossref does not have to be installed. Tables take `: Caption {#tbl:id}` after the
  table; a table without a caption (for example one inside a numbered list) is left unnumbered.
* **Callouts.** `::: note|tip|important|warning|danger|example|seealso`, optionally `{title="..."}`.
* **Index terms, math, code, citations.** `[term]{.idx}`, `$...$` and `$$...$$ {#eq:id}`, fenced code with
  a language, `[@key]`. The "Authoring reference" chapter
  (`src/99-style-sample.md`), shows every feature in source and result and is the authors' style guide.
* **Links** to another chapter use a relative Markdown link (`[text](03-quickstart.md)`) and become the
  right page in HTML and a cross-reference in the PDF.

## Design

The look follows the owner's brand (`docs/design/brand.md`): dark-first (`#08090A`), light available and
selected automatically from the OS, a three-way toggle in the header, IBM Plex Serif titles, IBM Plex Sans
body, IBM Plex Mono labels and code, a mono uppercase blue label above each heading ("CHAPTER 3",
"SECTION 3.2"), `FIG n.n` / `TBL n.n` captions, 8 and 12 px radii, hairline rules. The colour tokens are
read from `brand.md` at build time by `site/guide_build/tokens.py`, which derives the rest, checks every
text and control pair against WCAG 2.2 (4.5:1 body, 3:1 UI) and fails the build on a miss. The PDF uses
the light palette. Motion (fade-and-rise on scroll, button lift) is off under `prefers-reduced-motion`
and in print. Keyboard: every control is reachable, `/` opens search, focus is always visible.

* Fonts are in `site/static/fonts/` (IBM Plex Sans, Serif and Mono and Instrument Sans, all SIL OFL 1.1,
  licences in `site/static/fonts/licenses/`). The Plex files are the unmodified `@fontsource` subsets
  because Plex has a Reserved Font Name. `site/tools/fetch_fonts.py` documents where they came from.
* The logo and the "Benny" wordmark are generated by `site/tools/make_logo.py` (the wordmark's glyphs
  are outlined from Instrument Sans 700).
* The LaTeX class is `site/latex/orionguide.cls` and is copied into the bundle.

## Configuration

* **One place for the address.** `site_url` in `guide.yaml` (`https://bennygodwinm.github.io/ORION/`)
  is used only for the canonical URL, `sitemap.xml`, `robots.txt` and the 404 page. Override it for one
  build with `GUIDE_SITE_URL=https://example.org/guide/ python3 docs/user-guide/build.py --html`.
  Leave it empty to omit those files. Every other link is relative.
* **Versions.** The header has a version switcher. Add archived versions to `versions:` in `guide.yaml`
  (`- {version: "0.1.0", label: latest}`).
* **Licence.** The footer links to the repository `LICENSE` (MIT) and the build generates a "Licence"
  appendix from it; the page also notes that OpenFOAM is a separate GPL program driven as an external
  process.
* **Personal data.** The repository is public, so the build scans every output text file and fails on an
  e-mail address, a home-directory path or the local user or git identity. Generic placeholders such as
  `C:\Users\you` are allowed.

## Continuous integration and publishing

`.github/workflows/user-guide.yml` builds the guide on a Linux runner.

| Event | What happens |
| --- | --- |
| Pull request touching `docs/user-guide/**` | Builds the HTML site and uploads it as the workflow artifact `user-guide-html`. Nothing is published. |
| Push to `develop` | The same build, then the built site is committed to the Pages branch (`GUIDE_PAGES_BRANCH` in the workflow) at the branch root. `gantt/` and the branch `README.md` on that branch are kept. |
| Manual run with `pdf` ticked | Also builds the PDF and the LaTeX bundle as the artifact `user-guide-downloads` (slow: installs TeX Live). |

**GitHub Pages.** The live address is <https://bennygodwinm.github.io/ORION/>. Pages is set to "Deploy from a
branch", the Pages branch, folder `/ (root)`, so the guide is at the root and the project Gantt chart is at
`/gantt/`. The Gantt refresh runs from the `gantt/` folder of that branch
(`cd gantt && python3 tools/build_gantt.py --repo <ORION clone>`). To publish by hand, build with
`python3 docs/user-guide/build.py --html`, copy `_build/html/*` into the root of the Pages branch (leave `gantt/`),
and push.

## Maintainers

* `python3 docs/user-guide/build.py --check-contrast` shows the token contrast table.
* To change the brand colours, edit `docs/design/brand.md`; the site, the PDF and the placeholders follow.
* `site/templates/` (Jinja2), `site/static/css/guide.css`, `site/static/js/guide.js` and
  `site/filters/*.lua` hold the site design and the pandoc filters. `site/guide_build/` is the Python
  build package.
