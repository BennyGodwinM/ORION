"""Writes wing.msh: a half wing (NACA 0012, chord 1 m, half-span 2 m, sharp trailing edge, no
twist, 0 degrees of incidence) in a farfield box, with about 125,000 tetrahedra. The root is on
the plane y = 0 (patch `symmetry`); ORION reads the name `wing_wall` as a wall, the wing's span runs along +y, the flow along +x.

    pip install gmsh numpy
    python make-mesh.py wing.msh

Patches: wing_wall, inlet, outlet, symmetry, farfield. The mesh is made by Gmsh, outside ORION, and
imported with Mesh > Import mesh."""
import gmsh, math, sys
gmsh.initialize()
gmsh.model.add("wing")
occ = gmsh.model.occ
# NACA 0012 with sharp TE, no incidence (the angle of attack is set in ORION)
t=0.12; a=math.radians(0)
def yt(x): return 5*t*(0.2969*math.sqrt(x)-0.1260*x-0.3516*x**2+0.2843*x**3-0.1036*x**4)
n=40
xs=[0.5*(1-math.cos(math.pi*i/n)) for i in range(n+1)]
def rot(x,z):
    x0=x-0.25
    return (0.25+x0*math.cos(a)+z*math.sin(a), -x0*math.sin(a)+z*math.cos(a))
upper=[rot(x, yt(x)) for x in xs]            # LE->TE
lower=[rot(x,-yt(x)) for x in xs]
pu=[occ.addPoint(x,0,z) for x,z in upper]
pl=[occ.addPoint(x,0,z) for x,z in lower[:-1]]+[pu[-1]]
pl_le=pu[0]; pte_u=pu[-1]; pte_l=pl[-1]
su=occ.addSpline(pu); sl=occ.addSpline([pl_le]+pl[1:-1]+[pte_l])
w=occ.addCurveLoop([su,-sl])
s=occ.addPlaneSurface([w])
span=2.0
ext=occ.extrude([(2,s)],0,span,0)
occ.synchronize()
vol=[e for e in ext if e[0]==3][0][1]
box=occ.addBox(-6,0,-6,18,6,12)
out,_=occ.cut([(3,box)],[(3,vol)],removeTool=False)
occ.synchronize()
vtag=out[0][1]
# classify surfaces
wing=[];inl=[];outl=[];sym=[];far=[]
for d,tg in gmsh.model.getEntities(2):
    cx,cy,cz=gmsh.model.occ.getCenterOfMass(2,tg)
    bb=gmsh.model.getBoundingBox(2,tg)
    if abs(bb[4]-bb[1])<1e-6 and bb[1]<1e-6 and bb[3]-bb[0]>10 : sym.append(tg)   # y=0 plane big
    elif abs(bb[3]-bb[0])<1e-6 and abs(bb[0]+6)<1e-6: inl.append(tg)
    elif abs(bb[3]-bb[0])<1e-6 and abs(bb[0]-12)<1e-6: outl.append(tg)
    elif bb[3]-bb[0]<2 and bb[4]<=span+1e-6 and bb[2]>-1 and bb[5]<1: wing.append(tg)
    else: far.append(tg)
print(wing,inl,outl,sym,far)
# the root-plane notch face of wing is on y=0: surface with bbox in y=0 small -> would be classified wing/sym; check
for nm,l in (("wing_wall",wing),("inlet",inl),("outlet",outl),("symmetry",sym),("farfield",far)):
    gmsh.model.addPhysicalGroup(2,l,name=nm)
gmsh.model.addPhysicalGroup(3,[vtag],name="fluid")
# size field
gmsh.model.mesh.field.add("Distance",1); gmsh.model.mesh.field.setNumbers(1,"SurfacesList",wing); gmsh.model.mesh.field.setNumber(1,"Sampling",200)
gmsh.model.mesh.field.add("Threshold",2)
for k,v in (("InField",1),("SizeMin",0.04),("SizeMax",1.5),("DistMin",0.15),("DistMax",5)): gmsh.model.mesh.field.setNumber(2,k,v)
gmsh.model.mesh.field.setAsBackgroundMesh(2)
gmsh.option.setNumber("Mesh.MeshSizeExtendFromBoundary",0); gmsh.option.setNumber("Mesh.MeshSizeFromPoints",0); gmsh.option.setNumber("Mesh.MeshSizeFromCurvature",0)
gmsh.option.setNumber("Mesh.MshFileVersion",2.2)
gmsh.option.setNumber("Mesh.Algorithm3D",1)
gmsh.model.mesh.generate(3)
print("tets",len(gmsh.model.mesh.getElementsByType(4)[0]))
out = sys.argv[1] if len(sys.argv) > 1 else "wing.msh"
gmsh.write(out)


def drop_root_cap_and_unused_nodes(path):
    """The wing's root cap (the wing section lying in the y = 0 plane) is inside the wing, not
    on the fluid, so no cell touches it. The script above puts it in wing_wall because of its
    bounding box. OpenFOAM would drop those faces with a warning and leave 47 points that no
    face or cell uses, which checkMesh reports and ORION's mesh table shows as a failed row.
    So the cap triangles are removed, then any node no element uses, and the nodes renumbered."""
    lines = open(path).read().split("\n")
    n0 = lines.index("$Nodes")
    nn = int(lines[n0 + 1])
    nodes = lines[n0 + 2:n0 + 2 + nn]
    y = {l.split()[0]: float(l.split()[2]) for l in nodes}
    e0 = lines.index("$Elements")
    ne = int(lines[e0 + 1])
    elems = []
    for l in lines[e0 + 2:e0 + 2 + ne]:
        f = l.split()
        k = 3 + int(f[2])
        if f[1] == "2" and f[3] == WING_TAG and all(abs(y[v]) < 1e-9 for v in f[k:]):
            continue
        elems.append(f)
    used = set()
    for f in elems:
        used.update(f[3 + int(f[2]):])
    new_id, kept = {}, []
    for l in nodes:
        f = l.split()
        if f[0] in used:
            new_id[f[0]] = str(len(new_id) + 1)
            kept.append(" ".join([new_id[f[0]]] + f[1:]))
    out_elems = []
    for i, f in enumerate(elems, 1):
        k = 3 + int(f[2])
        out_elems.append(" ".join([str(i)] + f[1:k] + [new_id[v] for v in f[k:]]))
    lines[e0 + 1:e0 + 2 + ne] = [str(len(out_elems))] + out_elems
    lines[n0 + 1:n0 + 2 + nn] = [str(len(kept))] + kept
    open(path, "w").write("\n".join(lines))
    print("root cap triangles dropped:", ne - len(out_elems), "unused nodes dropped:", nn - len(kept))


WING_TAG = "1"  # physical group 1 = wing_wall (the first group added above)


drop_root_cap_and_unused_nodes(out)
