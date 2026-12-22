#!/usr/bin/env python3
"""ORION User Guide build.

    python3 docs/user-guide/build.py [--html] [--latex] [--pdf] [--all] [--serve] [--check-contrast]

Outputs go to docs/user-guide/_build/{html,latex,pdf,dist}/ (gitignored). The build exits non-zero
and names the offending file for: a missing image, an unresolved cross-reference, a chapter listed
in guide.yaml but absent, a broken internal link, a figure without caption/alt text, an unknown
citation key, a colour pair below its WCAG contrast threshold, or personal data in the output.
"""
from __future__ import annotations

import argparse
import os
import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE / "site"))

from guide_build import tokens  # noqa: E402
from guide_build.common import (BUILD_DIR, PROBLEMS, BuildError, load_config, log,  # noqa: E402
                                require_tool)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--html", action="store_true", help="build the web site (_build/html)")
    ap.add_argument("--latex", action="store_true", help="build the LaTeX bundle (_build/latex + zip)")
    ap.add_argument("--pdf", action="store_true", help="build the PDF (implies --latex)")
    ap.add_argument("--all", action="store_true", help="html + latex + pdf")
    ap.add_argument("--serve", action="store_true", help="serve _build/html locally after building")
    ap.add_argument("--port", type=int, default=8000, help="port for --serve (default 8000)")
    ap.add_argument("--check-contrast", action="store_true", help="print the colour-contrast table and exit")
    ap.add_argument("--strict-images", action="store_true",
                    help="fail on a missing screenshot instead of drawing a placeholder (use for releases)")
    ap.add_argument("--clean", action="store_true", help="delete _build first")
    args = ap.parse_args(argv)
    if args.strict_images:
        os.environ["GUIDE_STRICT_IMAGES"] = "1"

    try:
        toks = tokens.parse_brand()
        report, failures = tokens.check_all(toks)
        if args.check_contrast:
            print("\n".join(report))
            print(f"\n{len(failures)} failing pair(s)")
            return 1 if failures else 0
        for f in failures:
            PROBLEMS.error(f"contrast: {f}")
        PROBLEMS.raise_if_any("design-token contrast check")

        want_pdf = args.pdf or args.all
        want_latex = args.latex or want_pdf or args.all
        want_html = args.html or args.all or args.serve or not (args.latex or args.pdf)

        if args.clean and BUILD_DIR.exists():
            import shutil
            shutil.rmtree(BUILD_DIR)
        BUILD_DIR.mkdir(exist_ok=True)

        require_tool("pandoc", "Install pandoc >= 3.1 (https://pandoc.org/installing.html).")
        from guide_build import content, htmlsite, latexsite, dist, leaks

        cfg = load_config()
        PROBLEMS.raise_if_any("guide.yaml")
        log(f"ORION User Guide v{cfg.version}: "
            f"{len(cfg.front) + sum(len(p.chapters) for p in cfg.parts) + len(cfg.appendices)} source chapter(s)")

        chapters = content.prepare_chapters(cfg, need_bib=True)
        PROBLEMS.raise_if_any("chapter conversion")
        facts = content.validate(cfg, chapters)
        PROBLEMS.raise_if_any("content validation")

        artifacts: dict[str, pathlib.Path] = {}
        if want_latex:
            artifacts["latex"] = latexsite.build_latex(cfg, chapters, facts, toks)
        if want_pdf:
            artifacts["pdf"] = latexsite.build_pdf(cfg)
        if want_html:
            downloads = {k: v for k, v in artifacts.items()}
            # a --html-only run still links downloads built earlier
            for key, p in dist.existing_downloads().items():
                downloads.setdefault(key, p)
            out = htmlsite.build_html(cfg, chapters, facts, toks, downloads)
            htmlsite.check_site(cfg)
            artifacts["html"] = out
        PROBLEMS.raise_if_any("build")
        dist.package(cfg, artifacts)
        leaks.scan(artifacts)
        PROBLEMS.raise_if_any("personal-data scan")

        log("build complete: " + ", ".join(f"{k} -> {v.relative_to(HERE)}" for k, v in artifacts.items()))
        if PROBLEMS.warnings:
            log(f"{len(PROBLEMS.warnings)} warning(s)")
        if args.serve and "html" in artifacts:
            dist.serve(artifacts["html"], args.port)
        return 0
    except BuildError as exc:
        print(f"\nBUILD FAILED: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
