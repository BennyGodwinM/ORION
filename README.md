# ORION Pages site branch

This branch is the published site at https://bennygodwinm.github.io/ORION/. It shares no history with `develop` or `main`.

- Root: the built ORION user guide, committed by `.github/workflows/user-guide.yml` on every push to `develop` (do not edit by hand).
- `gantt/`: the project Gantt chart (below), served at `/gantt/`. The guide publish step leaves `gantt/` and this README alone.

Gantt files (all under `gantt/`):

- `index.html` – the self-contained page (data embedded), `data.json` – the same data raw
- `tools/build_gantt.py` – generator (Python 3 stdlib + the `gh` CLI), `tools/template.html` – page template
- `annotations.json` – curated key events, `threads.json` – current work items (both optional)

Refresh:

```bash
git clone https://github.com/BennyGodwinM/ORION.git sf     # any clone with origin/develop
cd gantt && python3 tools/build_gantt.py --repo ../sf
git commit -am "chore(gantt): refresh" && git push
```

Pages source: Settings > Pages > Deploy from a branch > this branch, folder `/ (root)`.
