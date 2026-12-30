#include "Oracle.hpp"

#include <Poseidon/Foundation/Containers/Array.hpp>
#include <Poseidon/Foundation/Math/Math3D.hpp>
#include <Poseidon/IO/Streams/QStream.hpp>
#include <Poseidon/World/Terrain/WrpReader.hpp>

#ifdef __GLIBC__
#include <malloc.h>
#endif

using namespace Poseidon;

static std::string_view View(const RStringB& text)
{
    return std::string_view(text, text.GetLength());
}

template <class Type>
static void DumpArray(Oracle::Dump& out, const char* key, const AutoArray<Type>& array)
{
    out.Blob(key, array.Data(), array.Size() * sizeof(Type));
}

ORACLE_OP(wrp)
{
#ifdef __GLIBC__
    // Arrays whose data is cut short stay uninitialised. Make fresh memory zero.
    mallopt(M_PERTURB, 0xff);
#endif
    QIStream stream(in.data.data(), static_cast<int>(in.data.size()));
    WrpReader world;
    const bool loaded = world.Load(stream);
    out.Int("load", loaded);
    out.Int("pos", stream.tellg());
    out.Int("fail", stream.fail());
    out.Int("eof", stream.eof());
    if (!loaded)
    {
        out.Text("error", world.GetError());
        return;
    }
    out.Text("format", world.GetFormatName());
    out.Int("grid x", world.GetGridX());
    out.Int("grid z", world.GetGridZ());
    out.Int("terrain x", world.GetTerrainX());
    out.Int("terrain z", world.GetTerrainZ());
    out.Blob("heights", world.GetHeightmapData(), world.GetHeightmapSize() * sizeof(float));
    out.Float("min", world.GetMinHeight());
    out.Float("max", world.GetMaxHeight());
    DumpArray(out, "geography", world.GetGeography());
    DumpArray(out, "sound map", world.GetSoundMap());
    DumpArray(out, "texture indices", world.GetTexIndices());
    DumpArray(out, "random", world.GetRandom());
    DumpArray(out, "mountains", world.GetMountains());
    for (int i = 0; i < world.GetTextureCount(); i++)
    {
        out.Text("texture", View(world.GetTextureName(i)));
    }
    for (int i = 0; i < world.GetObjectNameCount(); i++)
    {
        out.Text("object name", View(world.GetObjectName(i)));
    }
    for (int i = 0; i < world.GetObjectCount(); i++)
    {
        const WrpObjectInfo& object = world.GetObject(i);
        out.Int("object", object.id);
        out.Text("name", View(object.name));
        out.Floats("position", reinterpret_cast<const float*>(&object.position), 3);
        out.Float("heading", object.heading);
        out.Int("matrix", object.hasMatrix);
        if (object.hasMatrix)
        {
            out.Floats("transform", reinterpret_cast<const float*>(&object.transform), 12);
        }
    }
}
