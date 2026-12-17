"""MSH-01 reference body: a circular cylinder (radius 0.5, span 0.25 along z) in a round domain
(radius 5). Writes a Gmsh 2.2 mesh with physical surfaces cylinder, outer and frontAndBack.

usage: python msh01_gmsh.py tet|prism OUT.msh
  tet    tetrahedra (Netgen-optimised: without it checkMesh reports small determinants)
  prism  two layers of triangular prisms (one layer fails checkMesh's determinant check: its
         top and bottom faces are both boundary faces)
"""
import sys
import gmsh

kind, out = sys.argv[1], sys.argv[2]
R, RO, SPAN, SIZE = 0.5, 5.0, 0.25, 0.25
gmsh.initialize()
gmsh.option.setNumber("General.Terminal", 0)
gmsh.option.setNumber("Mesh.MshFileVersion", 2.2)
gmsh.option.setNumber("Mesh.MeshSizeMax", SIZE)
gmsh.model.add("msh01")
if kind == "tet":
    gmsh.option.setNumber("Mesh.Optimize", 1)
    gmsh.option.setNumber("Mesh.OptimizeNetgen", 1)
    gmsh.option.setNumber("Mesh.MeshSizeFromCurvature", 24)
    outer = gmsh.model.occ.addCylinder(0, 0, 0, 0, 0, SPAN, RO)
    inner = gmsh.model.occ.addCylinder(0, 0, 0, 0, 0, SPAN, R)
    gmsh.model.occ.cut([(3, outer)], [(3, inner)])
    gmsh.model.occ.synchronize()
else:
    geo = gmsh.model.geo
    centre = geo.addPoint(0, 0, 0)

    def ring(radius):
        pts = [geo.addPoint(radius * x, radius * y, 0, SIZE) for x, y in ((1, 0), (0, 1), (-1, 0), (0, -1))]
        return geo.addCurveLoop([geo.addCircleArc(pts[k], centre, pts[(k + 1) % 4]) for k in range(4)])

    surface = geo.addPlaneSurface([ring(RO), ring(R)])
    # recombine=True turns the extruded triangles into prisms (False gives tetrahedra).
    geo.extrude([(2, surface)], 0, 0, SPAN, numElements=[2], recombine=True)
    geo.synchronize()
gmsh.model.mesh.generate(3)
groups = {"cylinder": [], "outer": [], "frontAndBack": []}
for dim, tag in gmsh.model.getEntities(2):
    box = gmsh.model.getBoundingBox(dim, tag)
    if abs(box[2] - box[5]) < 1e-9:
        groups["frontAndBack"].append(tag)
    else:
        groups["outer" if max(abs(box[0]), abs(box[3])) > 1 else "cylinder"].append(tag)
gmsh.model.addPhysicalGroup(3, [tag for _, tag in gmsh.model.getEntities(3)], 1, "fluid")
for n, (name, tags) in enumerate(groups.items()):
    gmsh.model.addPhysicalGroup(2, tags, 10 + n, name)
gmsh.write(out)
gmsh.finalize()
