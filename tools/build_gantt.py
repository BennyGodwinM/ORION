#!/usr/bin/env python3
"""Build the StokesFOAM project Gantt chart (index.html + data.json).

Repeatable: every run re-reads the planning docs from origin/develop and the live
GitHub state (PRs, issues, milestones) through the `gh api` REST CLI, then writes a
self-contained static page. No third-party Python packages.

Usage (from the root of the gh-pages-style site branch):
    python3 tools/build_gantt.py --repo /path/to/StokesFOAM [--threads threads.json]

Inputs kept on the site branch:
    annotations.json  curated timeline events (date, label, detail), optional
    threads.json      current work threads (title, state, updated), optional
"""
import argparse
import datetime as dt
import json
import os
import re
import subprocess
import sys
from collections import Counter, defaultdict

GH_REPO = "BennyGodwinM/StokesFOAM"
HERE = os.path.dirname(os.path.abspath(__file__))
SITE = os.path.dirname(HERE)


def gh(path):
    """GET a REST path, following page=N (per_page=100) until a short page."""
    out, page = [], 1
    while True:
        sep = "&" if "?" in path else "?"
        raw = subprocess.check_output(
            ["gh", "api", f"{path}{sep}per_page=100&page={page}"], text=True)
        data = json.loads(raw)
        if not isinstance(data, list):
            return data
        out.extend(data)
        if len(data) < 100:
            return out
        page += 1


def git(repo, *args):
    return subprocess.check_output(["git", "-C", repo, *args], text=True)


def show(repo, ref, path):
    try:
        return git(repo, "show", f"{ref}:{path}")
    except subprocess.CalledProcessError:
        return ""


def ls(repo, ref, path):
    try:
        return [l for l in git(repo, "ls-tree", "--name-only", f"{ref}:{path}").splitlines()]
    except subprocess.CalledProcessError:
        return []


def field(text, name):
    m = re.search(rf"^{name}:\s*(.*)$", text, re.M)
    v = m.group(1).strip() if m else ""
    return None if v in ("", "—", "-") else v


def bold_field(text, name):
    m = re.search(rf"^\*\*{name}:\*\*\s*(.*)$", text, re.M)
    return m.group(1).strip() if m else None


def parse_docs(repo, ref):
    plan = "docs/implementation-plan"
    # TOR titles from the feature files
    tors = {}
    for f in ls(repo, ref, "docs/requirements"):
        if not f.endswith(".feature.md"):
            continue
        area = f.split(".")[0]
        for m in re.finditer(r"^Scenario:\s*\[(TOR-\d\d-\w{7})\]\s*(.*)$",
                             show(repo, ref, f"docs/requirements/{f}"), re.M):
            tors[m.group(1)] = {"id": m.group(1), "title": m.group(2).strip(), "area": area}

    epics = []
    for phase_dir in sorted(d for d in ls(repo, ref, plan) if d.startswith("phase-")):
        idx = show(repo, ref, f"{plan}/{phase_dir}/index.md")
        pm = re.search(r"^# Phase (\w+):\s*(.*)$", idx, re.M)
        for m in re.finditer(r"^\|\s*(\w{7})\s*\|\s*\[(.*?)\]\((.*?)\)\s*\|\s*(.*?)\s*\|$", idx, re.M):
            eid, name, spec, deps = m.groups()
            st = show(repo, ref, f"{plan}/status/epic-{eid}.md")
            spec_txt = show(repo, ref, f"{plan}/{phase_dir}/{spec}")
            reqs = [r.strip() for r in (field(st, "requirements") or "").split(",") if r.strip()]
            verified = re.findall(r"^\s+(TOR-\d\d-\w{7}):\s*\w+", st, re.M)
            desc = ""
            dm = re.search(r"^## Description\s*\n+(.*?)\n\n", spec_txt, re.S | re.M)
            if dm:
                desc = " ".join(dm.group(1).split())
            epics.append({
                "id": eid, "name": name, "phase": pm.group(1) if pm else "?",
                "phase_name": pm.group(2).strip() if pm else "",
                "deps": [d.strip() for d in deps.split(",") if d.strip() not in ("—", "-", "")],
                "status": field(st, "status") or "Not Started",
                "owner": field(st, "owner"),
                "planned": bold_field(spec_txt, "Planned"),
                "implemented": field(st, "implemented"),
                "completed": field(st, "completed"),
                "requirements": reqs, "verified": verified,
                "description": desc[:600],
                "spec": f"https://github.com/{GH_REPO}/blob/develop/{plan}/{phase_dir}/{spec}",
            })

    # Traceability coverage summary (requirements per phase and priority)
    trace = show(repo, ref, "docs/traceability-table.md")
    phases = []
    sec = trace.split("### 7.1", 1)[-1].split("###", 1)[0]
    for m in re.finditer(r"^\|\s*(\w+)\s*\|\s*([^|*]+?)\s*\|\s*(\d+)\s*\|\s*(\d+)\s*\|\s*(\d+)\s*\|\s*(\d+)\s*\|$", sec, re.M):
        phases.append({"phase": m.group(1), "name": m.group(2), "p0": int(m.group(3)),
                       "p1": int(m.group(4)), "p2": int(m.group(5)), "total": int(m.group(6))})
    # Requirement IDs per phase/priority, with the table's own status column
    rows = re.findall(r"^\|\s*([A-Z]{3}-\d+[a-z]?)\s*\|\s*(P\d)\s*\|\s*(\w+)\s*\|[^|]*\|[^|]*\|\s*([^|]+?)\s*\|$", trace, re.M)
    trace_status = Counter(r[3] for r in rows)
    families = defaultdict(Counter)
    for rid, pri, ph, _ in rows:
        families[rid.split("-")[0]][pri] += 1
    return tors, epics, phases, {"rows": len(rows), "status": dict(trace_status),
                                 "families": {k: dict(v) for k, v in sorted(families.items())}}


def classify(pr, epic_ids, issues):
    head, title = pr["head"], pr["title"]
    m = re.match(r"(feature|docs)/epic-(\w{7})", head) or re.search(r"[Ee]pic[ -](\w{7})\b", title)
    if m:
        eid = m.group(m.lastindex)
        if eid in epic_ids:
            return "epic", eid
    m = re.search(r"issue-(\d+)", head)
    if head.startswith("hotfix/"):
        return "hotfix", (int(m.group(1)) if m else None)
    if head.startswith("claude/"):
        return "mvp", None
    if head.startswith("docs/"):
        return "docs", (int(m.group(1)) if m else None)
    return "other", None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", required=True, help="local clone of StokesFOAM")
    ap.add_argument("--ref", default="origin/develop")
    ap.add_argument("--threads", default=os.path.join(SITE, "threads.json"))
    ap.add_argument("--no-fetch", action="store_true")
    a = ap.parse_args()

    if not a.no_fetch:
        subprocess.run(["git", "-C", a.repo, "fetch", "-q", "origin", "develop"], check=True)
    sha = git(a.repo, "rev-parse", "--short", a.ref).strip()
    tors, epics, phases, trace = parse_docs(a.repo, a.ref)
    epic_ids = {e["id"] for e in epics}

    R = f"repos/{GH_REPO}"
    raw_prs = gh(f"{R}/pulls?state=all")
    raw_issues = [i for i in gh(f"{R}/issues?state=all") if "pull_request" not in i]
    milestones = gh(f"{R}/milestones?state=all")

    issues = [{
        "number": i["number"], "title": i["title"], "state": i["state"],
        "created": i["created_at"], "closed": i["closed_at"], "url": i["html_url"],
        "milestone": (i.get("milestone") or {}).get("title"),
        "labels": [l["name"] for l in i.get("labels", [])],
    } for i in raw_issues]
    issue_by_no = {i["number"]: i for i in issues}

    prs = []
    for p in raw_prs:
        pr = {
            "number": p["number"], "title": p["title"], "url": p["html_url"],
            "created": p["created_at"], "merged": p["merged_at"], "closed": p["closed_at"],
            "draft": p["draft"], "base": p["base"]["ref"], "head": p["head"]["ref"],
            "author": p["user"]["login"],
            "state": "merged" if p["merged_at"] else ("open" if p["state"] == "open" else "closed"),
        }
        pr["kind"], ref = classify(pr, epic_ids, issue_by_no)
        if pr["kind"] == "epic":
            pr["epic"] = ref
        elif ref:
            pr["issue"] = ref
            if ref in issue_by_no:
                pr["milestone"] = issue_by_no[ref]["milestone"]
        # Landed on develop directly, or only into another branch (stacked PR)
        pr["landed"] = "develop" if p["merged_at"] and pr["base"] == "develop" else (
            "main" if p["merged_at"] and pr["base"] == "main" else (pr["base"] if p["merged_at"] else None))
        prs.append(pr)
    prs.sort(key=lambda x: x["number"])

    # Epic dates from the GitHub epic issues and their PRs, so bars show real spans.
    for e in epics:
        e["issue"] = next((i for i in issues if re.search(rf"\b{e['id']}\b", i["title"])), None)
        e["prs"] = [p["number"] for p in prs if p.get("epic") == e["id"]]
        starts = [d for d in [e["planned"]] + [p["created"][:10] for p in prs if p.get("epic") == e["id"]] if d]
        e["start"] = min(starts) if starts else None
        ends = [d for d in [e["completed"]] + [(p["merged"] or "")[:10] for p in prs if p.get("epic") == e["id"]] if d]
        e["end"] = max(ends) if ends and e["status"] == "Complete" else None

    commits = Counter(git(a.repo, "log", a.ref, "--format=%cd", "--date=short").split())

    coverage = defaultdict(lambda: {"total": 0, "verified": 0, "assigned": 0, "complete_epic": 0})
    owner = {}
    for e in epics:
        for t in e["requirements"]:
            owner[t] = e
    for t, info in tors.items():
        c = coverage[info["area"]]
        c["total"] += 1
        if t in owner:
            c["assigned"] += 1
            if owner[t]["status"] == "Complete":
                c["complete_epic"] += 1
            if t in owner[t]["verified"]:
                c["verified"] += 1
        info["epic"] = owner[t]["id"] if t in owner else None

    def load(path):
        try:
            with open(path) as f:
                return json.load(f)
        except (OSError, ValueError):
            return []

    now = dt.datetime.now(dt.timezone.utc)
    data = {
        "generated": now.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "repo": GH_REPO, "develop_sha": sha,
        "epics": epics, "phases": phases, "trace": trace,
        "milestones": [{"number": m["number"], "title": m["title"], "state": m["state"],
                        "open": m["open_issues"], "closed": m["closed_issues"],
                        "url": m["html_url"], "due": m["due_on"]} for m in milestones],
        "prs": prs, "issues": issues,
        "tors": sorted(tors.values(), key=lambda t: t["id"]),
        "coverage": dict(sorted(coverage.items())),
        "commits": dict(sorted(commits.items())),
        "annotations": load(os.path.join(SITE, "annotations.json")),
        "threads": load(a.threads),
    }
    with open(os.path.join(SITE, "data.json"), "w") as f:
        json.dump(data, f, indent=1)
    with open(os.path.join(HERE, "template.html")) as f:
        tpl = f.read()
    blob = json.dumps(data, separators=(",", ":")).replace("</", "<\\/")
    with open(os.path.join(SITE, "index.html"), "w") as f:
        f.write(tpl.replace("/*__DATA__*/null", blob))
    print(f"built: {len(epics)} epics, {len(prs)} PRs, {len(issues)} issues, "
          f"{len(tors)} TORs, develop {sha}", file=sys.stderr)


if __name__ == "__main__":
    main()
