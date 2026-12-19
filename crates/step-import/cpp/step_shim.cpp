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
#include <STEPControl_Writer.hxx>
#include <Standard_Failure.hxx>
#include <TColStd_SequenceOfAsciiString.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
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

Tessellation tessellate_step(rust::Str path, double linear_tolerance_mm,
                             double angular_tolerance_rad) {
  Tessellation out{};
  out.max_deviation_mm = 0.0;
  try {
    silence_messages();
    STEPControl_Reader reader;
    std::string file(path.data(), path.size());
    IFSelect_ReturnStatus status = reader.ReadFile(file.c_str());
    if (status != IFSelect_RetDone) {
      out.error = "the file is not readable STEP data";
      return out;
    }
    TColStd_SequenceOfAsciiString lengths, angles, solid_angles;
    reader.FileUnits(lengths, angles, solid_angles);
    if (lengths.Length() > 0) out.length_unit = lengths.Value(1).ToCString();

    if (reader.TransferRoots() == 0) {
      out.error = "the file has no shape OpenCASCADE can read";
      return out;
    }
    // Shapes come back in millimetres (OpenCASCADE's default xstep.cascade.unit).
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
    for (Standard_Integer i = 1; i <= faces.Extent(); ++i) {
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
