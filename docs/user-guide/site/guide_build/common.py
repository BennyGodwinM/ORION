"""Shared helpers: paths, error collection, subprocess wrappers, config loading."""
from __future__ import annotations

import dataclasses
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tomllib
from typing import Any

import yaml

GUIDE_DIR = pathlib.Path(__file__).resolve().parents[2]  # docs/user-guide
REPO_ROOT = GUIDE_DIR.parents[1]
SITE_DIR = GUIDE_DIR / "site"
SRC_DIR = GUIDE_DIR / "src"
BUILD_DIR = GUIDE_DIR / "_build"
PLACEHOLDER_DIR = BUILD_DIR / "placeholders"  # generated stand-ins for screenshots not yet captured
THEME_RS = REPO_ROOT / "crates" / "app" / "src" / "theme.rs"
BRAND_MD = REPO_ROOT / "docs" / "design" / "brand.md"


class BuildError(Exception):
    """A fatal build problem (printed, then exit code 1)."""


class Problems:
    """Collects every problem so one run reports them all, then fails once."""

    def __init__(self) -> None:
        self.errors: list[str] = []
        self.warnings: list[str] = []

    def error(self, msg: str) -> None:
        self.errors.append(msg)
        print(f"ERROR: {msg}", file=sys.stderr)

    def warn(self, msg: str) -> None:
        self.warnings.append(msg)
        print(f"warning: {msg}", file=sys.stderr)

    def raise_if_any(self, stage: str) -> None:
        if self.errors:
            raise BuildError(f"{len(self.errors)} error(s) in {stage}; build failed")


PROBLEMS = Problems()


def asset(rel: str) -> pathlib.Path:
    """Path of a chapter asset (`img/...`): the real file in src/, else a generated placeholder."""
    real = SRC_DIR / rel
    return real if real.is_file() else PLACEHOLDER_DIR / rel


def log(msg: str) -> None:
    print(f"[guide] {msg}", flush=True)


def run(cmd: list[str], *, cwd: pathlib.Path | None = None, input_text: str | None = None,
        env: dict[str, str] | None = None, check: bool = True) -> subprocess.CompletedProcess:
    full_env = dict(os.environ)
    if env:
        full_env.update(env)
    try:
        proc = subprocess.run(cmd, cwd=cwd, input=input_text, env=full_env, text=True,
                              capture_output=True, encoding="utf-8")
    except FileNotFoundError as exc:
        raise BuildError(f"required program not found: {cmd[0]} ({exc})") from exc
    if check and proc.returncode != 0:
        raise BuildError(
            f"command failed ({proc.returncode}): {' '.join(cmd[:6])} ...\n{proc.stderr.strip()}")
    return proc


def require_tool(name: str, hint: str) -> str:
    path = shutil.which(name)
    if not path:
        raise BuildError(f"'{name}' is required but not installed. {hint}")
    return path


def workspace_version() -> str:
    data = tomllib.loads((REPO_ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    try:
        return data["workspace"]["package"]["version"]
    except KeyError as exc:
        raise BuildError("Cargo.toml has no [workspace.package] version") from exc


def git_info() -> dict[str, str]:
    """Commit hash and date, used for reproducible 'built from' stamps."""
    info = {"sha": "unknown", "date": ""}
    try:
        sha = run(["git", "rev-parse", "--short=9", "HEAD"], cwd=REPO_ROOT, check=False)
        if sha.returncode == 0:
            info["sha"] = sha.stdout.strip()
        date = run(["git", "log", "-1", "--format=%cs"], cwd=REPO_ROOT, check=False)
        if date.returncode == 0:
            info["date"] = date.stdout.strip()
    except BuildError:
        pass
    if not info["date"]:
        import datetime
        info["date"] = datetime.date.today().isoformat()
    return info


@dataclasses.dataclass
class Chapter:
    """One chapter of the book (a source file, or a generated back-matter page)."""
    slug: str
    title_md: str           # title as Markdown (front matter `title:`)
    file: str | None        # file name under src/, None when generated
    path: pathlib.Path
    part_index: int | None  # index into Config.parts, None for front/back matter
    kind: str               # "front" | "chapter" | "appendix" | "back"
    generated: bool = False
    summary: str = ""
    status: str = ""
    number: str = ""        # filled by the content stage: "3", "A", ""
    title_plain: str = ""
    blocks: list[Any] = dataclasses.field(default_factory=list)
    html: str = ""
    page: str = ""
    title_html: str = ""
    edit_url: str | None = None
    api_version: list[int] = dataclasses.field(default_factory=lambda: [1, 23, 1])

    @property
    def label(self) -> str:
        if self.kind == "chapter" and self.number:
            return f"Chapter {self.number}"
        if self.kind == "appendix" and self.number:
            return f"Appendix {self.number}"
        return ""


@dataclasses.dataclass
class Part:
    title: str
    number: str  # roman numeral
    chapters: list[Chapter] = dataclasses.field(default_factory=list)


@dataclasses.dataclass
class Config:
    title: str
    subtitle: str
    description: str
    version: str
    authors: list[str]
    repository: str
    edit_branch: str
    site_url: str
    license_file: pathlib.Path
    bibliography: pathlib.Path
    paper: str
    parts: list[Part]
    front: list[Chapter]
    appendices: list[Chapter]
    versions: list[dict[str, str]]
    git: dict[str, str]
    raw: dict[str, Any]

    def all_chapters(self) -> list[Chapter]:
        out = list(self.front)
        for part in self.parts:
            out.extend(part.chapters)
        out.extend(self.appendices)
        return out


def roman(n: int) -> str:
    vals = [(10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")]
    out = ""
    for v, s in vals:
        while n >= v:
            out += s
            n -= v
    return out


def _slug_from_file(name: str) -> str:
    stem = pathlib.Path(name).stem
    slug = re.sub(r"^\d+[-_]*", "", stem) or stem
    return re.sub(r"[^a-zA-Z0-9]+", "-", slug).strip("-").lower()


def read_front_matter(path: pathlib.Path) -> tuple[dict[str, Any], str]:
    text = path.read_text(encoding="utf-8")
    m = re.match(r"\A---\s*\n(.*?)\n(?:---|\.\.\.)\s*\n", text, re.S)
    if not m:
        return {}, text
    meta = yaml.safe_load(m.group(1)) or {}
    return meta, text[m.end():]


def load_config() -> Config:
    path = GUIDE_DIR / "guide.yaml"
    if not path.exists():
        raise BuildError(f"{path} not found")
    raw = yaml.safe_load(path.read_text(encoding="utf-8")) or {}
    for key in ("title", "authors", "parts"):
        if key not in raw:
            raise BuildError(f"guide.yaml: missing required key '{key}'")

    seen_slugs: set[str] = set()

    def make_chapter(entry: Any, part_index: int | None, kind: str) -> Chapter | None:
        if isinstance(entry, str):
            entry = {"file": entry}
        fname = entry["file"]
        ckind = "appendix" if entry.get("appendix") else kind
        fpath = SRC_DIR / fname
        if not fpath.exists():
            PROBLEMS.error(f"guide.yaml lists chapter '{fname}' but {fpath.relative_to(REPO_ROOT)} "
                           f"does not exist")
            return None
        meta, _ = read_front_matter(fpath)
        title = meta.get("title")
        if not title:
            PROBLEMS.error(f"{fname}: YAML front matter must have a non-empty `title:`")
            return None
        slug = entry.get("slug") or _slug_from_file(fname)
        if slug in seen_slugs:
            PROBLEMS.error(f"{fname}: duplicate chapter slug '{slug}'")
        seen_slugs.add(slug)
        return Chapter(slug=slug, title_md=str(title), file=fname, path=fpath, part_index=part_index,
                       kind=ckind, summary=str(meta.get("summary", "")).strip(),
                       status=str(meta.get("status", "")).strip().upper(),
                       page=f"{slug}.html")

    front = [c for e in raw.get("front", []) or [] if (c := make_chapter(e, None, "front"))]
    parts: list[Part] = []
    appendices: list[Chapter] = []
    for i, p in enumerate(raw["parts"]):
        part = Part(title=p["title"], number=roman(i + 1))
        for e in p.get("chapters", []) or []:
            ch = make_chapter(e, i, "chapter")
            if ch is None:
                continue
            (appendices if ch.kind == "appendix" else part.chapters).append(ch)
        parts.append(part)
    for e in raw.get("appendices", []) or []:
        ch = make_chapter(e, None, "appendix")
        if ch:
            appendices.append(ch)

    listed = {c.file for c in front} | {c.file for p in parts for c in p.chapters} | \
             {c.file for c in appendices}
    for f in sorted(SRC_DIR.glob("*.md")):
        if f.name not in listed and f.name != "README.md":
            PROBLEMS.warn(f"src/{f.name} exists but is not listed in guide.yaml (not built)")

    repo = raw.get("repository", "").rstrip("/")
    return Config(
        title=raw["title"],
        subtitle=raw.get("subtitle", ""),
        description=raw.get("description", ""),
        version=workspace_version(),
        authors=list(raw["authors"]),
        repository=repo,
        edit_branch=raw.get("edit_branch", "develop"),
        site_url=os.environ.get("GUIDE_SITE_URL", raw.get("site_url", "")).rstrip("/") + "/"
        if (os.environ.get("GUIDE_SITE_URL") or raw.get("site_url")) else "",
        license_file=(GUIDE_DIR / raw.get("license_file", "../../LICENSE")).resolve(),
        bibliography=GUIDE_DIR / raw.get("bibliography", "bibliography.bib"),
        paper=raw.get("paper", "a4paper"),
        parts=parts, front=front, appendices=appendices,
        versions=raw.get("versions") or [{"version": workspace_version(), "label": "latest"}],
        git=git_info(), raw=raw,
    )


def json_dump(obj: Any, path: pathlib.Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(obj, ensure_ascii=False), encoding="utf-8")
