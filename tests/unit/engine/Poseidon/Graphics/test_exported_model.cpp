#include <catch2/catch_approx.hpp>
#include <catch2/catch_test_macros.hpp>
#include "test_fixtures.hpp"

#include <Poseidon/Graphics/Rendering/Shape/Shape.hpp>
#include <Poseidon/Graphics/Textures/TextureBank.hpp>
#include <Poseidon/IO/Streams/QStream.hpp>

#include <fstream>
#include <iterator>
#include <vector>

using namespace Poseidon;

namespace
{
void RequireAt(Vector3Val pos, float x, float y, float z)
{
    REQUIRE(pos.X() == Catch::Approx(x).margin(0.005));
    REQUIRE(pos.Y() == Catch::Approx(y).margin(0.005));
    REQUIRE(pos.Z() == Catch::Approx(z).margin(0.005));
}
} // namespace

// The jeep that tests/BlenderAddon/test_export_p3d.py builds in Blender and exports. This test
// covers what the exporter takes for granted about the engine.
TEST_CASE("Shape: loads a jeep from the Blender exporter", "[Graphics][Shape][export]")
{
    NoTextures = true;
    std::ifstream fs(GET_FIXTURE("mlod/exported_jeep.p3d"), std::ios::binary);
    std::vector<char> data((std::istreambuf_iterator<char>(fs)), std::istreambuf_iterator<char>());
    REQUIRE(!data.empty());
    QIStream f(data.data(), static_cast<int>(data.size()));
    LODShape lod(f, false);

    // The engine moves the origin to the middle of the model.
    const Vector3 origin = lod.BoundingCenter();
    auto modelled = [&](Vector3Val pos) { return pos + origin; };

    SECTION("wheels turn around their hubs")
    {
        for (int level = 0; level < lod.NLevels(); level++)
        {
            const Shape* shape = lod.Level(level);
            const int wheel = shape->FindNamedSel("levy predni");
            if (wheel < 0 || level == lod.FindLandContactLevel())
                continue;
            RequireAt(modelled(shape->CalculateCenter(shape->NamedSel(wheel))), -0.8f, 0.4f, 1.4f);
        }
        const Shape* contact = lod.Level(lod.FindLandContactLevel());
        REQUIRE(contact->NPos() == 4);
        const int wheel = contact->FindNamedSel("pravy zadni");
        RequireAt(modelled(contact->CalculateCenter(contact->NamedSel(wheel))), 0.8f, 0.0f, -1.2f);
    }

    SECTION("collision shapes are solid")
    {
        const ConvexComponents& parts = lod.GetGeomComponents();
        REQUIRE(parts.Size() == 2);
        for (int i = 0; i < parts.Size(); i++)
        {
            const Vector3 centre = parts[i]->GetCenter();
            REQUIRE(parts[i]->IsInside(centre));
            for (int axis = 0; axis < 3; axis++)
            {
                Vector3 outside = centre;
                outside[axis] += 5;
                REQUIRE_FALSE(parts[i]->IsInside(outside));
                outside[axis] -= 10;
                REQUIRE_FALSE(parts[i]->IsInside(outside));
            }
        }
        REQUIRE(lod.Mass() == Catch::Approx(1200));
        // The body is 1.6 x 3.6 x 0.7 at (0, 1, 0.2), the seats 1.4 x 1 x 0.3 at (0, 1.5, -0.4).
        RequireAt(modelled(lod.CenterOfMass()), 0, 1.047f, 0.143f);
    }

    SECTION("normals agree with the faces")
    {
        Shape* shape = lod.Level(0);
        const int body = shape->FindNamedSel("volant");
        REQUIRE(body >= 0);
        int checked = 0;
        for (Offset o = shape->BeginFaces(); o < shape->EndFaces(); shape->NextFace(o))
        {
            const Poly& face = shape->Face(o);
            if (face.N() != 4)
                continue;
            const Vector3 plane = face.GetNormal(*shape);
            for (int i = 0; i < face.N(); i++)
                REQUIRE(plane * shape->Norm(face.GetVertex(i)) > 0);
            checked++;
        }
        REQUIRE(checked > 10);
    }

    SECTION("points are found by name")
    {
        RequireAt(modelled(lod.MemoryPoint("vyfuk konec")), 0.5f, 0.4f, -1.8f);
        const Shape* memory = lod.MemoryLevel();
        REQUIRE(memory->NamedSel(memory->FindNamedSel("pos cargo")).Size() == 2);
    }
}
