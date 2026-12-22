"""Fail the build if the output carries personal data (public repository)."""
from __future__ import annotations

import getpass
import pathlib
import re

from .common import PROBLEMS, REPO_ROOT, log, run

TEXT_SUFFIXES = {".html", ".css", ".js", ".json", ".xml", ".txt", ".tex", ".bib", ".svg", ".cls",
                 ".sty", ".yaml", ".yml", ".md", ".cfg", ".log", ".toc", ".aux", ".out", ".idx", ".ind", ".bbl"}
EMAIL = re.compile(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}")
HOME = re.compile(r"(/home/[A-Za-z0-9._-]+|/root(?:/|\b)|/Users/[A-Za-z0-9._ -]+|[A-Za-z]:\\Users\\[A-Za-z0-9._ -]+)")
# Generic placeholder user names that appear in documentation examples are not personal data.
PLACEHOLDER_USERS = {"you", "me", "user", "username", "name", "yourname", "your-name", "someone", "jane",
                     "john", "engineer", "example", "public", "default"}
# Tool identities a git config may carry; they name no person.
GENERIC_IDENTITIES = {"claude", "github-actions", "github actions", "runner", "root", "user"}
ALLOWED_EMAILS = ("noreply@anthropic.com", "noreply@github.com")


def _needles() -> list[str]:
    out = []
    try:
        u = getpass.getuser()
        if u and u not in ("root", "runner", "user", "ubuntu", "build"):
            out.append(u)
    except Exception:
        pass
    for key in ("user.name", "user.email"):
        p = run(["git", "config", key], cwd=REPO_ROOT, check=False)
        if p.returncode == 0 and p.stdout.strip():
            val = p.stdout.strip()
            if val.lower() not in GENERIC_IDENTITIES:
                out.append(val)
    return out


def scan(artifacts: dict[str, pathlib.Path]) -> None:
    needles = _needles()
    checked = 0
    for name, root in artifacts.items():
        files = [root] if root.is_file() else sorted(root.rglob("*"))
        for f in files:
            if not f.is_file() or f.suffix.lower() not in TEXT_SUFFIXES or f.suffix == ".log":
                continue
            text = f.read_text(encoding="utf-8", errors="ignore")
            checked += 1
            rel = f.relative_to(root.parent) if root.is_dir() else f.name
            for m in EMAIL.finditer(text):
                if m.group(0).lower() not in ALLOWED_EMAILS and not m.group(0).lower().endswith(("@2x.png", "@2x.webp")):
                    PROBLEMS.error(f"personal data: e-mail address '{m.group(0)}' in {rel}")
            for m in HOME.finditer(text):
                who = re.split(r"[\\/]", m.group(0).rstrip("\\/"))[-1].lower()
                if who in PLACEHOLDER_USERS:
                    continue
                PROBLEMS.error(f"personal data: home-directory path '{m.group(0)}' in {rel}")
            for n in needles:
                if n and n in text:
                    PROBLEMS.error(f"personal data: '{n}' (local user name / git identity) in {rel}")
    log(f"personal-data scan: {checked} text files clean" if not PROBLEMS.errors else "personal-data scan: FAILED")
