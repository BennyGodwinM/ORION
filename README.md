# StokesFOAM project Gantt chart (GitHub Pages site branch)

This branch holds only the static Gantt page. It shares no history with `develop` or `main`.

- `index.html` – the self-contained page (data embedded), `data.json` – the same data raw
- `tools/build_gantt.py` – generator (Python 3 stdlib + the `gh` CLI), `tools/template.html` – page template
- `annotations.json` – curated key events, `threads.json` – current work items (both optional)

Refresh:

```bash
git clone https://github.com/BennyGodwinM/StokesFOAM.git sf     # any clone with origin/develop
python3 tools/build_gantt.py --repo sf
git commit -am "chore(gantt): refresh" && git push
```

Pages source: Settings > Pages > Deploy from a branch > this branch, folder `/ (root)`.
