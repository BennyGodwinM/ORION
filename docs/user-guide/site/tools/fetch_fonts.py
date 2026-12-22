#!/usr/bin/env python3
"""Maintainer tool: reproduces how the committed web fonts were obtained.

All fonts are SIL OFL 1.1 and are served from the guide itself (no CDN). The woff2 files are the
unmodified Latin/Greek subsets published in the @fontsource npm packages (so the reserved font
name "Plex" is not used on a modified font). Licence texts are in static/fonts/licenses/.
For the LaTeX bundle the TrueType files come from the `fonts-ibm-plex` package (apt).

    python3 docs/user-guide/site/tools/fetch_fonts.py      # needs npm + network
"""
import pathlib
import shutil
import subprocess
import tempfile

OUT = pathlib.Path(__file__).resolve().parents[1] / "static" / "fonts"
WANT = {
    "ibm-plex-sans": {"latin-400-normal": "plex-sans-400", "latin-400-italic": "plex-sans-400i",
                      "latin-600-normal": "plex-sans-600", "latin-600-italic": "plex-sans-600i",
                      "greek-400-normal": "plex-sans-greek-400", "greek-400-italic": "plex-sans-greek-400i"},
    "ibm-plex-serif": {"latin-500-normal": "plex-serif-500"},
    "ibm-plex-mono": {"latin-400-normal": "plex-mono-400", "latin-400-italic": "plex-mono-400i",
                      "latin-500-normal": "plex-mono-500"},
}


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        for pkg, files in WANT.items():
            subprocess.run(["npm", "pack", f"@fontsource/{pkg}"], cwd=tmp, check=True, capture_output=True)
            tgz = next(pathlib.Path(tmp).glob(f"fontsource-{pkg}-*.tgz"))
            d = pathlib.Path(tmp) / pkg
            d.mkdir()
            subprocess.run(["tar", "xzf", str(tgz), "-C", str(d)], check=True)
            for src, dst in files.items():
                shutil.copy2(d / "package" / "files" / f"{pkg}-{src}.woff2", OUT / f"{dst}.woff2")


if __name__ == "__main__":
    main()
