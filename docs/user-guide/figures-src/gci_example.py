"""Grid Convergence Index, as implemented in the numerical-trust crate (gci.rs).

Follows Celik et al. (2008). Meshes are ordered fine (1), medium (2), coarse (3).
Run:  python3 gci_example.py          prints every number quoted in chapter 15
      python3 gci_example.py --svg    also writes ../src/img/figures/gci-convergence.svg
"""
import math
import sys

FS = 1.25  # SAFETY_FACTOR_THREE_GRID


def gci(counts, values, dim, fs=FS):
    n1, n2, n3 = counts
    p1, p2, p3 = values
    h = [n ** (-1.0 / dim) for n in counts]
    r21, r32 = h[1] / h[0], h[2] / h[1]
    e21, e32 = p2 - p1, p3 - p2
    ratio = e32 / e21
    s = math.copysign(1.0, ratio)
    ln_ratio = math.log(abs(ratio))
    p = abs(ln_ratio / math.log(r21))
    iters = 0
    for iters in range(1, 501):
        q = math.log((r21 ** p - s) / (r32 ** p - s))
        nxt = abs((ln_ratio + q) / math.log(r21))
        done = abs(nxt - p) < 1e-12
        p = nxt
        if done:
            break
    r21p, r32p = r21 ** p, r32 ** p
    phi_ext = (r21p * p1 - p2) / (r21p - 1.0)
    ea21 = abs((p1 - p2) / p1)
    eext21 = abs((phi_ext - p1) / phi_ext)
    g21 = fs * ea21 / (r21p - 1.0)
    ea32 = abs((p2 - p3) / p2)
    g32 = fs * ea32 / (r32p - 1.0)
    return dict(h=h, r21=r21, r32=r32, e21=e21, e32=e32, ratio=ratio, s=s, p=p, iters=iters,
                phi_ext=phi_ext, ea21=ea21, eext21=eext21, gci21=g21, gci32=g32,
                asym=g32 / (r21p * g21), r21p=r21p, r32p=r32p, osc=s < 0)


# --- the worked example of chapter 15: drag coefficient on three 3D meshes -------------
EXAMPLE = dict(counts=(1_986_420, 702_845, 247_312), values=(0.32460, 0.32920, 0.33910), dim=3)
# --- the published example of Celik et al. (2008), Table 1, first column ---------------
CELIK = dict(counts=(18_000, 8_000, 4_500), values=(6.063, 5.972, 5.863), dim=2)


def show(name, case):
    r = gci(case["counts"], case["values"], case["dim"])
    print(f"== {name} ==")
    print("N          :", case["counts"], " d =", case["dim"])
    print("phi        :", case["values"])
    print("h = N^(-1/d):", ["%.6e" % x for x in r["h"]])
    print(f"r21 = {r['r21']:.4f}  r32 = {r['r32']:.4f}")
    print(f"eps21 = {r['e21']:+.5f}  eps32 = {r['e32']:+.5f}  ratio = {r['ratio']:.4f}  s = {r['s']:+.0f}")
    print(f"p = {r['p']:.4f}  (fixed point, {r['iters']} iterations)")
    print(f"r21^p = {r['r21p']:.4f}  r32^p = {r['r32p']:.4f}")
    print(f"phi_ext21 = {r['phi_ext']:.5f}")
    print(f"e_a21 = {100*r['ea21']:.3f} %   e_ext21 = {100*r['eext21']:.3f} %")
    print(f"GCI_fine21 = {100*r['gci21']:.3f} %   GCI_32 = {100*r['gci32']:.3f} %")
    print(f"asymptotic ratio GCI32/(r21^p GCI21) = {r['asym']:.4f}")
    return r


def svg(r, case, path):
    """phi against h (relative to the fine mesh), with the fitted curve phi_ext + C h^p."""
    from figlib import fig
    vals = case["values"]
    xs = [1.0, r["r21"], r["r21"] * r["r32"]]
    phi_ext, p = r["phi_ext"], r["p"]
    C = vals[0] - phi_ext
    W, H = 680, 420
    L, R, T, B = 78, 24, 36, 64
    xmax = 2.9
    ymin, ymax = 0.316, 0.343

    def X(x):
        return L + (W - L - R) * x / xmax

    def Y(y):
        return T + (H - T - B) * (ymax - y) / (ymax - ymin)

    out = []
    out.append(f'<rect x="{L}" y="{T}" width="{W-L-R}" height="{H-T-B}" class="thin"/>')
    for yv in [0.32, 0.325, 0.33, 0.335, 0.34]:
        out.append(f'<line x1="{L}" x2="{W-R}" y1="{Y(yv):.1f}" y2="{Y(yv):.1f}" class="grid"/>')
        out.append(f'<text x="{L-8}" y="{Y(yv)+4:.1f}" text-anchor="end" class="s">{yv:.3f}</text>')
    for xv in [0, 0.5, 1.0, 1.5, 2.0, 2.5]:
        out.append(f'<line x1="{X(xv):.1f}" x2="{X(xv):.1f}" y1="{T}" y2="{H-B}" class="grid"/>')
        out.append(f'<text x="{X(xv):.1f}" y="{H-B+18}" text-anchor="middle" class="s">{xv:g}</text>')
    out.append(f'<text x="{(L+W-R)/2:.0f}" y="{H-14}" text-anchor="middle">cell size h relative to the fine mesh, h = N^(-1/3)</text>')
    out.append(f'<text transform="translate(18 {(T+H-B)/2:.0f}) rotate(-90)" text-anchor="middle">drag coefficient C_D</text>')
    pts = []
    n = 90
    for i in range(n + 1):
        x = xmax * i / n
        pts.append(f"{X(x):.1f},{Y(phi_ext + C * x ** p):.1f}")
    out.append(f'<polyline points="{" ".join(pts)}" class="acc dash"/>')
    out.append(f'<circle cx="{X(0):.1f}" cy="{Y(phi_ext):.1f}" r="6" class="acc"/>')
    out.append(f'<text x="{X(0)+12:.1f}" y="{Y(phi_ext)-12:.1f}">extrapolated, h → 0: {phi_ext:.4f}</text>')
    half = r["gci21"] * vals[0]
    out.append(f'<line x1="{X(1):.1f}" x2="{X(1):.1f}" y1="{Y(vals[0]-half):.1f}" y2="{Y(vals[0]+half):.1f}" class="acc acc3"/>')
    for yy in (vals[0] - half, vals[0] + half):
        out.append(f'<line x1="{X(1)-6:.1f}" x2="{X(1)+6:.1f}" y1="{Y(yy):.1f}" y2="{Y(yy):.1f}" class="acc acc3"/>')
    names = ["fine", "medium", "coarse"]
    for xv, yv, nm, cnt in zip(xs, vals, names, case["counts"]):
        out.append(f'<circle cx="{X(xv):.1f}" cy="{Y(yv):.1f}" r="5" fill="currentColor"/>')
        out.append(f'<text x="{X(xv)+12:.1f}" y="{Y(yv)+22:.1f}">{nm}: {yv:.4f}</text>')
        out.append(f'<text x="{X(xv)+12:.1f}" y="{Y(yv)+36:.1f}" class="s">{cnt:,} cells</text>')
    out.append(f'<text x="{X(1)+12:.1f}" y="{Y(vals[0]-half)+4:.1f}">± GCI = ± {100*r["gci21"]:.2f} %</text>')
    out.append(f'<text x="{L+10}" y="{T+20}" class="b">observed order p = {p:.2f}   r21 = {r["r21"]:.3f}   r32 = {r["r32"]:.3f}</text>')
    fig("gci-convergence", W, H, "Grid convergence of the drag coefficient on three meshes",
        "Drag coefficient plotted against relative cell size h. Three computed points lie on a fitted curve of observed order p; extrapolating the curve to zero cell size gives a Richardson value, and a bar at the fine mesh shows the grid convergence index.",
        "\n".join(out))


if __name__ == "__main__":
    r = show("worked example (chapter 15)", EXAMPLE)
    print()
    show("Celik et al. 2008 published example", CELIK)
    if "--svg" in sys.argv:
        svg(r, EXAMPLE, None)
