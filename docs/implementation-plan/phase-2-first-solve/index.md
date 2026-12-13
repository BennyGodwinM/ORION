# Phase 2: First Solve

| Epic | Name | Dependencies |
|------|------|--------------|
| 5SBgt9C | [Geometry Import & Preparation](epic-5SBgt9C-geometry-import.md) | mVeMcNZ |
| REIorbV | [Mesh Generation & Quality Gate](epic-REIorbV-mesh-generation.md) | 5SBgt9C |
| OD4mavv | [Case Setup Wizard](epic-OD4mavv-case-setup-wizard.md) | REIorbV |
| YptOlU9 | [Run Control & Monitoring](epic-YptOlU9-run-control.md) | OD4mavv |
| jNF7Dy7 | [Post-Processing](epic-jNF7Dy7-post-processing.md) | YptOlU9 |
| cWg5k62 | [Geometry, Mesh & Run Depth](epic-cWg5k62-geometry-mesh-and-run-depth.md) | 5SBgt9C, REIorbV, YptOlU9 |
| QS1WSmb | [Results Depth — Derived Fields & Force Breakdown](epic-QS1WSmb-results-depth.md) | jNF7Dy7 |
| 5VCJdAl | [Settings > OpenFOAM — Choosing the OpenFOAM Installation](epic-5VCJdAl-openfoam-settings.md) | REIorbV, YptOlU9, KbcEj8T |
| wrFr73e | [Mesh Resolution — Base Cell Size, Surface Levels & Refinement Zones](epic-wrFr73e-mesh-resolution.md) | REIorbV, 5SBgt9C, cWg5k62 |
| KkBQccl | [Force & Moment References — Moment Centre, Density, Axes](epic-KkBQccl-force-moment-references.md) | OD4mavv, cWg5k62, QS1WSmb |
| hjPfSiw | [Distance Refinement Shells — Graded Cell Size Outward from the Surface](epic-hjPfSiw-distance-refinement-shells.md) | wrFr73e |
