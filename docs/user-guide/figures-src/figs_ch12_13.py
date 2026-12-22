import math
from figlib import fig, t, line


def quadtree(cx, cy, r, size0, x0, y0, n, levels):
    """Cells (x, y, size) of a graded grid around a circle: split while a cell is near the surface."""
    cells = []

    def dist(x, y):
        return abs(math.hypot(x - cx, y - cy) - r)

    def rec(x, y, s, lv):
        mx, my = x + s / 2, y + s / 2
        if lv < levels and dist(mx, my) < s * 0.9:
            h = s / 2
            for dx in (0, h):
                for dy in (0, h):
                    rec(x + dx, y + dy, h, lv + 1)
        else:
            cells.append((x, y, s))

    for i in range(n):
        for j in range(n):
            rec(x0 + i * size0, y0 + j * size0, size0, 0)
    return cells


def snappy_stages():
    P = 250  # panel size
    cx, cy, r = 125, 125, 42
    cells = quadtree(cx, cy, r, 50, 0, 0, 5, 2)
    b = []
    titles = ["1  Castellated mesh", "2  Snap to surface", "3  Add layers"]
    notes = ["split cells, remove those inside", "move boundary points onto the surface", "extrude prism layers from the wall"]
    for k in range(3):
        ox = 20 + k * (P + 25)
        oy = 44
        b.append(t(ox, 24, titles[k], "b"))
        b.append(f'<g transform="translate({ox} {oy})">')
        b.append(f'<rect width="{P}" height="{P}" class="thin"/>')
        # clip paths
        if k == 1:
            b.append(f'<clipPath id="c{k}"><path clip-rule="evenodd" d="M0 0H{P}V{P}H0Z M{cx-r} {cy}a{r} {r} 0 1 0 {2*r} 0a{r} {r} 0 1 0 {-2*r} 0Z"/></clipPath>')
        if k == 2:
            rl = r + 4 + 5.2 + 6.76
            b.append(f'<clipPath id="c{k}"><path clip-rule="evenodd" d="M0 0H{P}V{P}H0Z M{cx-rl:.2f} {cy}a{rl:.2f} {rl:.2f} 0 1 0 {2*rl:.2f} 0a{rl:.2f} {rl:.2f} 0 1 0 {-2*rl:.2f} 0Z"/></clipPath>')
        g_open = f'<g clip-path="url(#c{k})">' if k > 0 else "<g>"
        b.append(g_open)
        for (x, y, s) in cells:
            mx, my = x + s / 2, y + s / 2
            inside = math.hypot(mx - cx, my - cy) < r
            if k == 0 and inside:
                continue
            b.append(f'<rect x="{x}" y="{y}" width="{s}" height="{s}" class="thin"/>')
        b.append("</g>")
        if k == 0:
            b.append(f'<circle cx="{cx}" cy="{cy}" r="{r}" class="acc dash"/>')
        else:
            b.append(f'<circle cx="{cx}" cy="{cy}" r="{r}" class="body"/>')
        if k == 2:
            rad = r
            thick = [4, 5.2, 6.76]
            radii = []
            for th in thick:
                rad += th
                radii.append(rad)
                b.append(f'<circle cx="{cx}" cy="{cy}" r="{rad:.2f}" class="thin"/>')
            for deg in range(0, 360, 9):
                a = math.radians(deg)
                x1, y1 = cx + r * math.cos(a), cy + r * math.sin(a)
                x2, y2 = cx + radii[-1] * math.cos(a), cy + radii[-1] * math.sin(a)
                b.append(f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" class="thin"/>')
        b.append("</g>")
        b.append(t(ox, oy + P + 18, notes[k], "s"))
        if k < 2:
            b.append(line(ox + P + 4, oy + P / 2, ox + P + 21, oy + P / 2, "ln", "end"))
    return fig("snappy-stages", 840, 330, "The three snappyHexMesh stages",
               "Three square panels in a row showing a circular body in a background mesh. In the first, cells near the surface are split and cells inside the body removed, leaving a stair-stepped boundary. In the second, boundary points are moved onto the smooth surface. In the third, three thin prism layers are added next to the wall.",
               "\n".join(b))


def refinement_levels():
    b = []
    cx, cy = 200, 165
    # shells as nested ellipses (distance shells around a body)
    shells = [(150, 100, "level 3", "shell 3", 0.07), (115, 78, "level 4", "shell 2", 0.10), (82, 56, "level 5", "shell 1", 0.14)]
    b.append('<rect x="20" y="40" width="360" height="250" class="thin"/>')
    b.append(t(24, 32, "Distance shells around a surface", "b"))
    for (rx, ry, lv, nm, _) in shells:
        b.append(f'<ellipse cx="{cx}" cy="{cy}" rx="{rx}" ry="{ry}" class="tint"/>')
        b.append(f'<ellipse cx="{cx}" cy="{cy}" rx="{rx}" ry="{ry}" class="acc dash"/>')
    b.append(f'<ellipse cx="{cx}" cy="{cy}" rx="52" ry="28" class="body"/>')
    b.append(t(cx, cy + 4, "level 6", "b", "middle"))
    for (rx, ry, lv, nm, _), dy in zip(shells, (0, 0, 0)):
        b.append(t(cx, cy - ry + 14, f"{lv}  ({nm})", "s", "middle"))
    b.append(t(30, 282, "background: level 0, far from the body", "s"))
    # right: squares
    x0, base = 450, 128
    b.append(t(x0, 32, "Cell edge = base / 2^level  (base 500 mm)", "b"))
    y = 48
    for lv in range(0, 5):
        s = base / 2 ** lv
        b.append(f'<rect x="{x0}" y="{y}" width="{s:.1f}" height="{s:.1f}" class="{"tint" if lv else "grey"}"/>')
        b.append(f'<rect x="{x0}" y="{y}" width="{s:.1f}" height="{s:.1f}" class="box"/>')
        b.append(t(x0 + base + 18, y + s / 2 + 4, f"level {lv}:  {500/2**lv:g} mm", ""))
        y += s + 14
    b.append(t(x0, y + 14, "level 6:  7.8 mm  (the wing-box default)", "s"))
    b.append(t(x0, y + 32, "One more level halves the edge and multiplies", "s"))
    b.append(t(x0, y + 46, "the 3D cell count in that region by 8.", "s"))
    return fig("refinement-levels", 760, 420, "Refinement levels and distance shells",
               "Left: nested elliptical shells around a body, labelled level 5, 4 and 3 outward from a level 6 surface, on a level 0 background. Right: squares whose edge halves at each level from 500 millimetres at level 0 down to 31 millimetres at level 4.",
               "\n".join(b))


def quality_metrics():
    b = []
    P = 250
    # panel A non-orthogonality
    ox = 20
    b.append(t(ox, 24, "Non-orthogonality", "b"))
    b.append(f'<g transform="translate({ox} 44)">')
    b.append('<polygon points="10,40 130,40 130,200 10,200" class="box"/>')
    b.append('<polygon points="130,40 240,90 240,250 130,200" class="box"/>')
    b.append('<circle cx="70" cy="120" r="4" fill="currentColor"/><text x="58" y="112" class="s">P</text>')
    b.append('<circle cx="185" cy="170" r="4" fill="currentColor"/><text x="190" y="162" class="s">N</text>')
    b.append(line(130, 120, 200, 120, "acc", "acc"))
    b.append('<text x="204" y="124" class="a b">n</text>')
    b.append(line(70, 120, 185, 170, "ln dash", "end"))
    b.append('<text x="92" y="168" class="b">d</text>')
    b.append('<path d="M168 120 A 38 38 0 0 1 163 138" class="acc"/>')
    b.append('<text x="172" y="142" class="a b">θ</text>')
    b.append("</g>")
    b.append(t(ox, 316, "θ = angle between d (P to N)", "s"))
    b.append(t(ox, 331, "and the face normal n", "s"))
    # panel B skewness
    ox = 20 + P + 15
    b.append(t(ox, 24, "Skewness", "b"))
    b.append(f'<g transform="translate({ox} 44)">')
    b.append('<polygon points="10,40 130,40 130,230 10,230" class="box"/>')
    b.append('<polygon points="130,40 240,40 240,230 130,230" class="box"/>')
    b.append('<circle cx="70" cy="190" r="4" fill="currentColor"/><text x="58" y="182" class="s">P</text>')
    b.append('<circle cx="190" cy="140" r="4" fill="currentColor"/><text x="196" y="132" class="s">N</text>')
    b.append(line(70, 190, 190, 140, "ln dash"))
    b.append('<circle cx="130" cy="165" r="4" class="accf"/><text x="136" y="196" class="a s">d crosses face</text>')
    b.append('<circle cx="130" cy="135" r="4" fill="none" stroke="currentColor" stroke-width="1.5"/><text x="136" y="118" class="s">face centre</text>')
    b.append(line(118, 135, 118, 165, "acc", "both"))
    b.append('<text x="52" y="154" class="a b">offset</text>')
    b.append("</g>")
    b.append(t(ox, 316, "skewness = offset / |d|", "s"))
    b.append(t(ox, 331, "(0 for a perfect cell pair)", "s"))
    # panel C aspect ratio
    ox = 20 + 2 * (P + 15)
    b.append(t(ox, 24, "Aspect ratio", "b"))
    b.append(f'<g transform="translate({ox} 44)">')
    b.append('<rect x="10" y="60" width="210" height="28" class="box tint"/>')
    b.append(line(10, 112, 220, 112, "ln", "both"))
    b.append('<text x="108" y="130" class="b" text-anchor="middle">a</text>')
    b.append(line(240, 60, 240, 88, "ln", "both"))
    b.append('<text x="232" y="78" class="b" text-anchor="end">b</text>')
    b.append('<rect x="10" y="170" width="50" height="50" class="box"/>')
    b.append('<text x="72" y="200" class="s">a / b = 1</text>')
    b.append("</g>")
    b.append(t(ox, 316, "aspect ratio = longest edge / shortest", "s"))
    b.append(t(ox, 331, "(here 210 / 28 = 7.5)", "s"))
    return fig("quality-metrics", 810, 345, "Geometry behind the three main mesh quality metrics",
               "Three panels. Non-orthogonality: the angle theta between the line d joining two cell centres and the normal n of their shared face. Skewness: the offset between the point where d crosses the face and the face centre, divided by the length of d. Aspect ratio: the ratio of the longest to the shortest edge of a cell.",
               "\n".join(b))


def fv_cell():
    b = ["<g transform=\"translate(70 0)\">"]
    # cells
    b.append('<rect x="120" y="70" width="170" height="170" class="box tint"/>')
    b.append('<rect x="290" y="70" width="170" height="170" class="box"/>')
    b.append('<rect x="-50" y="70" width="170" height="170" class="thin"/>')
    b.append('<circle cx="205" cy="155" r="4" fill="currentColor"/>')
    b.append(t(196, 148, "P", "b", "end"))
    b.append('<circle cx="375" cy="155" r="4" fill="currentColor"/>')
    b.append(t(386, 146, "N", "b"))
    b.append(line(205, 155, 372, 155, "ln dash", "end"))
    b.append(t(300, 178, "d", "b", "middle"))
    b.append('<circle cx="290" cy="155" r="3.5" class="accf"/>')
    b.append(t(284, 128, "f", "a b", "end"))
    b.append(line(290, 100, 340, 100, "acc", "acc"))
    b.append(t(344, 104, "S_f", "a b"))
    b.append(t(205, 100, "cell P, volume V", "s", "middle"))
    b.append(t(375, 215, "neighbour cell", "s", "middle"))
    b.append(t(60, 215, "other neighbours", "s", "middle"))
    b.append(t(140, 40, "Each face f of cell P carries a flux", "b"))
    b.append(t(140, 58, "S_f is the face area times the outward unit normal", "s"))
    b.append(t(140, 275, "Gauss: ∫ ∇·F dV  =  Σ over faces of  F_f · S_f", "", "start"))
    b.append("</g>")
    return fig("fv-cell", 600, 300, "A finite-volume cell and its face",
               "Two neighbouring cells P and N share a face f. The line d joins the two cell centres and the face area vector S_f points out of P through the face. The sum over the faces of a cell replaces the volume integral of a divergence.",
               "\n".join(b))


def simple_loop():
    b = []
    cx, w, h = 240, 360, 54
    steps = [
        ("Start from the initial U, p, k and ε or ω", None),
        ("Solve the momentum equation for U with the current p", "under-relaxed: factor 0.7"),
        ("Solve the pressure equation built from continuity", "gives a new p"),
        ("Correct face fluxes and velocity; blend the new p in", "under-relaxation: factor 0.3"),
        ("Solve k and ε or ω, then update the eddy viscosity νt", "under-relaxed: factor 0.7"),
    ]
    y = 20
    ys = []
    for i, (txt, sub) in enumerate(steps):
        ys.append(y)
        b.append(f'<rect x="{cx-w/2}" y="{y}" width="{w}" height="{h}" rx="6" class="box{" tint" if i else ""}"/>')
        b.append(t(cx, y + (22 if sub else 32), txt, "b" if i else "", "middle"))
        if sub:
            b.append(t(cx, y + 40, sub, "s", "middle"))
        if i < len(steps) - 1:
            b.append(line(cx, y + h, cx, y + h + 22, "ln", "end"))
        y += h + 22
    # decision
    dy = y
    dh = 92
    b.append(f'<polygon points="{cx},{dy} {cx+w/2},{dy+dh/2} {cx},{dy+dh} {cx-w/2},{dy+dh/2}" class="box"/>')
    b.append(t(cx, dy + 38, "initial residuals below", "", "middle"))
    b.append(t(cx, dy + 54, "the residualControl targets,", "", "middle"))
    b.append(t(cx, dy + 70, "or endTime reached?", "s", "middle"))
    b.append(line(cx, y - 22 + h * 0, cx, dy, "ln", "end") if False else "")
    b.append(line(cx, ys[-1] + h, cx, dy, "ln", "end"))
    # yes
    yy = dy + dh + 22
    b.append(line(cx, dy + dh, cx, yy, "ln", "end"))
    b.append(t(cx + 8, dy + dh + 15, "yes", "s"))
    b.append(f'<rect x="{cx-w/2}" y="{yy}" width="{w}" height="40" rx="6" class="box"/>')
    b.append(t(cx, yy + 25, "Write the fields and stop", "b", "middle"))
    # no loop back
    xr = cx + w / 2 + 40
    b.append(f'<path d="M{cx+w/2} {dy+dh/2} H{xr} V{ys[1]+h/2} H{cx+w/2}" class="acc" marker-end="url(#aa)"/>')
    b.append(t(xr + 8, dy + dh / 2 - 6, "no: next iteration", "a b"))
    b.append(t(xr + 8, dy + dh / 2 + 10, "(pseudo-time step)", "s"))
    return fig("simple-loop", 640, yy + 60, "The SIMPLE iteration loop for steady incompressible flow",
               "A flowchart. After initial values, each iteration solves the momentum equation with the current pressure, solves a pressure equation from continuity, corrects fluxes and velocity, and solves the turbulence equations. If the initial residuals are below the targets or the end time is reached the fields are written and the run stops; otherwise the loop repeats.",
               "\n".join(b))


def residual_history():
    W, H = 720, 360
    L, R, T, B = 70, 20, 36, 56
    n = 400

    def X(i):
        return L + (W - L - R) * i / n

    def Y(v):
        e = math.log10(v)
        return T + (H - T - B) * (0 - e) / 7.0

    def series(a, tau, floor, wob):
        out = []
        for i in range(1, n + 1):
            base = floor + (a - floor) * math.exp(-i / tau)
            noise = 1 + wob * math.sin(i * 0.9) * math.exp(-i / 120) + 0.03 * math.sin(i * 2.3)
            out.append(base * noise)
        return out

    p = series(0.8, 42, 3e-6, 0.25)
    ux = series(0.35, 36, 8e-7, 0.2)
    k = series(0.3, 58, 5e-6, 0.15)
    b = [f'<rect x="{L}" y="{T}" width="{W-L-R}" height="{H-T-B}" class="thin"/>']
    for e in range(0, -7, -1):
        yv = 10.0 ** e
        b.append(line(L, f"{Y(yv):.1f}", W - R, f"{Y(yv):.1f}", "grid"))
        label = f"10<tspan baseline-shift=\"super\" font-size=\"9\">{e}</tspan>"
        b.append(t(L - 8, f"{Y(yv)+4:.1f}", label, "s", "end"))
    for i in (0, 100, 200, 300, 400):
        b.append(t(f"{X(i):.1f}", H - B + 18, str(i), "s", "middle"))
    b.append(t((L + W - R) / 2, H - 14, "iteration", "", "middle"))
    b.append(f'<text transform="translate(18 {(T+H-B)/2:.0f}) rotate(-90)" text-anchor="middle">residual</text>')
    for vals, cls, name in [(p, "acc", "p"), (ux, "ln", "Ux"), (k, "thin", "k")]:
        pts = " ".join(f"{X(i+1):.1f},{Y(v):.1f}" for i, v in enumerate(vals))
        extra = ' stroke-opacity="1"' if cls == "thin" else ""
        b.append(f'<polyline points="{pts}" class="{cls}"{" stroke-dasharray=&quot;2 3&quot;" if cls == "thin" else ""}/>'.replace("&quot;", '"'))
    b.append(t(X(392), Y(p[-1]) + 20, "p", "a b", "end"))
    b.append(t(X(392), Y(ux[-1]) + 18, "Ux", "b", "end"))
    b.append(t(X(392), Y(k[-1]) - 8, "k", "b", "end"))
    # thresholds
    b.append(f'<line x1="{L}" x2="{W-R}" y1="{Y(1e-3):.1f}" y2="{Y(1e-3):.1f}" class="thin dash"/>')
    b.append(t(L + 6, f"{Y(1e-3)-5:.1f}", "p criterion 1e-3", "s"))
    b.append(f'<line x1="{L}" x2="{W-R}" y1="{Y(1e-4):.1f}" y2="{Y(1e-4):.1f}" class="thin dash"/>')
    b.append(t(L + 6, f"{Y(1e-4)+14:.1f}", "U criterion 1e-4", "s"))
    b.append(t(L, 22, "Illustrative curves, not a real run: three fields falling to a converged solution.", "s"))
    return fig("residual-history", W, H, "Illustrative residual history for a steady run",
               "Residuals of pressure, velocity and turbulent kinetic energy plotted on a logarithmic axis against iteration number, falling by several orders of magnitude. Two dashed horizontal lines mark the 1e-3 pressure and 1e-4 velocity levels that Run and Monitoring tests.",
               "\n".join(b))


if __name__ == "__main__":
    for f in (snappy_stages, refinement_levels, quality_metrics, fv_cell, simple_loop, residual_history):
        print(f())
