# ORION brand assets

<img src="orion-mark.svg" alt="ORION mark" width="96"> <img src="orion-wordmark-dark.svg" alt="ORION wordmark" width="300">

The mark is a jet climbing to the upper right inside a plot panel, trailing its wingtip
vortex wakes (orange) through the freestream streamlines (grey). The tile, panel, colours
and wordmark follow the family style of the AVIDES and ALDER logos.

| File | Use |
| --- | --- |
| `orion-mark.svg` | The mark, 64 x 64 viewBox; source for icons of 48 px and up |
| `orion-mark-small.svg` | Bolder mark for 16–32 px (no inner panel, thicker strokes) |
| `orion-wordmark-dark.svg` | Mark + wordmark on dark backgrounds (light text) |
| `orion-wordmark-light.svg` | Mark + wordmark on light backgrounds (dark text) |
| `icons/orion-<size>.png` | 16, 32 (small mark), 48, 64, 128, 256, 512, 1024 px |
| `icons/orion.ico` | Windows icon (16–256 px); embedded in `orion.exe` by `crates/app/build.rs` |

The app window and taskbar icon is `icons/orion-256.png`, embedded with `include_bytes!`
in `crates/app/src/gui.rs`.

## Colours

| Role | Hex |
| --- | --- |
| Tile | `#1b1b1b` |
| Panel | `#0a0a0a` (border `#3c3c3c`) |
| Aircraft | `#338ced` (20% fill) |
| Wingtip wakes | `#e76624` |
| Streamlines | `#3c3c3c` |
| Wordmark text | `#f2f2f2` on dark, `#0a0a0a` on light |

The wordmark is Liberation Sans Bold at 30 px with 3 px letter spacing, converted to
outlines, so no font needs to be installed to show it.
