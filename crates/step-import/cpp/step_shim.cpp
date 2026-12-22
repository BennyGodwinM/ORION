// GEO-02: STEP read, tessellation and deviation check through OpenCASCADE.
#include "step_shim.h"
#include "step-import/src/bin/orion_step.rs.h"

#include <BRepBndLib.hxx>
#include <BRepTools.hxx>
#include <StepData_StepModel.hxx>
#include <Bnd_Box.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Surface.hxx>
#include <IFSelect_ReturnStatus.hxx>
#include <Interface_Static.hxx>
#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <Poly_Triangulation.hxx>
#include <Precision.hxx>
#include <gp_Pnt2d.hxx>
#include <STEPControl_Controller.hxx>
#include <STEPControl_Reader.hxx>
#include <IGESControl_Reader.hxx>
#include <IGESControl_Controller.hxx>
#include <IGESControl_Writer.hxx>
#include <XSControl_Reader.hxx>
#include <STEPControl_Writer.hxx>
#include <Standard_Failure.hxx>
#include <TColStd_SequenceOfAsciiString.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <StepRepr_RepresentationItem.hxx>
#include <TCollection_HAsciiString.hxx>
#include <TopExp.hxx>
#include <TopTools_IndexedDataMapOfShapeListOfShape.hxx>
#include <TopTools_ListOfShape.hxx>
#include <Transfer_TransientProcess.hxx>
#include <XSControl_TransferReader.hxx>
#include <XSControl_WorkSession.hxx>
#include <map>
#include <vector>
#include <TopLoc_Location.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>

namespace orion_step {
namespace {

// OpenCASCADE prints translation chatter to stdout, which is the helper's report channel.
void silence_messages() {
  const Handle(Message_Messenger)& messenger = Message::DefaultMessenger();
  messenger->RemovePrinters(STANDARD_TYPE(Message_Printer));
}

double max_deviation_on_face(const TopoDS_Face& face,
                             const Handle(Poly_Triangulation)& tri,
                             uint64_t& samples) {
  // Both the triangulation nodes and BRep_Tool::Surface(face, loc) are in the face's own
  // frame, so the distance needs no transform. Each sample point is projected onto the
  // surface (ShapeAnalysis_Surface, started from the triangle's own (u,v) so the search stays
  // on the right part of a closed surface) and the gap is the true distance.
  TopLoc_Location loc;
  Handle(Geom_Surface) surface = BRep_Tool::Surface(face, loc);
  if (surface.IsNull()) return 0.0;
  Handle(ShapeAnalysis_Surface) analysis = new ShapeAnalysis_Surface(surface);
  const bool has_uv = tri->HasUVNodes();
  double worst = 0.0;
  for (Standard_Integer t = 1; t <= tri->NbTriangles(); ++t) {
    Standard_Integer n[3];
    tri->Triangle(t).Get(n[0], n[1], n[2]);
    gp_XYZ p[3];
    gp_XY uv[3];
    for (int k = 0; k < 3; ++k) {
      p[k] = tri->Node(n[k]).XYZ();
      uv[k] = has_uv ? tri->UVNode(n[k]).XY() : gp_XY(0.0, 0.0);
    }
    // Centroid and the three edge midpoints.
    gp_XYZ ps[4] = {(p[0] + p[1] + p[2]) / 3.0, (p[0] + p[1]) / 2.0, (p[1] + p[2]) / 2.0,
                    (p[2] + p[0]) / 2.0};
    gp_XY uvs[4] = {(uv[0] + uv[1] + uv[2]) / 3.0, (uv[0] + uv[1]) / 2.0,
                    (uv[1] + uv[2]) / 2.0, (uv[2] + uv[0]) / 2.0};
    for (int k = 0; k < 4; ++k) {
      gp_Pnt point(ps[k]);
      if (has_uv) {
        analysis->NextValueOfUV(gp_Pnt2d(uvs[k]), point, Precision::Confusion());
      } else {
        analysis->ValueOfUV(point, Precision::Confusion());
      }
      worst = std::max(worst, analysis->Gap());
      ++samples;
    }
  }
  return worst;
}

}  // namespace

namespace {
// ORN-C-003: the name the STEP file gives a solid or shell (its representation item's name),
// or "" when it gives none. An instance placed by an assembly is looked up without its
// placement too, since the reader records the name on the shape it read.
std::string step_name(const Handle(XSControl_TransferReader) & tr, const TopoDS_Shape& body) {
  if (tr.IsNull()) return "";
  for (const TopoDS_Shape& s : {body, body.Located(TopLoc_Location())}) {
    Handle(Standard_Transient) ent = tr->EntityFromShapeResult(s, 1);
    if (ent.IsNull()) ent = tr->EntityFromShapeResult(s, -1);
    Handle(StepRepr_RepresentationItem) item = Handle(StepRepr_RepresentationItem)::DownCast(ent);
    if (!item.IsNull() && !item->Name().IsNull()) {
      std::string name = item->Name()->ToCString();
      if (!name.empty()) return name;
    }
  }
  return "";
}
}  // namespace

namespace {
// GEO-02 / GEO-03: reads a STEP or IGES file with the matching reader, then tessellates.
Tessellation tessellate_file(rust::Str path, double linear_tolerance_mm,
                             double angular_tolerance_rad, bool iges) {
  Tessellation out{};
  out.max_deviation_mm = 0.0;
  try {
    silence_messages();
    STEPControl_Reader step_reader;
    IGESControl_Reader iges_reader;
    if (iges) IGESControl_Controller::Init();
    XSControl_Reader& reader = iges ? static_cast<XSControl_Reader&>(iges_reader)
                                    : static_cast<XSControl_Reader&>(step_reader);
    std::string file(path.data(), path.size());
    IFSelect_ReturnStatus status = reader.ReadFile(file.c_str());
    if (status != IFSelect_RetDone) {
      out.error = iges ? "the file is not readable IGES data" : "the file is not readable STEP data";
      return out;
    }
    if (!iges) {
      TColStd_SequenceOfAsciiString lengths, angles, solid_angles;
      step_reader.FileUnits(lengths, angles, solid_angles);
      if (lengths.Length() > 0) out.length_unit = lengths.Value(1).ToCString();
    }

    if (reader.TransferRoots() == 0) {
      out.error = "the file has no shape OpenCASCADE can read";
      return out;
    }
    // Shapes come back in millimetres (OpenCASCADE's default xstep.cascade.unit), for IGES too.
    TopoDS_Shape shape = reader.OneShape();
    if (shape.IsNull()) {
      out.error = "the file has no shape OpenCASCADE can read";
      return out;
    }

    TopTools_IndexedMapOfShape faces, solids;
    TopExp::MapShapes(shape, TopAbs_FACE, faces);
    TopExp::MapShapes(shape, TopAbs_SOLID, solids);
    out.face_count = static_cast<uint32_t>(faces.Extent());
    out.solid_count = static_cast<uint32_t>(solids.Extent());
    if (faces.Extent() == 0) {
      out.error = "the file has no surfaces (no faces)";
      return out;
    }

    // ORN-C-003: each face belongs to one body (its solid, else its shell, else the loose
    // faces), so the surface can be split into one patch per body (an OpenVSP component). The
    // faces are emitted body by body, so each body's triangles are one run.
    TopTools_IndexedDataMapOfShapeListOfShape face_solids, face_shells;
    TopExp::MapShapesAndAncestors(shape, TopAbs_FACE, TopAbs_SOLID, face_solids);
    TopExp::MapShapesAndAncestors(shape, TopAbs_FACE, TopAbs_SHELL, face_shells);
    TopTools_IndexedMapOfShape bodies;
    std::vector<int> body_of_face(faces.Extent() + 1, 0);
    bool loose = false;
    for (Standard_Integer i = 1; i <= faces.Extent(); ++i) {
      const TopoDS_Shape& f = faces(i);
      const TopTools_ListOfShape* owners = nullptr;
      if (face_solids.Contains(f) && !face_solids.FindFromKey(f).IsEmpty())
        owners = &face_solids.FindFromKey(f);
      else if (face_shells.Contains(f) && !face_shells.FindFromKey(f).IsEmpty())
        owners = &face_shells.FindFromKey(f);
      if (owners) {
        body_of_face[i] = bodies.Add(owners->First());
      } else {
        loose = true;
      }
    }
    Handle(XSControl_TransferReader) transfer = reader.WS()->TransferReader();
    for (Standard_Integer b = 1; b <= bodies.Extent(); ++b) {
      std::string name = step_name(transfer, bodies(b));
      if (name.empty())
        name = std::string(bodies(b).ShapeType() == TopAbs_SOLID ? "solid_" : "shell_") +
               std::to_string(b);
      out.body_names.push_back(rust::String(name));
    }
    const int loose_body = bodies.Extent() + 1;
    if (loose) out.body_names.push_back(rust::String("faces"));
    for (Standard_Integer i = 1; i <= faces.Extent(); ++i)
      if (body_of_face[i] == 0) body_of_face[i] = loose_body;
    std::vector<Standard_Integer> face_order;
    for (int b = 1; b <= loose_body; ++b)
      for (Standard_Integer i = 1; i <= faces.Extent(); ++i)
        if (body_of_face[i] == b) face_order.push_back(i);

    // A tolerance far below the part's size makes more triangles than memory holds; refuse it
    // with the smallest tolerance that is safe instead of letting the helper run out of memory.
    Bnd_Box box;
    BRepBndLib::Add(shape, box);
    if (!box.IsVoid()) {
      const double size_mm = std::sqrt(box.SquareExtent());
      const double floor_mm = size_mm * 1.0e-5;
      if (linear_tolerance_mm < floor_mm) {
        char text[256];
        std::snprintf(text, sizeof text,
                      "the tolerance %g mm is too fine for a part %.4g mm across (it would make "
                      "more triangles than memory holds); use %.2g mm or more",
                      linear_tolerance_mm, size_mm, floor_mm);
        out.error = text;
        return out;
      }
    }

    // BRepMesh treats the deflection as a target, not a bound: curved faces can end up
    // further from the surface than asked. Measure the result, and mesh again with a smaller
    // deflection until the measured deviation is within the user's tolerance.
    double deflection = linear_tolerance_mm;
    for (int pass = 0; pass < 6; ++pass) {
      if (pass > 0) BRepTools::Clean(shape);
      BRepMesh_IncrementalMesh mesher(shape, deflection, Standard_False, angular_tolerance_rad,
                                      Standard_True);
      if (!mesher.IsDone()) {
        out.error = "OpenCASCADE could not tessellate the shape";
        return out;
      }
      uint64_t ignored = 0;
      double worst = 0.0;
      for (Standard_Integer i = 1; i <= faces.Extent(); ++i) {
        const TopoDS_Face& face = TopoDS::Face(faces(i));
        TopLoc_Location loc;
        Handle(Poly_Triangulation) tri = BRep_Tool::Triangulation(face, loc);
        if (!tri.IsNull()) worst = std::max(worst, max_deviation_on_face(face, tri, ignored));
      }
      out.mesh_deflection_mm = deflection;
      if (worst <= linear_tolerance_mm) break;
      deflection *= 0.9 * linear_tolerance_mm / worst;
    }

    uint64_t samples = 0;
    for (Standard_Integer i : face_order) {
      const TopoDS_Face& face = TopoDS::Face(faces(i));
      TopLoc_Location loc;
      Handle(Poly_Triangulation) tri = BRep_Tool::Triangulation(face, loc);
      if (tri.IsNull()) {
        ++out.untessellated_faces;
        continue;
      }
      out.max_deviation_mm =
          std::max(out.max_deviation_mm, max_deviation_on_face(face, tri, samples));
      const gp_Trsf trsf = loc.Transformation();
      const uint32_t base = static_cast<uint32_t>(out.nodes.size() / 3);
      for (Standard_Integer n = 1; n <= tri->NbNodes(); ++n) {
        gp_Pnt p = tri->Node(n).Transformed(trsf);
        out.nodes.push_back(p.X());
        out.nodes.push_back(p.Y());
        out.nodes.push_back(p.Z());
      }
      const bool reversed = face.Orientation() == TopAbs_REVERSED;
      for (Standard_Integer t = 1; t <= tri->NbTriangles(); ++t) {
        Standard_Integer a, b, c;
        tri->Triangle(t).Get(a, b, c);
        if (reversed) std::swap(b, c);
        out.triangles.push_back(base + static_cast<uint32_t>(a - 1));
        out.triangles.push_back(base + static_cast<uint32_t>(b - 1));
        out.triangles.push_back(base + static_cast<uint32_t>(c - 1));
        out.triangle_body.push_back(static_cast<uint32_t>(body_of_face[i] - 1));
      }
    }
    out.sampled_points = samples;
  } catch (const Standard_Failure& e) {
    out.error = std::string("OpenCASCADE failed: ") +
                (e.GetMessageString() ? e.GetMessageString() : "unknown error");
  } catch (const std::exception& e) {
    out.error = std::string("the reader failed: ") + e.what();
  } catch (...) {
    out.error = "the reader failed with an unknown error";
  }
  return out;
}

}  // namespace

Tessellation tessellate_step(rust::Str path, double linear_tolerance_mm,
                             double angular_tolerance_rad) {
  return tessellate_file(path, linear_tolerance_mm, angular_tolerance_rad, false);
}

Tessellation tessellate_iges(rust::Str path, double linear_tolerance_mm,
                             double angular_tolerance_rad) {
  return tessellate_file(path, linear_tolerance_mm, angular_tolerance_rad, true);
}

Written write_reference_assembly(rust::Str path, rust::Str schema, rust::Str unit) {
  Written out{};
  try {
    silence_messages();
    STEPControl_Controller::Init();
    TopoDS_Shape box = BRepPrimAPI_MakeBox(100.0, 50.0, 20.0).Shape();
    gp_Trsf shift;
    shift.SetTranslation(gp_Vec(0.0, 120.0, 0.0));
    TopoDS_Shape box2 = box.Moved(TopLoc_Location(shift));
    gp_Trsf cyl_at;
    cyl_at.SetTranslation(gp_Vec(200.0, 0.0, 0.0));
    TopoDS_Shape cylinder =
        BRepPrimAPI_MakeCylinder(10.0, 40.0).Shape().Moved(TopLoc_Location(cyl_at));
    gp_Trsf sph_at;
    sph_at.SetTranslation(gp_Vec(-100.0, 0.0, 0.0));
    TopoDS_Shape sphere =
        BRepPrimAPI_MakeSphere(25.0).Shape().Moved(TopLoc_Location(sph_at));

    TopoDS_Compound assembly;
    BRep_Builder builder;
    builder.MakeCompound(assembly);
    builder.Add(assembly, box);
    builder.Add(assembly, box2);
    builder.Add(assembly, cylinder);
    builder.Add(assembly, sphere);

    TopTools_IndexedMapOfShape faces;
    TopExp::MapShapes(assembly, TopAbs_FACE, faces);
    out.face_count = static_cast<uint32_t>(faces.Extent());

    // GEO-03: schema "IGES" writes the two boxes (planar, so their bounds are exactly known:
    // x 0..100, y 0..170, z 0..20 mm) as an IGES BRep file (always MM).
    if (std::string(schema) == "IGES") {
      IGESControl_Controller::Init();
      IGESControl_Writer iges("MM", 1);
      TopoDS_Compound boxes;
      builder.MakeCompound(boxes);
      builder.Add(boxes, box);
      builder.Add(boxes, box2);
      out.face_count = 12;
      if (!iges.AddShape(boxes)) {
        out.error = "could not translate the reference shapes to IGES";
        return out;
      }
      iges.ComputeModel();
      std::string igs_file(path.data(), path.size());
      if (!iges.Write(igs_file.c_str())) out.error = "could not write the IGES file";
      return out;
    }
    // The writer's model takes these when it is made, so they are set first.
    if (!Interface_Static::SetCVal("write.step.schema", std::string(schema).c_str()) ||
        !Interface_Static::SetCVal("write.step.unit", std::string(unit).c_str()) ||
        !Interface_Static::SetIVal("write.step.assembly", 1)) {
      out.error = "OpenCASCADE refused the schema or unit setting";
      return out;
    }
    STEPControl_Writer writer;
    // The factor from OpenCASCADE's millimetres to the unit the file is written in.
    const std::string unit_name(unit);
    const double unit_mm = unit_name == "M" ? 1000.0 : unit_name == "INCH" ? 25.4 : 1.0;
    writer.Model()->SetWriteLengthUnit(unit_mm);
    if (writer.Transfer(assembly, STEPControl_AsIs) != IFSelect_RetDone) {
      out.error = "could not translate the reference shapes to STEP";
      return out;
    }
    std::string file(path.data(), path.size());
    if (writer.Write(file.c_str()) != IFSelect_RetDone) {
      out.error = "could not write the STEP file";
    }
  } catch (const Standard_Failure& e) {
    out.error = std::string("OpenCASCADE failed: ") +
                (e.GetMessageString() ? e.GetMessageString() : "unknown error");
  } catch (...) {
    out.error = "writing failed with an unknown error";
  }
  return out;
}

}  // namespace orion_step
