# StokesFOAM visual identity (Benny brand)

The app, the user guide site, the PDF and the screenshots share one identity: a quiet, editorial
technical-journal look with confident blue accents. This file is the single source for tokens.
App tokens live in `crates/app/src/theme.rs`; the guide's CSS custom properties are generated from
the same values.

## Colour

| Token | Dark (default) | Light |
| --- | --- | --- |
| Background | `#08090A` | `#FFFFFF` |
| Surface | `#0F1114` | `#F6F7F9` |
| Border / hairline | `#1C1F24` | `#E3E5E9` |
| Text | `#E8EAED` | `#0B0C0E` |
| Muted text | `#8A9099` | `#5B6068` |
| Blue text and links | `#6FA8FF` | `#1F5FD0` |
| Blue fill (text on it: `#08090A` dark / `#FFFFFF` light) | `#4C8DFF` | `#2F6FEB` |
| Amber highlight (text / fill) | `#F5A524` | `#A85F00` / `#E0900A` |

Chart categorical order (filled, bold) — dark: `#5B9BFF` `#F5A524` `#2CC4A8` `#F0674E` `#9B87F5`;
light: `#2F6FEB` `#E0900A` `#139C84` `#D8492F` `#7A63DB`.

Blue is the main accent (label tags, links, primary buttons, key lines); amber highlights one key
number or callout; neither goes into long body text. Status colours (error, warning) stay as the
app's existing accessible tokens, always paired with text and an icon.

## Type

- Name wordmark: Instrument Sans 700, letter-spacing -0.025em, "Benny" in normal case, only for the
  name (About window, guide title page, footer signature).
- Big titles: IBM Plex Serif 500. Body and subheads: IBM Plex Sans (400 / 600). Labels, data, code,
  dates, numbers in tables, paths: IBM Plex Mono. Equations: IBM Plex Sans.
- Scale: title 30 px, section 20–24, subhead 15, body 14, label 11 (uppercase mono, letter-spaced,
  blue) above a serif title. Line height 1.45. Sentence case body.
- Fonts are bundled with the app and the site (SIL OFL; ship the licence texts). No CDN, no network.

## Shape and layout

Compact and information-dense; hairline rules and spacing instead of boxes and heavy cards.
8 px radius for controls, 12 px for frames and cards, pill tags with a 1 px border. No heavy
shadows or gradients. Narrow reading columns for text, wide margins, numbered figures.

## Identity elements on every output

Mono label tag at the top of each section or page (`SECTION 2`, `FIG 1.2`); footer with the small
name wordmark, a mono date and page/figure number; figures and tables numbered `FIG n.n` /
`TBL n.n` with a caption; sources and assumptions in a footnote under figures and calculations;
status tags (`DRAFT`, `REV A`, `VERIFIED`) where they fit.

## Motion

Expressive but quick: fade-and-rise on entrance, bars and areas grow, buttons lift on hover,
0.09–0.28 s. Everything respects reduced motion (OS setting, app setting,
`STOKESFOAM_REDUCE_MOTION=1`, `prefers-reduced-motion`). Docs and print: no motion.

## Voice

Technical, clean, descriptive; the most information in the fewest words. Short sentences, precise
terms, no filler or hype ("simply", "just", "easy" never). Define a symbol once, then reuse it.
Show worked steps, not only answers. Units: SI first (this is CFD), US customary equivalents in
parentheses for key quantities in the user guide; the app's SI/Imperial switch is unchanged.

## Checks before delivering

Contrast (4.5:1 text, 3:1 large marks and UI), palette and font audit, render and look at it,
tone read-through. The app's existing contrast tests (`theme.rs`) must keep passing with the new
tokens.

## Icons

One icon set, ORION's own, drawn as vectors by `crates/app/src/widgets/tool_button.rs` (MIT, as
the rest of ORION). Every icon is designed on a 24-unit grid and drawn 16 points square with one
1.5-point stroke. Colours come from the theme tokens. No emoji, symbol-font character or raster
picture is used as an icon; the ORION mark (window icon, `.exe` icon, installer, top bar) is the
product's identity and not part of the set.

The 12 common actions of UIX-31 and the symbol of each. A button or menu item inside the window
that offers one of them shows that symbol before its label. The Windows menu bar is drawn by the
system and shows text only.

| Action | Icon | Symbol |
| --- | --- | --- |
| new | `New` | page with a plus |
| open | `Open` | folder |
| save | `Save` | floppy disk |
| undo | `Undo` | arrow turning left |
| redo | `Redo` | arrow turning right |
| run | `Run` | play triangle |
| pause | `Pause` | two bars |
| stop | `Stop` | square |
| delete | `Delete` | bin |
| search | `Search` | magnifying glass |
| settings | `Settings` | gear |
| help | `Help` | question mark in a circle |

UIX-31 and A.4 of the requirements list different sets of 12. This table follows the requirement
UIX-31; A.4 names zoom to fit, import and export in place of new, pause and help. Those three
have text buttons only today.
