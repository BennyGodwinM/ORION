#!/usr/bin/env python3
"""Builds the downloadable example ZIPs from the folders next to this script.

    python3 docs/examples/package.py

Output: docs/user-guide/site/static/downloads/orion-example-<name>.zip (fixed timestamps, so the
same inputs give the same bytes). Each ZIP unpacks into one folder named like the ZIP.
"""
import pathlib, zipfile

HERE = pathlib.Path(__file__).resolve().parent
OUT = HERE.parent / "user-guide" / "site" / "static" / "downloads"
EXAMPLES = {"airfoil-polar": "orion-example-airfoil-polar", "quickstart-wing-box": "orion-example-quickstart",
            "finite-wing": "orion-example-finite-wing"}
STAMP = (2026, 12, 22, 0, 0, 0)

OUT.mkdir(parents=True, exist_ok=True)
for folder, name in EXAMPLES.items():
    target = OUT / f"{name}.zip"
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as z:
        for path in sorted((HERE / folder).rglob("*")):
            if path.is_file():
                info = zipfile.ZipInfo(f"{name}/{path.relative_to(HERE / folder).as_posix()}", STAMP)
                info.external_attr = (0o755 if path.suffix in (".sh",) else 0o644) << 16
                info.compress_type = zipfile.ZIP_DEFLATED
                z.writestr(info, path.read_bytes())
    print(target.relative_to(HERE.parent.parent), target.stat().st_size, "bytes")
