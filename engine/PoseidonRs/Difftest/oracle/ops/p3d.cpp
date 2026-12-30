#include "Oracle.hpp"

#include <Poseidon/Asset/Formats/P3D/MLODLoader.hpp>
#include <Poseidon/Asset/Formats/P3D/ODOLLoader.hpp>

using namespace Poseidon::Asset::Formats;
using Oracle::Dump;

// Raw little-endian elements: each on its own line while there are few, otherwise a hash for
// every 32.
static void Records(Dump& out, std::string_view key, const void* data, size_t count, size_t size)
{
    out.Int(key, count);
    const char* bytes = static_cast<const char*>(data);
    if (count <= 32)
    {
        for (size_t i = 0; i < count; i++)
        {
            out.Text(key, std::string_view(bytes + i * size, size));
        }
        return;
    }
    for (size_t i = 0; i < count; i += 32)
    {
        out.Blob(key, bytes + i * size, std::min<size_t>(32, count - i) * size);
    }
}

template <typename T>
static void Records(Dump& out, std::string_view key, const std::vector<T>& values)
{
    // No padding, so the bytes are exactly the fields.
    static_assert(sizeof(T) <= 2 || sizeof(T) % 4 == 0);
    Records(out, key, values.data(), values.size(), sizeof(T));
}

template <typename Vec>
static void Vec3(Dump& out, std::string_view key, const Vec& v)
{
    const float xyz[] = {v.x, v.y, v.z};
    out.Floats(key, xyz, 3);
}

static void DumpMesh(Dump& out, const Poseidon::Model::Mesh& mesh)
{
    using namespace Poseidon::Model;
    static_assert(sizeof(Vertex) == 36 && sizeof(Triangle) == 24 && sizeof(Quad) == 28 && sizeof(Section) == 20);
    Records(out, "vertex", mesh.vertices);
    Records(out, "triangle", mesh.triangles);
    Records(out, "quad", mesh.quads);
    out.Int("materials", mesh.materials.size());
    for (const Material& material : mesh.materials)
    {
        out.Text("material", material.name);
        out.Text("texture", material.texturePath);
    }
    out.Int("selections", mesh.selections.size());
    for (const NamedSelection& selection : mesh.selections)
    {
        out.Text("selection", selection.name);
        Records(out, "vertices", selection.vertexIndices);
        Records(out, "weights", selection.vertexWeights);
        Records(out, "triangles", selection.triangleIndices);
        Records(out, "offsets", selection.faceSelectionOffsets);
        Records(out, "sections", selection.sectionIndices);
        out.Int("needs sections", selection.needsSections);
    }
    out.Int("properties", mesh.properties.size());
    for (const NamedProperty& property : mesh.properties)
    {
        out.Text("property", property.name);
        out.Text("value", property.value);
    }
    out.Int("proxies", mesh.proxies.size());
    for (const Proxy& proxy : mesh.proxies)
    {
        out.Text("proxy", proxy.name);
        out.Floats("transform", proxy.transform.m[0], 12);
        out.Int("selection", proxy.selectionIndex);
        out.Int("id", proxy.id);
    }
    Records(out, "section", mesh.sections);
    Records(out, "mlod edge", mesh.edges.mlodIndices);
    Records(out, "vertex edge", mesh.edges.vertexIndices);
    out.Int("frames", mesh.frames.size());
    for (const AnimationFrame& frame : mesh.frames)
    {
        out.Float("time", frame.time);
        Records(out, "position", frame.positions);
    }
    Vec3(out, "box min", mesh.boundingBox.min);
    Vec3(out, "box max", mesh.boundingBox.max);
    Vec3(out, "sphere center", mesh.boundingSphere.center);
    out.Float("sphere radius", mesh.boundingSphere.radius);
    Vec3(out, "center", mesh.bCenter);
    out.Float("radius", mesh.bRadius);
    out.Int("or hints", static_cast<uint32_t>(mesh.orHints));
    out.Int("and hints", static_cast<uint32_t>(mesh.andHints));
    out.Int("special", static_cast<uint32_t>(mesh.special));
    out.Int("icon color", mesh.iconColor);
    out.Int("selected color", mesh.selectedColor);
}

static void DumpModel(Dump& out, const Poseidon::Model::Model& model)
{
    out.Int("MODEL", model.lodLevels.size());
    out.Text("format", model.sourceFormat);
    out.Int("version", model.sourceVersion);
    for (const auto& lod : model.lodLevels)
    {
        out.Float("LOD", lod.resolution);
        DumpMesh(out, lod.mesh);
    }
    Vec3(out, "box min", model.boundingBox.min);
    Vec3(out, "box max", model.boundingBox.max);
    Vec3(out, "sphere center", model.boundingSphere.center);
    out.Float("sphere radius", model.boundingSphere.radius);
    out.Float("geometry radius", model.geometrySphere.radius);
    Vec3(out, "bounding center", model.boundingCenter);
    Vec3(out, "geometry center", model.geometryCenter);
    Vec3(out, "aiming center", model.aimingCenter);
    const float mass[] = {model.mass, model.invMass, model.armor, model.invArmor};
    out.Floats("mass", mass, 4);
    Vec3(out, "center of mass", model.centerOfMass);
    out.Floats("inertia", model.invInertia, 9);
    Records(out, "mass array", model.massArray);
    out.Int("and hints", static_cast<uint32_t>(model.andHints));
    out.Int("or hints", static_cast<uint32_t>(model.orHints));
    out.Int("can occlude", model.canOcclude);
    out.Int("can be occluded", model.canBeOccluded);
    out.Int("allow animation", model.allowAnimation);
    out.Int("lock auto center", model.lockAutoCenter);
    out.Int("auto center", model.autoCenterEnabled);
    out.Int("map type", model.mapType);
    const int8_t lods[] = {model.memoryIdx,           model.geometryIdx,
                           model.geometryFireIdx,     model.geometryViewIdx,
                           model.geometryViewPilotIdx, model.geometryViewGunnerIdx,
                           model.geometryViewCommanderIdx, model.geometryViewCargoIdx,
                           model.landContactIdx,      model.roadwayIdx,
                           model.pathsIdx,            model.hitpointsIdx};
    out.Text("special lods", std::string_view(reinterpret_cast<const char*>(lods), sizeof(lods)));
    out.Int("color", model.color);
    out.Int("color top", model.colorTop);
    out.Float("view density", model.viewDensity);
    out.Float("special", model.special);
    out.Int("remarks", model.remarksFlags);
}

static void Compile(Dump& out, Poseidon::Model::Model model, const char* format)
{
    model.sourceFormat = format;
    out.Int("compiled before", model.isCompiled());
    // The second time, most things are already there.
    for (int pass = 0; pass < 2; pass++)
    {
        out.Int("COMPILE", model.compile());
        // Dumped even after a failure: the viewer ignores the result.
        out.Int("compiled", model.isCompiled());
        DumpModel(out, model);
    }
}

// Loaded, compiled, and compiled as if it came from the other format. The last one reaches code
// that no file can, such as the exception for models on the ground.
static void LoadAndCompile(Dump& out, const Poseidon::Model::Model& model)
{
    DumpModel(out, model);
    Compile(out, model, "MLOD");
    Compile(out, model, "ODOL");
}

struct MlodLod
{
    MLOD::SP3XSection section;
    MLOD::VertexTable points;
    MLOD::NormalTable normals;
    MLOD::FaceTable faces;
    MLOD::TAGGData tags;
};

static void DumpLod(Dump& out, const MlodLod& lod)
{
    static_assert(sizeof(MLOD::PointEx) == 16 && sizeof(MLOD::DataVertex) == 16);
    out.Int("SP3X", lod.section.headSize);
    out.Int("version", lod.section.version);
    out.Int("flags", lod.section.flags);
    Records(out, "point", lod.points.points);
    Records(out, "normal", lod.normals.normals);
    out.Int("faces", lod.faces.faces.size());
    for (const MLOD::DataFaceEx& face : lod.faces.faces)
    {
        out.Text("texture", face.texture);
        out.Int("n", face.n);
        Records(out, "corner", face.vs, 4, sizeof(face.vs[0]));
        out.Int("flags", face.flags);
    }
    const MLOD::TAGGData& tags = lod.tags;
    out.Int("selections", tags.namedSelections.size());
    for (const auto& selection : tags.namedSelections)
    {
        out.Text("selection", selection.name);
        Records(out, "weights", selection.pointWeights);
        Records(out, "faces", std::vector<uint8_t>(selection.faceFlags.begin(), selection.faceFlags.end()));
    }
    out.Int("properties", tags.namedProperties.size());
    for (const auto& property : tags.namedProperties)
    {
        out.Text("property", property.property);
        out.Text("value", property.value);
    }
    out.Int("phases", tags.animationPhases.size());
    for (const auto& phase : tags.animationPhases)
    {
        out.Float("time", phase.time);
        Records(out, "position", phase.positions);
    }
    out.Int("has animations", tags.hasAnimations);
    out.Int("has mass", tags.hasMass);
    Records(out, "mass", tags.mass.massPerPoint);
    out.Int("has material", tags.hasMaterialIndex);
    if (tags.hasMaterialIndex)
    {
        Records(out, "material", &tags.materialIndex, 1, sizeof(tags.materialIndex));
    }
    out.Float("resolution", tags.resolution);
}

// Both ops read the structures first, then load the file again the way the engine does.
ORACLE_OP(p3d_mlod)
{
    const int size = static_cast<int>(in.data.size());
    Poseidon::QIStream stream(in.data.data(), size);
    BinaryReader reader(stream);
    const MLOD::MLODHeader header = MLOD::readHeader(reader);
    std::vector<MlodLod> lods(header.lodCount);
    for (MlodLod& lod : lods)
    {
        lod.section = MLOD::readSP3XHeader(reader);
        lod.points = MLOD::readVertexTable(reader, lod.section.nPos);
        lod.normals = MLOD::readNormalTable(reader, lod.section.nNorm);
        lod.faces = MLOD::readFaceTable(reader, lod.section.nFace);
        lod.tags = MLOD::readTAGGSection(reader, lod.section.nPos, lod.section.nFace);
    }

    out.Int("major", header.versionMajor);
    out.Int("minor", header.versionMinor);
    out.Int("padding", header.padding);
    out.Int("lods", lods.size());
    for (const MlodLod& lod : lods)
    {
        DumpLod(out, lod);
    }
    LoadAndCompile(out, MLODLoader::loadFromBuffer(in.data.data(), size, in.path));
}

static void DumpLod(Dump& out, const P3D::CompleteLOD& lod)
{
    Records(out, "clip flags", lod.vertexTable.clipFlags);
    Records(out, "uv", lod.vertexTable.uvCoords);
    Records(out, "point", lod.vertexTable.points);
    Records(out, "normal", lod.vertexTable.normals);
    out.Int("or hints", lod.bounds.orHints);
    out.Int("and hints", lod.bounds.andHints);
    Vec3(out, "box min", lod.bounds.minPos);
    Vec3(out, "box max", lod.bounds.maxPos);
    Vec3(out, "center", lod.bounds.bCenter);
    out.Float("radius", lod.bounds.bRadius);
    out.Int("textures", lod.textures.texturePaths.size());
    for (const std::string& path : lod.textures.texturePaths)
    {
        out.Text("texture", path);
    }
    Records(out, "mlod edge", lod.edges.mlodIndex.edges);
    Records(out, "vertex edge", lod.edges.vertexIndex.edges);
    out.Int("faces", lod.faces.count);
    out.Int("offset to sections", lod.faces.offsetToSections);
    for (const P3D::Face& face : lod.faces.faces)
    {
        out.Int("flags", face.flags);
        out.Int("texture", face.textureIndex);
        out.Int("n", face.vertexCount);
        Records(out, "index", face.vertexIndices);
    }
    out.Int("sections", lod.sections.sections.size());
    for (const P3D::Section& section : lod.sections.sections)
    {
        out.Int("begin", section.faceIndexLowerBound);
        out.Int("end", section.faceIndexUpperBound);
        out.Int("material", section.material);
        out.Int("texture", section.textureIndex);
        out.Int("special", section.special);
    }
    out.Int("selections", lod.namedSelections.selections.size());
    for (const P3D::NamedSelection& selection : lod.namedSelections.selections)
    {
        out.Text("selection", selection.name);
        Records(out, "faces", selection.faceIndices);
        Records(out, "face weights", selection.faceWeights);
        Records(out, "face offsets", selection.faceSelectionIndices);
        out.Int("needs sections", selection.needSelection);
        Records(out, "sections", selection.faceSelectionIndices2);
        Records(out, "vertices", selection.vertexIndices);
        Records(out, "vertex weights", selection.vertexWeights);
    }
    out.Int("properties", lod.namedProperties.properties.size());
    for (const P3D::NamedProperty& property : lod.namedProperties.properties)
    {
        out.Text("property", property.property);
        out.Text("value", property.value);
    }
    out.Int("frames", lod.frames.frames.size());
    for (const P3D::Frame& frame : lod.frames.frames)
    {
        out.Float("time", frame.frameTime);
        Records(out, "position", frame.bonePositions);
    }
    out.Int("color top", lod.endData.colorTop);
    out.Int("color", lod.endData.color);
    out.Int("special", lod.endData.special);
    out.Int("proxies", lod.proxies.proxies.size());
    for (const P3D::Proxy& proxy : lod.proxies.proxies)
    {
        out.Text("proxy", proxy.name);
        out.Floats("transform", &proxy.transform[0].x, 12);
        out.Int("id", proxy.sequenceId);
        out.Int("selection", proxy.namedSelectionIndex);
    }
}

// The model-wide fields are compared after conversion, which keeps all of them.
ORACLE_OP(p3d_odol)
{
    const int size = static_cast<int>(in.data.size());
    Poseidon::QIStream stream(in.data.data(), size);
    BinaryReader reader(stream);
    const P3D::Model file = P3D::readModel(reader);
    out.Int("version", file.header.version);
    out.Int("lods", file.header.lodCount);
    for (const P3D::CompleteLOD& lod : file.lods)
    {
        DumpLod(out, lod);
    }
    Records(out, "resolutions", file.resolutions);
    out.Int("special", file.special); // a float after conversion
    LoadAndCompile(out, ODOLLoader::loadFromBuffer(in.data.data(), size, in.path));
}
