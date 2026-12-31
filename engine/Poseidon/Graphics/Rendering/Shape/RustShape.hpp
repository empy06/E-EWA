#pragma once

// Faces, textures and selections of shapes as Rust sees them.

#include <Poseidon/Graphics/Rendering/Primitives/RustMesh.hpp>
#include <Poseidon/Graphics/Rendering/Shape/Shape.hpp>
#include <Poseidon/Graphics/Textures/TextureBank.hpp>
#include <Poseidon/World/Terrain/Landscape.hpp>

namespace Poseidon::Rust
{

static_assert(sizeof(Offset) == sizeof(int32_t) && sizeof(Plane) == sizeof(prs_plane));
static_assert(sizeof(Ref<Texture>) == sizeof(const void*) && sizeof(Ref<Shape>) == sizeof(const void*));

// Compilers disagree about the padding before the corners.
inline int FirstCorner()
{
    static const int offset = []
    {
        const Poly poly;
        const void* corners = poly.GetVertexList();
        return static_cast<int>(static_cast<const char*>(corners) - reinterpret_cast<const char*>(&poly));
    }();
    return offset;
}

inline prs_faces Faces(const FaceArray& faces)
{
    const int size = static_cast<int>(sizeof(PolyProperties) + PolyVerticesSize(0));
    return {const_cast<char*>(faces.RawData()), faces.RawSize(), FirstCorner(), size};
}

inline const void* const* Textures(const Ref<Texture>* textures)
{
    return reinterpret_cast<const void* const*>(textures);
}

inline prs_color ColorOf(const void* texture)
{
    const Color color = static_cast<Texture*>(const_cast<void*>(texture))->GetColor();
    return {color.R(), color.G(), color.B(), color.A()};
}

inline prs_uv Logical(const void* texture, prs_uv uv)
{
    const Texture* from = static_cast<const Texture*>(texture);
    return {from->UToLogical(uv.u), from->VToLogical(uv.v)};
}

inline void ChangeFlags(FaceArray& faces, int keep, int add)
{
    const prs_faces all = Faces(faces);
    prs_faces_change_flags(&all, keep, add);
}

// Appends a vertex that Rust has made.
inline void AddVertex(TLVertexTable& mesh, const prs_new_vertex& from)
{
    const int index = mesh.AddPos();
    mesh.SetTransPosA(index, Same(from.point));
    mesh.SetClip(index, from.flags);
    TLVertex& vertex = mesh.SetVertex(index);
    vertex.color = PackedColor(static_cast<DWORD>(from.color));
    vertex.specular = PackedColor(static_cast<DWORD>(from.specular));
    vertex.t0 = {from.t0.u, from.t0.v};
    vertex.t1 = {from.t1.u, from.t1.v};
}

// toWorld has to outlive the result.
inline prs_ground Ground(const Landscape& land, const Matrix4& toWorld, float y)
{
    const auto surface = [](const void* land, float x, float z)
    { return static_cast<const Landscape*>(land)->SurfaceY(x, z); };
    return {GLandscape->GetTerrainGrid(), GLandscape->GetInvTerrainGrid(), y, Same(&toWorld), surface, &land};
}

// Copies of the faces of all named selections.
class Selections
{
  public:
    explicit Selections(const Shape& shape)
    {
        int count = 0;
        for (int i = 0; i < shape.NNamedSel(); i++)
        {
            count += shape.NamedSel(i).Faces().Size();
        }
        // The list has pointers to the faces, so these must not move any more.
        _faces.Realloc(count);
        _faces.Resize(count);
        _list.Realloc(shape.NNamedSel());
        for (int i = 0, start = 0; i < shape.NNamedSel(); i++)
        {
            const NamedSelection& selection = shape.NamedSel(i);
            const int size = selection.Faces().Size();
            for (int face = 0; face < size; face++)
            {
                _faces[start + face] = selection.Faces()[face];
            }
            _list.Add({size > 0 ? _faces.Data() + start : nullptr, size, selection.GetNeedsSections()});
            start += size;
        }
    }
    const prs_selection* Data() const { return _list.Data(); }
    int Size() const { return _list.Size(); }

  private:
    AutoArray<VertexIndex> _faces;
    AutoArray<prs_selection> _list;
};

inline bool AnyNeedsSections(const Shape& shape)
{
    for (int i = 0; i < shape.NNamedSel(); i++)
    {
        if (shape.NamedSel(i).GetNeedsSections())
        {
            return true;
        }
    }
    return false;
}

} // namespace Poseidon::Rust
