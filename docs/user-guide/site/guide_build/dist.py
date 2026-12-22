"""Distributable artifacts (_build/dist), the local preview server."""
from __future__ import annotations

import functools
import http.server
import pathlib
import socketserver
import zipfile

from .common import BUILD_DIR, Config, log

DIST = BUILD_DIR / "dist"
PDF_NAME = "ORION-User-Guide.pdf"
LATEX_NAME = "ORION-User-Guide-latex.zip"
SITE_NAME = "ORION-User-Guide-site.zip"


def existing_downloads() -> dict[str, pathlib.Path]:
    out = {}
    if (DIST / PDF_NAME).exists():
        out["pdf"] = DIST / PDF_NAME
    if (DIST / LATEX_NAME).exists():
        out["latex"] = DIST / LATEX_NAME
    return out


def zip_tree(src: pathlib.Path, dest: pathlib.Path, prefix: str = "") -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    if dest.exists():
        dest.unlink()
    with zipfile.ZipFile(dest, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for f in sorted(src.rglob("*")):
            if f.is_file():
                info = zipfile.ZipInfo.from_file(f, f"{prefix}{f.relative_to(src).as_posix()}")
                info.date_time = (2000, 1, 1, 0, 0, 0)  # reproducible archives
                info.compress_type = zipfile.ZIP_DEFLATED
                z.writestr(info, f.read_bytes())


def package(cfg: Config, artifacts: dict[str, pathlib.Path]) -> None:
    """Copy/zip everything shippable into _build/dist."""
    DIST.mkdir(parents=True, exist_ok=True)
    if "html" in artifacts:
        zip_tree(artifacts["html"], DIST / SITE_NAME, prefix="ORION-User-Guide-site/")
        log(f"dist/{SITE_NAME}: {(DIST / SITE_NAME).stat().st_size / 1048576:.1f} MB")


def serve(root: pathlib.Path, port: int) -> None:
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(root))
    socketserver.TCPServer.allow_reuse_address = True
    with socketserver.ThreadingTCPServer(("127.0.0.1", port), handler) as httpd:
        log(f"serving {root} at http://127.0.0.1:{port}/  (Ctrl+C to stop)")
        try:
            httpd.serve_forever()
        except KeyboardInterrupt:
            print()
