#include <Poseidon/Asset/Formats/P3D/RustModel.hpp>

#if POSEIDON_USE_RUST

#include <PoseidonRs/Bridge.hpp>

#include <stdexcept>

namespace Poseidon::Asset::Formats
{

using namespace Poseidon::Model;
using Rust::Reply;

// Rust sends these as their bytes.
static_assert(sizeof(Vertex) == 36 && sizeof(Triangle) == 24 && sizeof(Quad) == 28 && sizeof(Section) == 20);
static_assert(sizeof(Poseidon::Model::Vector3) == 12 && sizeof(BoundingBox) == 24 && sizeof(BoundingSphere) == 16);

static Mesh TakeMesh(Reply& reply)
{
    Mesh mesh;
    reply.Array(mesh.vertices);
    reply.Array(mesh.triangles);
    reply.Array(mesh.quads);
    reply.Array(mesh.sections);

    mesh.materials.resize(reply.Count());
    for (Material& material : mesh.materials)
    {
        material.name = reply.Text();
        material.texturePath = reply.Text();
    }
    mesh.selections.resize(reply.Count());
    for (NamedSelection& selection : mesh.selections)
    {
        selection.name = reply.Text();
        reply.Array(selection.vertexWeights);
        reply.Array(selection.vertexIndices);
        reply.Array(selection.triangleIndices);
        reply.Array(selection.faceSelectionOffsets);
        reply.Array(selection.sectionIndices);
        selection.needsSections = reply.Count() != 0;
    }
    mesh.properties.resize(reply.Count());
    for (NamedProperty& property : mesh.properties)
    {
        property.name = reply.Text();
        property.value = reply.Text();
    }
    mesh.proxies.resize(reply.Count());
    for (Proxy& proxy : mesh.proxies)
    {
        proxy.name = reply.Text();
        reply.Read(proxy.transform.m, sizeof(proxy.transform.m));
        proxy.selectionIndex = reply.Count();
        proxy.id = reply.Int();
    }
    reply.Array(mesh.edges.mlodIndices);
    reply.Array(mesh.edges.vertexIndices);
    mesh.frames.resize(reply.Count());
    for (AnimationFrame& frame : mesh.frames)
    {
        frame.time = reply.Float();
        reply.Array(frame.positions);
    }
    mesh.boundingBox = reply.Get<BoundingBox>();
    mesh.boundingSphere = reply.Get<BoundingSphere>();
    mesh.bCenter = reply.Get<Poseidon::Model::Vector3>();
    mesh.bRadius = reply.Float();
    mesh.orHints = static_cast<RenderHints>(reply.Count());
    mesh.andHints = static_cast<RenderHints>(reply.Count());
    mesh.special = static_cast<SpecialFlags>(reply.Count());
    mesh.iconColor = reply.Count();
    mesh.selectedColor = reply.Count();
    return mesh;
}

Poseidon::Model::Model LoadModelWithRust(bool isOdol, const char* data, int size, const std::string& sourcePath)
{
    Reply reply;
    if (!prs_p3d_load(isOdol, Rust::Bytes(data), size > 0 ? size : 0, Reply::Write, &reply))
        throw std::runtime_error(reply.Data());

    Poseidon::Model::Model model;
    model.sourcePath = sourcePath;
    model.sourceFormat = isOdol ? "ODOL" : "MLOD";
    model.sourceVersion = reply.Count();
    model.lodLevels.resize(reply.Count());
    for (LODLevel& lod : model.lodLevels)
    {
        lod.resolution = reply.Float();
        lod.mesh = TakeMesh(reply);
    }
    model.boundingBox = reply.Get<BoundingBox>();
    model.boundingSphere.radius = reply.Float();
    model.geometrySphere.radius = reply.Float();
    model.boundingCenter = reply.Get<Poseidon::Model::Vector3>();
    model.geometryCenter = reply.Get<Poseidon::Model::Vector3>();
    model.aimingCenter = reply.Get<Poseidon::Model::Vector3>();
    model.centerOfMass = reply.Get<Poseidon::Model::Vector3>();
    model.mass = reply.Float();
    model.invMass = reply.Float();
    model.armor = reply.Float();
    model.invArmor = reply.Float();
    reply.Read(model.invInertia, sizeof(model.invInertia));
    reply.Array(model.massArray);
    model.andHints = static_cast<RenderHints>(reply.Count());
    model.orHints = static_cast<RenderHints>(reply.Count());
    model.canOcclude = reply.Count();
    model.canBeOccluded = reply.Count();
    model.allowAnimation = reply.Count();
    model.lockAutoCenter = reply.Count();
    model.autoCenterEnabled = reply.Count();
    model.mapType = reply.Count();
    for (int8_t* lod :
         {&model.memoryIdx, &model.geometryIdx, &model.geometryFireIdx, &model.geometryViewIdx,
          &model.geometryViewPilotIdx, &model.geometryViewGunnerIdx, &model.geometryViewCommanderIdx,
          &model.geometryViewCargoIdx, &model.landContactIdx, &model.roadwayIdx, &model.pathsIdx, &model.hitpointsIdx})
        *lod = static_cast<int8_t>(reply.Int());
    model.color = reply.Count();
    model.colorTop = reply.Count();
    model.viewDensity = reply.Float();
    model.special = reply.Float();
    model.remarksFlags = reply.Int();
    return model;
}

} // namespace Poseidon::Asset::Formats

#endif // POSEIDON_USE_RUST
