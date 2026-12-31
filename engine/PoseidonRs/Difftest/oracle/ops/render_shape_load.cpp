#include "render_shape.hpp"

#include <Poseidon/Core/Data3D.h>
#include <Poseidon/Graphics/Rendering/Shape/ShapeShared.hpp>
#include <Poseidon/IO/Streams/QBStream.hpp>
#include <Poseidon/World/Scene/Object.hpp>

#include <array>
#include <string>

using namespace Poseidon;
using Oracle::Computed;
using Oracle::Dump;
using Oracle::Script;

namespace Oracle
{
ORACLE_EXPOSE(LoadLevel, &Shape::LoadTagged)
ORACLE_EXPOSE(ReverseLevel, &Shape::Reverse)
ORACLE_EXPOSE(LoadObject, static_cast<void (LODShape::*)(QIStream&, bool)>(&LODShape::Load))
ORACLE_EXPOSE(LevelProxies, &Shape::_proxy)
} // namespace Oracle

template <class T>
static void Append(std::string& file, const T& value)
{
    file.append(reinterpret_cast<const char*>(&value), sizeof(value));
}

static void AppendTag(std::string& tags, std::string_view name, const std::string& data)
{
    char field[64] = {};
    memcpy(field, name.data(), name.size());
    Append(tags, field);
    Append(tags, static_cast<int>(data.size()));
    tags += data;
}

static std::string Level(const DataHeaderEx& head, const std::string& mesh, std::string tags, float resolution)
{
    std::string file;
    Append(file, head);
    AppendTag(tags, "#EndOfFile#", "");
    file += mesh + "TAGG" + tags;
    Append(file, resolution);
    return file;
}

// A level without textures.
static void Load(Script& script, Dump& out)
{
    const bool reversed = script.Flag(), geometryOnly = script.Flag();
    static const int pointFlags[] = {0,           POINT_ONLAND, POINT_NOLIGHT,       POINT_AMBIENT, 7 * POINT_USER_STEP,
                                     POINT_NOFOG, POINT_SKYFOG, POINT_SPECIAL_HIDDEN};
    static const unsigned faceFlags[] = {0,
                                         FACE_NOLIGHT,
                                         FACE_AMBIENT,
                                         FACE_FULLLIGHT,
                                         FACE_ISSHADOW,
                                         FACE_NOSHADOW,
                                         FACE_BOTHSIDESLIGHT,
                                         FACE_Z_BIAS_STEP,
                                         FACE_Z_BIAS_MASK,
                                         FACE_DISABLE_TEXMERGE,
                                         3 * FACE_USER_STEP,
                                         FACE_USER_MASK,
                                         0x1000};
    std::string points, normals, faces;
    DataHeaderEx head = {};
    memcpy(head.magic, "SP3X", 4);
    head.headSize = sizeof(head);
    head.nPos = 1 + script.Choice(8);
    for (int i = 0; i < head.nPos; i++)
    {
        DataPointEx point;
        point.flags = pointFlags[script.Choice(8)];
        point.SetPoint(Oracle::Vector(script));
        Append(points, point);
    }
    head.nNorm = 1 + script.Choice(4);
    for (int i = 0; i < head.nNorm; i++)
    {
        const auto numbers = script.Floats<3>();
        Append(normals, numbers);
    }
    head.nFace = script.Choice(9);
    for (int i = 0; i < head.nFace; i++)
    {
        DataFaceEx face;
        memset(static_cast<void*>(&face), 0, sizeof(face));
        face.flags = faceFlags[script.Choice(13)];
        face.flags |= faceFlags[script.Choice(12)];
        face.n = 3 + script.Choice(2);
        for (int corner = 0; corner < face.n; corner++)
        {
            face.vs[corner].point = script.Choice(head.nPos);
            face.vs[corner].normal = script.Choice(head.nNorm);
            const auto uv = script.Floats<2>();
            face.vs[corner].mapU = uv[0];
            face.vs[corner].mapV = uv[1];
        }
        Append(faces, face);
    }
    const std::string file = Level(head, points + normals + faces, "", 1);

    Oracle::SetUpConfig();
    QIStream stream(file.data(), static_cast<int>(file.size()));
    Shape shape;
    AutoArray<float> masses;
    (shape.*Get(Oracle::LoadLevel{}))(stream, reversed, 0x100, geometryOnly, masses, true);
    Oracle::DumpShape(out, shape);
    out.Int("special", static_cast<uint32_t>(shape.Special()));
    (shape.*Get(Oracle::ReverseLevel{}))();
    Oracle::DumpShape(out, shape);
}

static std::string PropertyTag(std::string_view name, std::string_view value)
{
    std::string data(128, 0), tag;
    memcpy(data.data(), name.data(), name.size());
    memcpy(data.data() + 64, value.data(), value.size());
    AppendTag(tag, "#Property#", data);
    return tag;
}

// Points that are as far from the origin as they may be, and small faces between them.
static std::string ObjectLevel(Script& script, float size, int faceCount, bool hasProxy, const std::string& properties,
                               float resolution, int flags)
{
    DataHeaderEx head = {};
    memcpy(head.magic, "SP3X", 4);
    head.headSize = sizeof(head);
    std::string mesh;
    const auto point = [&](const Vector3& position)
    {
        DataPointEx point;
        point.flags = flags;
        point.SetPoint(position);
        Append(mesh, point);
        head.nPos++;
    };
    point(Vector3(size, 0, 0));
    point(Vector3(-size, 0, 0));
    // So the middle is at the origin.
    point(Vector3(0, 0.5f, 0.5f));
    point(Vector3(0, -0.5f, -0.5f));
    if (hasProxy)
    {
        for (int i = 0; i < 3; i++)
        {
            const Vector3 position = Oracle::Vector(script);
            const bool isInside = fabs(position[0]) <= 0.5f && fabs(position[1]) <= 0.5f && fabs(position[2]) <= 0.5f;
            point(isInside ? position : Vector3(0, 0.25f * i, 0.0625f * i * i));
        }
    }
    Append(mesh, std::array<float, 3>{0, 1, 0});
    head.nNorm = 1;
    for (int i = 0; i < faceCount + hasProxy; i++)
    {
        DataFaceEx face;
        memset(static_cast<void*>(&face), 0, sizeof(face));
        face.n = 3;
        const bool isProxy = i == faceCount;
        for (int corner = 0; corner < 3; corner++)
        {
            face.vs[corner].point = isProxy ? 4 + corner : corner % 2;
        }
        Append(mesh, face);
        head.nFace++;
    }
    std::string tags = properties;
    if (hasProxy)
    {
        std::string data(head.nPos + head.nFace, 0);
        data[4] = data[5] = data[6] = data[data.size() - 1] = 1;
        AppendTag(tags, "proxy:nothing.7", data);
    }
    return Level(head, mesh, tags, resolution);
}

// What an object with several levels says and what follows from its size.
static void Rules(Script& script, Dump& out)
{
    static const char* const types[] = {"tree",
                                        "small tree",
                                        "bush",
                                        "building",
                                        "house",
                                        "forest border",
                                        "forest triangle",
                                        "church",
                                        "chapel",
                                        "cross",
                                        "rock",
                                        "bunker",
                                        "fortress",
                                        "fountain",
                                        "quay",
                                        "view-tower",
                                        "lighthouse",
                                        "fuelstation",
                                        "hospital",
                                        "fence",
                                        "wall",
                                        "hide",
                                        "busstop",
                                        "forest square",
                                        "",
                                        "forest",
                                        "tree "};
    static const float sizes[] = {1, 2, 2.0625f, 5, 5.0625f, 40};
    static const int flags[] = {0, 0, 0, POINT_ONLAND, POINT_DECAL, POINT_NOFOG};
    const std::string type = types[script.Choice(27)];
    const float size = sizes[script.Choice(6)];
    const int flag = flags[script.Choice(6)];
    std::string properties = PropertyTag("map", type);
    static const char* const values[] = {"", "0", "1"};
    for (const char* name : {"canocclude", "canbeoccluded", "animated"})
    {
        properties += PropertyTag(name, values[script.Choice(3)]);
    }
    const bool hasProxy = script.Flag();
    std::string file = "MLOD";
    Append(file, 0x101);
    const bool hasView = script.Choice(4) > 0;
    Append(file, 1 + hasView);
    file += ObjectLevel(script, size, script.Choice(9), hasProxy, properties, 1, flag);
    if (hasView)
    {
        // Decals are dropped from all levels but the first.
        file += ObjectLevel(script, size, script.Choice(9), false, "", VIEW_GEOM_SPEC, flag == POINT_DECAL ? 0 : flag);
    }

    Oracle::SetUpConfig();
    // At the end of a file, the last resolution would be taken for missing.
    Append(file, 0);
    LODShapeWithShadow& body = *new LODShapeWithShadow;
    QIStream stream(file.data(), static_cast<int>(file.size()));
    (body.*Get(Oracle::LoadObject{}))(stream, false);
    out.Int("map", body.GetMapType());
    out.Int("occludes", body.CanOcclude());
    out.Int("occluded", body.CanBeOccluded());
    out.Int("animated", body.GetAllowAnimation());
    const auto& proxies = body.Level(0)->*Get(Oracle::LevelProxies{});
    out.Int("proxies", proxies.Size());
    for (int i = 0; i < proxies.Size(); i++)
    {
        Computed(out, "proxy", proxies[i]->obj->Transform());
    }
}

ORACLE_OP(render_shape_load)
{
    Oracle::Play(in, [&](Script& script) { script.Choice(3) == 0 ? Rules(script, out) : Load(script, out); });
}
