from figlib import fig, t, line


def force_axes():
    b = []
    b.append(t(20, 26, "Side view, flow from left to right", "b"))
    dy = 20
    b.append(f'<path class="body" d="M180 {200+dy} C 200 {168+dy}, 310 {162+dy}, 430 {198+dy} C 310 {212+dy}, 200 {226+dy}, 180 {200+dy} Z"/>')
    b.append(t(380, 268, "wall patch(es) of the body", "s", "middle"))
    b.append(line(40, 220, 160, 220, "acc", "acc"))
    b.append(t(40, 244, "freestream U∞", "a b"))
    b.append(t(40, 260, "|U∞| = magUInf", "s"))
    b.append(f'<circle cx="240" cy="{200+dy}" r="6" class="ln"/><line x1="234" y1="{200+dy}" x2="246" y2="{200+dy}" class="ln"/><line x1="240" y1="{194+dy}" x2="240" y2="{206+dy}" class="ln"/>')
    b.append(t(240, 282, "CofR, the moment centre", "s", "middle"))
    b.append(f'<path d="M210 {200+dy} A 30 30 0 0 1 270 {200+dy}" class="acc" marker-end="url(#aa)"/>')
    b.append(t(240, 168, "+M about p", "a b", "middle"))
    b.append(line(330, 150, 395, 92, "ln", "end"))
    b.append(t(402, 90, "F", "b"))
    b.append(line(330, 150, 395, 150, "thin dash", None))
    b.append(line(395, 150, 395, 98, "thin dash", None))
    b.append(t(362, 166, "F·d  (drag)", "s", "middle"))
    b.append(t(404, 128, "F·l  (lift)", "s"))
    b.append(line(40, 130, 110, 130, "ln", "end"))
    b.append(t(116, 134, "x  = d", "b"))
    b.append(line(40, 130, 40, 60, "ln", "end"))
    b.append(t(46, 64, "z  = l", "b"))
    b.append('<circle cx="40" cy="130" r="7" class="ln"/><path d="M36 126L44 134M44 126L36 134" class="ln"/>')
    b.append(t(52, 152, "y  = p = l × d (into the page)", "s"))
    x = 500
    b.append(t(x, 60, "Coefficients (written to forceCoeffs1)", "b"))
    lines = [
        "q = ½ ρ_inf |U∞|²",
        "Cd = (F · d) / (q A_ref)",
        "Cl = (F · l) / (q A_ref)",
        "Cm = (M · p) / (q A_ref l_ref)",
        "p = l × d",
        "F, M: pressure + viscous force and moment",
        "about the moment centre, summed over",
        "the Wall-role patches",
    ]
    y = 90
    for i, s in enumerate(lines):
        b.append(t(x, y, s, "s" if i > 4 else ""))
        y += 22 if i < 5 else 16
    return fig("force-axes", 780, 300, "Axes, reference values and sign convention for force coefficients",
               "Side view of a body in a freestream from the left. The drag direction d points along the flow, the lift direction l points up, and the pitch axis p equal to l cross d points into the page. A resultant force F is split into a drag component along d and a lift component along l. A curved arrow around the moment centre shows the positive pitching moment sense, nose up. A panel lists the coefficient definitions.",
               "\n".join(b))


def verification_validation():
    b = []
    nodes = [(20, "Physical reality", "the flow you want to know"),
             (300, "Mathematical model", "RANS equations and closure"),
             (580, "Computed result", "numbers from this mesh")]
    for x, ttl, sub in nodes:
        b.append(f'<rect x="{x}" y="40" width="200" height="64" rx="6" class="box"/>')
        b.append(t(x + 100, 68, ttl, "b", "middle"))
        b.append(t(x + 100, 88, sub, "s", "middle"))
    b.append(t(390, 99, "boundary conditions, material data", "s", "middle")) if False else None
    b.append(line(222, 72, 298, 72, "ln", "end"))
    b.append(t(260, 62, "modelling", "s", "middle"))
    b.append(line(502, 72, 578, 72, "ln", "end"))
    b.append(t(540, 62, "solve", "s", "middle"))
    # verification bracket
    b.append('<path d="M400 118 V132 H680 V118" class="acc"/>')
    b.append(t(540, 152, "Verification", "a b", "middle"))
    b.append(t(540, 170, "Is the model solved correctly?", "s", "middle"))
    b.append(t(540, 186, "code verification: reference cases with known answers", "s", "middle"))
    b.append(t(540, 202, "solution verification: iterative and discretisation error (GCI)", "s", "middle"))
    # validation bracket
    b.append('<path d="M120 118 V228 H750 V118" class="acc dash"/>')
    b.append(t(400, 250, "Validation", "a b", "middle"))
    b.append(t(400, 268, "Do the equations describe the flow? Compare with measurements.", "s", "middle"))
    return fig("verification-validation", 800, 290, "Verification and validation",
               "Three boxes in a row: physical reality, mathematical model, computed result. Arrows read modelling and discretise-and-solve. A solid bracket under the model and the result is verification: is the model solved correctly. A dashed bracket under reality and the result is validation: do the equations describe the flow.",
               "\n".join(b))


def history_timeline():
    b = []
    bw, gap, y = 58, 12, 44
    x0 = 20
    labels = [str(i) for i in range(1, 13)]

    def bx(i):
        return x0 + i * (bw + gap)

    b.append(t(20, 26, "Change history, oldest first", "b"))
    for i in range(12):
        n = i + 1
        x = bx(i)
        if 5 <= n <= 10:
            b.append(f'<rect x="{x}" y="{y}" width="{bw}" height="54" rx="4" class="grey"/>')
            b.append(f'<rect x="{x}" y="{y}" width="{bw}" height="54" rx="4" class="box dash" stroke-opacity=".6"/>')
            b.append(t(x + bw / 2, y + 22, f"#{n}", "s", "middle"))
            b.append(t(x + bw / 2, y + 40, "rolled back", "s", "middle"))
        elif n == 11:
            b.append(f'<rect x="{x}" y="{y}" width="{bw}" height="54" rx="4" class="box tint"/>')
            b.append(f'<rect x="{x}" y="{y}" width="{bw}" height="54" rx="4" class="acc"/>')
            b.append(t(x + bw / 2, y + 22, f"#{n}", "b a", "middle"))
            b.append(t(x + bw / 2, y + 40, "rollback", "s", "middle"))
        else:
            b.append(f'<rect x="{x}" y="{y}" width="{bw}" height="54" rx="4" class="box"/>')
            b.append(t(x + bw / 2, y + 22, f"#{n}", "b", "middle"))
            b.append(t(x + bw / 2, y + 40, "edit" if n != 11 else "", "s", "middle"))
    # snapshots row
    sy = 170
    b.append(t(20, sy - 12, "Snapshot of the case after each change (kept in the project)", "b"))
    for i in range(12):
        n = i + 1
        x = bx(i)
        if n == 11:
            continue
        cls = "box" if n not in range(5, 11) else "box dash"
        b.append(f'<rect x="{x+8}" y="{sy}" width="{bw-16}" height="30" rx="3" class="{cls}"/>')
        b.append(t(x + bw / 2, sy + 20, f"S{n}", "s", "middle"))
        b.append(line(x + bw / 2, y + 54, x + bw / 2, sy, "thin", None))
    # rollback arrow from 11 to S4
    x11 = bx(10) + bw / 2
    x4 = bx(3) + bw / 2
    b.append(f'<path d="M{x11} {y+54} V{sy+70} H{x4} V{sy+30}" class="acc" marker-end="url(#aa)"/>')
    b.append(t((x11 + x4) / 2, sy + 62, "the case is put back to S4", "a", "middle"))
    # undo arrow 11 to S10
    x10 = bx(9) + bw / 2
    b.append(f'<path d="M{x11-14} {y+54} V{sy+48} H{x10} V{sy+30}" class="acc dash" marker-end="url(#aa)"/>')
    b.append(t(x10 + 6, sy + 44, "S10, kept for Undo rollback", "s", "start") if False else "")
    b.append(t(20, sy + 108, "Changes #5 to #10 stay listed for audit. The dashed arrow marks S10, held as the “before” snapshot that Undo rollback restores.", "s"))
    b.append(t(20, sy + 128, "A new edit (#12) is recorded after the rollback entry and ends the chance to undo it.", "s"))
    return fig("history-timeline", 880, 340, "Rollback to change 4 on a change history of ten edits",
               "A row of twelve boxes for the change history. Changes 1 to 4 are normal edits, 5 to 10 are drawn dashed and labelled rolled back, 11 is the rollback entry and 12 is a new edit. A second row shows the snapshot taken after each change. An arrow from change 11 puts the case back to snapshot 4, and a dashed arrow marks snapshot 10 as kept for undoing the rollback.",
               "\n".join(b))


def suppression_dependency():
    b = []

    def node(x, y, n, ttl, status, hl=False):
        b.append(f'<rect x="{x}" y="{y}" width="250" height="50" rx="5" class="box{" tint" if hl else ""}"/>')
        b.append(t(x + 10, y + 21, f"#{n}  {ttl}", "b"))
        b.append(t(x + 10, y + 39, status, "s"))
    node(20, 40, 3, "Import geometry", "Cannot be suppressed: #5 and #8 depend on it", True)
    node(300, 40, 5, "Create patch “wing”", "Cannot be suppressed: #8 depends on it")
    node(580, 40, 8, "Boundary condition on “wing”", "Can be suppressed")
    b.append(line(272, 65, 298, 65, "acc", "acc"))
    b.append(line(552, 65, 578, 65, "acc", "acc"))
    node(20, 140, 4, "Add refinement box 1", "Cannot be suppressed: #6 depends on it", True)
    node(300, 140, 6, "Refinement box 1 level", "Can be suppressed")
    b.append(line(272, 165, 298, 165, "acc", "acc"))
    node(20, 230, 7, "Base cell size", "Can be suppressed")
    b.append(t(580, 150, "Arrows point from a change to the", "s"))
    b.append(t(580, 165, "later change that needs it.", "s"))
    b.append(t(580, 200, "Suppressing #3 opens a dialog that", "s"))
    b.append(t(580, 215, "names #5 and #8. Nothing is dropped", "s"))
    b.append(t(580, 230, "without a message that names it.", "s"))
    return fig("suppression-dependency", 860, 300, "Dependencies between changes",
               "Three rows of change boxes. Change 3 imports geometry, change 5 creates a patch on it and change 8 sets a boundary condition on that patch, joined by arrows. Change 4 adds a refinement box and change 6 sets its level. Change 7 changes the base cell size and has no dependants. Each box states whether it can be suppressed.",
               "\n".join(b))


def snapshot_store():
    b = []
    b.append(t(20, 26, "&lt;project&gt;.snapshots/", "b"))
    for i in range(4):
        x = 20 + i * 110
        b.append(f'<rect x="{x}" y="50" width="96" height="40" rx="4" class="box"/>')
        b.append(t(x + 48, 66, f"snapshots/", "s", "middle"))
        b.append(t(x + 48, 82, f"S{i+1}.json", "", "middle"))
        b.append(line(x + 48, 90, 160 + i * 55, 152, "thin", "end"))
    b.append(t(468, 70, "…and so on, one per recorded change:", "s"))
    b.append(t(468, 86, "text, no absolute paths, small", "s"))
    b.append(f'<rect x="132" y="152" width="200" height="50" rx="5" class="box tint"/>')
    b.append(t(232, 172, "blobs/&lt;sha256&gt;.bin", "b", "middle"))
    b.append(t(232, 190, "the geometry, stored once", "s", "middle"))
    b.append(f'<rect x="440" y="152" width="250" height="50" rx="5" class="box dash"/>')
    b.append(t(565, 172, "journal.json", "b", "middle"))
    b.append(t(565, 190, "present only while a rollback is in progress", "s", "middle"))
    b.append(t(20, 240, "Each snapshot names the geometry by the hash of its content. Ten snapshots, one copy.", "s"))
    return fig("snapshot-store", 720, 262, "Layout of the snapshot store in a project",
               "A folder containing one JSON snapshot per recorded change. Each snapshot points to a single blob file named by the SHA-256 hash of the geometry. A journal file, drawn dashed, exists only while a rollback is in progress.",
               "\n".join(b))


if __name__ == "__main__":
    for f in (force_axes, verification_validation, history_timeline, suppression_dependency, snapshot_store):
        print(f())
