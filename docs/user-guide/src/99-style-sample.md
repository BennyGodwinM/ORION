---
title: Authoring reference
status: REV A
summary: How to write a chapter - file layout, Markdown conventions, figures, cross-references, callouts, math, code, citations and the index. This page is also the style guide.
---

This chapter is a working sample of every feature the guide's build system supports, and the
style guide for the people writing it. Each feature is shown as the source you type, followed by
the result. If you are about to write a chapter, read [Chapter structure](#sec:style-structure) and
[Voice and style](#sec:style-voice), then copy the pieces you need.

::: tip
Build the guide locally while you write: `python3 docs/user-guide/build.py --html --serve`, then
open the address it prints. The build stops with a message naming the file whenever an image,
cross-reference, link or citation cannot be resolved.
:::

# Chapter structure {#sec:style-structure}

Every chapter is one Markdown file in `docs/user-guide/src/`, named `NN-slug.md` (the number
orders the files in a directory listing; the order in the book is set by `guide.yaml`). The file
starts with YAML front matter:

```yaml
---
title: Geometry import and repair
summary: One sentence for search results and social previews.
---
```

The `title` becomes the chapter heading, so **do not** write a `#` heading for it. Inside the
file, `#` starts a *section* (numbered 3.1), `##` a subsection (3.1.1) and `###` a sub-subsection.
Number headings are added by the build; never type numbers into headings.

Give a heading an explicit identifier, `# Meshing {#sec:meshing}`, when other pages link to it.
Headings without one get a stable identifier made from the chapter and the heading text.

## Voice and style {#sec:style-voice}

Write to one reader ("you"), in the present tense, in short sentences. Name controls exactly as they
appear on screen, in *italics*: *Mesh > Run snappyHexMesh*. Say what to do before explaining why.
Prefer a worked sentence to an abstract one: "set the end time to 0.05 s", not "configure the
temporal extent". Spell out an abbreviation the first time it appears in a chapter.

Every statement of a number needs its unit. Keep a figure's meaning in the text as well as in the
picture: a reader using a screen reader receives the caption and the alternative text, not the
image.

# Figures and screenshots {#sec:style-figures}

A figure is an image in a paragraph of its own, with a caption in the brackets and an identifier
in braces:

```markdown
![The Geometry screen with a repaired model loaded.](img/screens/s01-geometry-populated-dark.png){#fig:s01-populated width=90% fig-alt="The Geometry screen: the model tree on the left, the repaired model in the viewport, the repair report below." source="Case: cylinder-2d, v0.1.0"}
```

The caption is required and the build refuses a figure without one. `fig-alt` is the longer
description for people who cannot see the image; when you leave it out, the caption is used. Add
`source="..."` to print a mono *Source:* line under the caption for the case, data or assumptions
behind the picture. Captions are labelled FIG 1.1 in the guide.
Refer to a figure with `@fig:s01-populated`, which becomes a numbered link such as
[@fig:style-screenshot]. Figures are numbered per chapter.

Screenshots are stored as `img/screens/<screen>-<state>-<theme>.png`, once for the dark and once for
the light theme. In the web edition the page shows the one matching the reader's theme (and changes
when they switch it); in the PDF the build always uses the `-light` variant. Write the path of either
variant in the Markdown; the build finds the other.

![A sample screenshot, shown in the reader's theme: this is a stand-in drawn to the application's palette, not a real screen.](img/screens/style-sample-demo-dark.png){#fig:style-screenshot width=80% fig-alt="A mock application window with a workflow bar across the top, a model tree on the left, a dark viewport containing a grey cylinder, and a status bar." source="Mock-up drawn to the brand palette for this guide"}

Diagrams are drawn as SVG and stored in `img/figures/`. Use the palette variables of the guide
(`currentColor` for lines and text, the brand blue `#2F6FEB` for emphasis) so the drawing reads in
both themes, and give it a `<title>`. The PDF build converts the SVG to PDF.

![The path from a case on disk to a solver run, drawn as an SVG diagram.](img/figures/style-sample-pipeline.svg){#fig:style-pipeline width=100% fig-alt="Four boxes joined by arrows: Case, Mesh check, Solver, Results."}

# Callouts {#sec:style-callouts}

Use a fenced div. There are seven kinds; give any of them a custom title with `title=`.

~~~~markdown
::: warning
Overwriting a case deletes its `0/` fields. Export the case first.
:::

::: {.example title="A custom title"}
Anything that is a self-contained example worth setting apart.
:::
~~~~

::: note
**Note** is for information that is true but easy to miss.
:::

::: tip
**Tip** is for a faster or safer way of doing something.
:::

::: important
**Important** is for something the reader must not skip.
:::

::: warning
**Warning** is for something that can lose work or produce wrong results.
:::

::: danger
**Danger** is for an action that cannot be undone.
:::

::: example
**Example** shows a complete, small instance of what the surrounding text describes.
:::

::: {.seealso title="Related reading"}
**See also** points to another chapter, for example [Chapter structure](#sec:style-structure).
:::

# Cross-references and links {#sec:style-xref}

Four kinds of target can be referenced by prefix: `@fig:id` (figures), `@tbl:id` (tables), `@eq:id`
(equations), `@sec:id` (headings with an identifier) and `@ch:slug` (a chapter, by its file slug).
The build numbers them and turns each into a link, as in "see @tbl:style-callouts, @eq:style-reynolds
and @sec:style-figures, or the whole of @ch:preface". Write `[-@fig:id]` for the bare number.
An unresolved reference stops the build.

Link to another chapter with a relative Markdown link, `[the preface](00-preface.md)`, or to a
heading in it with `[text](00-preface.md#sec:conventions)`. Both work in the web edition and the PDF.
Link to an external page with a normal URL; it is marked as external in the web edition.

# Tables {#sec:style-tables}

Tables use pipe syntax, with the caption on the line after and an identifier in braces.

```markdown
| Kind      | Colour | Use                    |
|:----------|:-------|:-----------------------|
| Note      | blue   | Neutral information    |

Table: Callout kinds and the colour each is drawn with. {#tbl:style-callouts}
```

| Kind | Colour | Use |
|:-----|:-------|:----|
| Note, Tip | blue | Information, shortcuts |
| Important | amber | Things the reader must not skip |
| Warning | `warn` | Risk of lost work or wrong results |
| Danger | `error` | Irreversible actions |
| Example, See also | neutral | Self-contained examples, pointers |

Table: Callout kinds and the colour each is drawn with. {#tbl:style-callouts}

Keep tables narrow enough for a phone: three or four columns. A wider table scrolls sideways in the
web edition and is set in a smaller type in the PDF.

# Mathematics {#sec:style-math}

Inline math sits between single dollar signs, $Re = \rho U L / \mu$, and display math between
double dollar signs. Add `{#eq:id}` after a display equation to number and label it:

```markdown
$$ Re = \frac{\rho U L}{\mu} $$ {#eq:style-reynolds}
```

$$ Re = \frac{\rho U L}{\mu} $$ {#eq:style-reynolds}

For several aligned lines use the `aligned` environment, which the build passes to both the web
renderer and LaTeX unchanged. The incompressible momentum and continuity equations are:

$$
\begin{aligned}
\frac{\partial \mathbf{u}}{\partial t} + (\mathbf{u}\cdot\nabla)\mathbf{u}
  &= -\frac{1}{\rho}\nabla p + \nu \nabla^2 \mathbf{u} + \mathbf{f}, \\
\nabla\cdot\mathbf{u} &= 0 .
\end{aligned}
$$ {#eq:style-ns}

@eq:style-ns is the system the solvers in Part III discretise; the first line balances
local acceleration, convection, pressure, viscous diffusion and body force.

# Code {#sec:style-code}

Fenced code blocks always name a language, so they are highlighted and labelled. Every block in the
web edition has a *Copy* button.

```cpp
// system/controlDict - write results every 0.01 s of simulated time
application     simpleFoam;
endTime         0.05;
writeControl    adjustableRunTime;
writeInterval   0.01;
```

```python
import subprocess

def run_solver(case: str) -> int:
    """Run the solver in a case directory and return its exit code."""
    return subprocess.run(["simpleFoam", "-case", case], check=False).returncode
```

```powershell
orion --version
```

Use `inline code` for file names, dictionary keys, values and anything the reader types. Show shell
sessions without a prompt character so that *Copy* gives a runnable command. Keyboard shortcuts are
written [Ctrl]{.kbd}+[S]{.kbd}.

# Footnotes, citations and index terms {#sec:style-refs}

A footnote[^fn-sample] is written with `[^name]` and defined anywhere in the file. A citation is
written `[@key]` against an entry in `bibliography.bib`: grid-convergence practice follows
Roache [-@roache1998], and the finite-volume method is treated in depth in [@ferziger2020, ch. 4].
The bibliography is generated at the end of the book; a key that is not in the file stops the build.

Mark a term for the index by wrapping it: the [mesh quality]{.idx} checks, the
[Courant number]{.idx}, the [grid convergence index]{.idx}. The term appears in the generated index
with a link back to this place. Use `[text]{.idx term="entry!sub-entry"}` to file it under a different
entry or beneath another one: [GCI]{.idx term="grid convergence index!abbreviation"}.

Definitions (a glossary) use the definition-list syntax:

Courant number
:   The ratio of the distance a signal travels in one time step to the cell size.

Residual
:   The imbalance left in an equation after the solver's latest iteration.

[^fn-sample]: Footnotes appear at the foot of the page in the PDF and at the end of the chapter in the web edition.

# Status tags {#sec:style-status}

Add `status: DRAFT`, `status: REV A` or `status: VERIFIED` to a chapter's front matter to show a status
tag beside its chapter label (this chapter is `REV A`). Use `DRAFT` while a chapter is being written,
`REV A`, `REV B`, ... once reviewed, and `VERIFIED` only when every worked number has been reproduced
in the application.

# Accessibility checklist {#sec:style-a11y}

1. Every image has a caption and, where the picture carries information the text does not, a `fig-alt`.
2. Colour is never the only carrier of meaning: say "the red cells" *and* describe where they are.
3. Link text makes sense on its own: "see the meshing chapter", never "click here".
4. Tables have a header row and a caption.
5. Headings are not skipped: a `##` always sits under a `#`.

# Building and checking {#sec:style-build}

The build command takes one or more of `--html`, `--latex`, `--pdf` or `--all`. It exits non-zero
and names the file when it finds a missing image, an unresolved cross-reference, a chapter listed in
`guide.yaml` but absent, a broken internal link, a figure without a caption or a citation key that
is not in the bibliography. Run it before you push; the same checks run in the repository's CI.
