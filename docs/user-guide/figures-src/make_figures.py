"""Regenerates every figure of the User Guide into ../src/img/figures/.

    python3 make_figures.py

Plain Python 3, no third-party packages. The data behind the two plots comes from
worked_numbers.py / gci_example.py (the GCI plot) and from Spalding's law (the y+ plot).
"""
import figs_ch10_11 as a
import figs_ch12_13 as b
import figs_ch14_16 as c
import gci_example as g

if __name__ == "__main__":
    a.control_volume(); a.reynolds_regimes(); a.patch_roles(); a.reynolds_decomposition(); a.boundary_layer_yplus()
    for f in (b.snappy_stages, b.refinement_levels, b.quality_metrics, b.fv_cell, b.simple_loop, b.residual_history):
        f()
    for f in (c.force_axes, c.verification_validation, c.history_timeline, c.suppression_dependency, c.snapshot_store):
        f()
    r = g.gci(g.EXAMPLE["counts"], g.EXAMPLE["values"], g.EXAMPLE["dim"])
    g.svg(r, g.EXAMPLE, None)
