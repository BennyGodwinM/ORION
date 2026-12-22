import math
from figlib import fig, t, line


def control_volume():
    b = []
    # streamlines
    for y0, y1, c in [(70, 60, 30), (120, 130, -20), (180, 170, 25), (235, 245, -25)]:
        b.append(f'<path class="thin" d="M30 {y0} C 200 {y0+c} 420 {y1-c} 690 {y1}" marker-end="url(#ar)"/>')
    b.append('<rect x="210" y="62" width="280" height="196" rx="3" class="tint"/>')
    b.append('<rect x="210" y="62" width="280" height="196" rx="3" class="acc dash"/>')
    b.append(t(222, 84, "control volume V", "b a"))
    b.append(t(222, 102, "surface S, fixed in space", "s"))
    # in/out
    b.append(line(150, 160, 208, 160, "acc", "acc"))
    b.append(t(150, 148, "mass in", "s", "middle"))
    b.append(line(492, 160, 560, 160, "acc", "acc"))
    b.append(t(528, 148, "mass out", "s", "middle"))
    # surface element
    b.append('<rect x="352" y="256" width="40" height="5" fill="currentColor"/>')
    b.append(line(372, 261, 372, 308, "ln", "end"))
    b.append(t(380, 306, "n", "b"))
    b.append(t(332, 270, "dA", "s", "end"))
    b.append(line(372, 258, 430, 290, "acc", "acc"))
    b.append(t(438, 298, "u", "a b"))
    b.append(t(300, 160, "∫ ρ dV  changes only if", "s", "middle"))
    b.append(t(350, 178, "more mass enters than leaves", "s", "middle"))
    b.append(t(30, 40, "Flow passes through a fixed region", "b"))
    return fig("control-volume", 720, 330, "Control volume with mass crossing its surface",
               "A fixed region V bounded by surface S sits in a flow. Mass enters through the left side and leaves through the right side. A surface element dA with outward unit normal n and local velocity u is marked on the lower boundary.",
               "\n".join(b))


def reynolds_regimes():
    # log axis Re 1e-2 .. 1e8, x from 40 to 720
    x0, x1 = 40, 720
    lo, hi = -2, 8

    def X(re):
        return x0 + (x1 - x0) * (math.log10(re) - lo) / (hi - lo)

    segs = [
        (1e-2, 1, "creeping (Stokes)", "no separation"),
        (1, 40, "steady", "attached eddies"),
        (40, 200, "laminar", "vortex street"),
        (200, 3e5, "subcritical", "laminar boundary layer, turbulent wake"),
        (3e5, 3.5e6, "critical", "drag crisis"),
        (3.5e6, 1e8, "supercritical", "turbulent boundary layer"),
    ]
    b = [t(40, 24, "Flow past a circular cylinder", "b")]
    y, h = 92, 54
    for i, (a, c, name, sub) in enumerate(segs):
        xa, xc = X(a), X(c)
        cls = "tint" if i == 0 else "grey"
        b.append(f'<rect x="{xa:.1f}" y="{y}" width="{xc-xa:.1f}" height="{h}" class="{cls}"/>')
        b.append(f'<rect x="{xa:.1f}" y="{y}" width="{xc-xa:.1f}" height="{h}" class="box"/>')
    b.append(t(X(0.1), y + 22, "creeping", "b", "middle"))
    b.append(t(X(0.1), y + 40, "(Stokes) flow", "s", "middle"))
    b.append(t(X(6.3), y + 22, "steady", "b", "middle"))
    b.append(t(X(6.3), y + 40, "twin eddies", "s", "middle"))
    b.append(t(X(1.5e4), y + 22, "subcritical", "b", "middle"))
    b.append(t(X(1.5e4), y + 40, "turbulent wake", "s", "middle"))
    b.append(t(X(1e6), y + 22, "critical", "b", "middle"))
    b.append(t(X(1e6), y + 40, "drag crisis", "s", "middle"))
    b.append(t(X(1.2e7), y + 22, "supercritical", "b", "middle"))
    b.append(t(X(1.2e7), y + 40, "turbulent BL", "s", "middle"))
    b.append(line(f"{X(90):.1f}", y, f"{X(90):.1f}", y - 8, "thin"))
    b.append(t(X(90), y - 12, "laminar shedding", "s", "middle"))
    # axis
    ya = y + h + 26
    b.append(line(x0, ya, x1, ya, "ln"))
    for e in range(lo, hi + 1):
        xv = X(10 ** e)
        b.append(line(f"{xv:.1f}", ya - 4, f"{xv:.1f}", ya + 4, "ln"))
        label = f"10<tspan baseline-shift=\"super\" font-size=\"9\">{e}</tspan>"
        b.append(t(f"{xv:.1f}", ya + 20, label, "s", "middle"))
    b.append(t((x0 + x1) / 2, ya + 44, "Reynolds number Re = U D / ν (log scale)", "", "middle"))
    # what StokesFOAM covers now
    b.append(line(f"{X(1e3):.1f}", y - 40, f"{X(1e8):.1f}", y - 40, "acc", "acc"))
    b.append(t(X(1e8), y - 46, "steady RANS (simpleFoam) is aimed at this turbulent end", "s", "end"))
    return fig("reynolds-regimes", 760, 250, "Flow regimes on a log Reynolds-number axis",
               "A horizontal bar divided into regimes for flow past a circular cylinder: creeping Stokes flow below Re of about 1, steady attached eddies up to about 40, laminar vortex shedding up to about 200, subcritical turbulent-wake flow up to about 300 thousand, the critical drag-crisis range to about 3.5 million and supercritical flow above. A line above the bar marks the turbulent end, where steady RANS is used.",
               "\n".join(b))


def patch_roles():
    b = []
    L, T, R, B = 60, 50, 480, 270
    b.append(f'<rect x="{L}" y="{T}" width="{R-L}" height="{B-T}" class="box dash"/>')
    # freestream top/bottom marks
    b.append(f'<line x1="{L}" y1="{T}" x2="{R}" y2="{T}" class="acc acc3"/>')
    b.append(f'<line x1="{L}" y1="{B}" x2="{R}" y2="{B}" class="acc acc3"/>')
    b.append(f'<line x1="{L}" y1="{T}" x2="{L}" y2="{B}" class="acc acc3"/>')
    b.append(f'<line x1="{R}" y1="{T}" x2="{R}" y2="{B}" class="acc acc3"/>')
    # body
    b.append('<path class="body" d="M190 160 C 215 128, 300 126, 380 156 C 300 176, 215 190, 190 160 Z"/>')
    # flow arrows
    for yy in (95, 160, 225):
        b.append(line(8, yy, 54, yy, "ln", "end"))
    for yy in (95, 160, 225):
        b.append(line(486, yy, 532, yy, "ln", "end"))
    b.append(t(60, 38, "Inlet side (flow in)", "s"))
    b.append(t(480, 38, "Outlet side", "s", "end"))
    b.append(t(285, 112, "Wall: the body surface", "b", "middle"))
    b.append(t(285, 210, "Fluid cells fill the space between", "s", "middle"))
    b.append(t(285, 226, "the body and the outer boundary", "s", "middle"))
    b.append(t(60, 296, "Outer boundary in the accent colour: one Freestream patch,", "s"))
    b.append(t(60, 311, "or Inlet / Outlet / symmetry patches when the mesh has them.", "s"))
    # table at right
    x = 560
    b.append(t(x, 56, "Boundary conditions written (steady RANS)", "b"))
    rows = [
        ("Inlet", "U fixedValue   p zeroGradient", "k, ε or ω fixedValue"),
        ("Outlet", "U zeroGradient   p fixedValue 0", "k, ε or ω inletOutlet"),
        ("Wall", "U noSlip   p zeroGradient", "wall functions on k, ε/ω, νt"),
        ("Freestream", "freestreamVelocity / freestreamPressure", "k, ε or ω inletOutlet"),
    ]
    y = 84
    for name, a, c in rows:
        b.append(t(x, y, name, "b a"))
        b.append(t(x, y + 16, a, "s"))
        b.append(t(x, y + 31, c, "s"))
        y += 58
    return fig("patch-roles", 960, 325, "Boundary patches and the conditions written for each role",
               "A rectangular fluid domain with a body inside. The outer boundary is highlighted and the body surface is the wall. A list to the right gives the velocity, pressure and turbulence boundary condition types the case writer uses for Inlet, Outlet, Wall and Freestream roles.",
               "\n".join(b))


def reynolds_decomposition():
    # deterministic synthetic velocity trace: mean + sum of sines
    n = 400
    W, H = 720, 300
    L, R, T, B = 60, 20, 30, 50
    mean = 10.0

    def u(i):
        tt = i / n * 10
        return mean + 0.9 * math.sin(2.3 * tt) + 0.55 * math.sin(7.1 * tt + 1) + 0.35 * math.sin(13.7 * tt + 2) \
            + 0.25 * math.sin(29.0 * tt + 0.3) + 0.15 * math.sin(53.0 * tt + 1.9)

    vals = [u(i) for i in range(n + 1)]
    m = sum(vals) / len(vals)

    def X(i):
        return L + (W - L - R) * i / n

    def Y(v):
        return T + (H - T - B) * (12.5 - v) / (12.5 - 7.5)

    b = []
    b.append(f'<rect x="{L}" y="{T}" width="{W-L-R}" height="{H-T-B}" class="thin"/>')
    for v in (8, 10, 12):
        b.append(line(L, f"{Y(v):.1f}", W - R, f"{Y(v):.1f}", "thin", None, ' stroke-opacity=".2"'))
        b.append(t(L - 8, f"{Y(v)+4:.1f}", f"{v}", "s", "end"))
    pts = " ".join(f"{X(i):.1f},{Y(v):.1f}" for i, v in enumerate(vals))
    b.append(f'<polyline points="{pts}" fill="none" stroke="currentColor" stroke-width="1.4"/>')
    b.append(f'<line x1="{L}" x2="{W-R}" y1="{Y(m):.1f}" y2="{Y(m):.1f}" class="acc dash" stroke-width="2.5"/>')
    # fluctuation callout
    i0 = 150
    b.append(line(X(i0), f"{Y(m):.1f}", X(i0), f"{Y(vals[i0]):.1f}", "acc", "acc"))
    b.append(t(X(i0) + 8, f"{(Y(m)+Y(vals[i0]))/2:.1f}", "u′ (modelled)", "a"))
    b.append(t((L + W - R) / 2, H - 14, "time", "", "middle"))
    b.append(f'<text transform="translate(16 {(T+H-B)/2:.0f}) rotate(-90)" text-anchor="middle">velocity component u (m/s)</text>')
    b.append(t(L, 20, "solid: u(t) = U + u′(t), a synthetic trace for illustration.   dashed: the mean U, which RANS solves for.", "s"))
    return fig("reynolds-decomposition", W, H, "Reynolds decomposition of a velocity signal",
               "A fluctuating velocity signal plotted against time with its time-averaged value drawn as a dashed accent line. A vertical arrow marks the instantaneous fluctuation about the mean.",
               "\n".join(b)), m


def spalding_uplus(yp, kappa=0.41, B=5.2):
    """Invert Spalding's law of the wall for u+ by bisection."""
    def f(up):
        ku = kappa * up
        return up + math.exp(-kappa * B) * (math.exp(ku) - 1 - ku - ku ** 2 / 2 - ku ** 3 / 6) - yp
    lo, hi = 0.0, 40.0
    for _ in range(100):
        mid = (lo + hi) / 2
        if f(mid) > 0:
            hi = mid
        else:
            lo = mid
    return (lo + hi) / 2


def boundary_layer_yplus():
    W, H = 780, 470
    L, R, T, B = 70, 30, 40, 70
    xmin, xmax = 0.0, 3.4  # log10 y+  (1 .. 2500)
    umax = 28.0

    def X(yp):
        return L + (W - L - R) * (math.log10(yp) - xmin) / (xmax - xmin)

    def Y(u):
        return T + (H - T - B) * (umax - u) / umax

    zones = [(1, 5, "viscous sublayer", "y⁺ < 5"), (5, 30, "buffer layer", "5 < y⁺ < 30"),
             (30, 300, "log-law region", "30 < y⁺ < ~300"), (300, 2500, "outer layer", "wake region")]
    b = []
    for i, (a, c, name, rng) in enumerate(zones):
        if i % 2 == 0:
            b.append(f'<rect x="{X(a):.1f}" y="{T}" width="{X(c)-X(a):.1f}" height="{H-T-B}" class="tint"/>')
    b.append(f'<rect x="{L}" y="{T}" width="{W-L-R}" height="{H-T-B}" class="thin"/>')
    for a, c, name, rng in zones:
        xm = (X(a) + X(c)) / 2
        b.append(line(f"{X(a):.1f}", T, f"{X(a):.1f}", H - B, "thin", None, ' stroke-dasharray="3 4"'))
    b.append(t((X(1) + X(5)) / 2, T + 16, "viscous", "s", "middle"))
    b.append(t((X(1) + X(5)) / 2, T + 28, "sublayer", "s", "middle"))
    b.append(t((X(5) + X(30)) / 2, T + 16, "buffer", "s", "middle"))
    b.append(t((X(30) + X(300)) / 2, T + 16, "log-law region", "s", "middle"))
    b.append(t((X(300) + X(2500)) / 2, T + 16, "outer layer", "s", "middle"))
    # axes ticks
    for yp in (1, 10, 100, 1000):
        b.append(t(f"{X(yp):.1f}", H - B + 18, str(yp), "s", "middle"))
        b.append(line(f"{X(yp):.1f}", H - B, f"{X(yp):.1f}", H - B + 5, "ln"))
    for u in (0, 5, 10, 15, 20, 25):
        b.append(t(L - 8, f"{Y(u)+4:.1f}", str(u), "s", "end"))
        b.append(line(L - 5, f"{Y(u):.1f}", L, f"{Y(u):.1f}", "ln"))
    b.append(t((L + W - R) / 2, H - 30, "y⁺ = y u_τ / ν   (log scale)", "", "middle"))
    b.append(f'<text transform="translate(18 {(T+H-B)/2:.0f}) rotate(-90)" text-anchor="middle">u⁺ = U / u_τ</text>')
    # curves
    n = 220
    pts = []
    for i in range(n + 1):
        yp = 10 ** (xmin + (xmax - xmin) * i / n)
        pts.append(f"{X(yp):.1f},{Y(min(spalding_uplus(yp), umax)):.1f}")
    b.append(f'<polyline points="{" ".join(pts)}" fill="none" stroke="currentColor" stroke-width="2.4"/>')
    # u+ = y+ (valid to ~5)
    pts = [f"{X(yp):.1f},{Y(yp):.1f}" for yp in [1 + i * 0.1 for i in range(0, 90)] if yp <= 8]
    b.append(f'<polyline points="{" ".join(pts)}" class="acc dash"/>')
    b.append(t(X(1.15), Y(12.6), "u⁺ = y⁺", "a b"))
    # log law
    k, Bc = 0.41, 5.2
    pts = [f"{X(yp):.1f},{Y(math.log(yp)/k+Bc):.1f}" for yp in [15 * 10 ** (i * 0.02) for i in range(0, 110)] if yp <= 2500]
    b.append(f'<polyline points="{" ".join(pts)}" class="acc dash"/>')
    b.append(t(X(900), Y(15.6), "u⁺ = ln(y⁺)/κ + B", "a b", "middle"))
    b.append(t(X(900), Y(15.6) + 15, "κ = 0.41, B = 5.2", "s", "middle"))
    b.append(t(X(14), Y(5.1) + 34, "Spalding’s law (solid)", "s"))
    # target brackets under the axis
    yb = H - 10
    b.append(line(f"{X(1):.1f}", yb - 14, f"{X(5):.1f}", yb - 14, "acc", "both"))
    b.append(t((X(1) + X(5)) / 2, yb, "wall-resolved", "s", "middle"))
    b.append(line(f"{X(30):.1f}", yb - 14, f"{X(300):.1f}", yb - 14, "acc", "both"))
    b.append(t((X(30) + X(300)) / 2, yb, "wall-function mesh", "s", "middle"))
    return fig("boundary-layer-yplus", W, H, "Near-wall velocity profile and y-plus zones",
               "Semi-logarithmic plot of u-plus against y-plus. The solid curve follows Spalding's law. A dashed line shows u-plus equal to y-plus in the viscous sublayer and a second dashed line shows the logarithmic law. Shaded bands mark the viscous sublayer below 5, the buffer layer from 5 to 30, the log-law region from 30 to about 300 and the outer layer. Brackets under the axis mark the y-plus ranges for a wall-resolved mesh and for a wall-function mesh.",
               "\n".join(b))


if __name__ == "__main__":
    print(control_volume())
    print(reynolds_regimes())
    print(patch_roles())
    p, m = reynolds_decomposition()
    print(p, "mean", round(m, 4))
    print(boundary_layer_yplus())
