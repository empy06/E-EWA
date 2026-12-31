#pragma once

// The real EngineGL33 on the OpenGL of FakeGL.hpp, with a scene, and what the scripts need to use
// it. Include it in every op of this folder. The same op is built twice, with POSEIDON_USE_RUST off
// and on, and both programs must write the same calls; Difftest/src/ops/gl33.rs makes the scripts.

#include "FakeGL.hpp"
#include "../ops/render_scene.hpp"

#include <Poseidon/Core/Application.hpp>
#include <Poseidon/Foundation/Common/GamePaths.hpp>
#include <Poseidon/Foundation/Logging/Logging.hpp>
#include <Poseidon/Graphics/Core/EngineFactory.hpp>
#include <Poseidon/Graphics/Rendering/Lighting/Lights.hpp>
#include <Poseidon/Graphics/Rendering/Shape/Shape.hpp>
#include <Poseidon/Graphics/Textures/TextureBank.hpp>
#include <Poseidon/Graphics/Textures/TexturePreload.hpp>
#include <Poseidon/IO/FileServerMT.hpp>
#include <Poseidon/World/Scene/Camera/Camera.hpp>
#include <Poseidon/World/Scene/Scene.hpp>
#include <PoseidonGL33/EngineGL33.hpp>

#include <SDL3/SDL.h>

#include <cstdlib>
#include <filesystem>

namespace Oracle
{
using namespace Poseidon;

ORACLE_EXPOSE(ShapeBuffer, &VertexTable::_buffer)
ORACLE_EXPOSE(Preloaded, &PreloadedTextures::_data)

struct StageApplication : Application
{
    StageApplication() : Application(CLIENT) {}
    int Run(const char*) override { return 0; }
    bool InitializeMemorySystem() override { return true; }
    bool ParseCommandLine(const char*) override { return true; }
    bool ReadConfiguration() override { return true; }
    bool InitializeSubsystems() override { return true; }
    void RunMainLoop() override {}
    void ShutdownSubsystems() override {}
};

// A file from tests/fixtures.
inline RStringB Fixture(const char* name)
{
    // Can be relative. An op that changes the folder calls this before.
    static const std::filesystem::path oracle = std::filesystem::absolute(__FILE__).parent_path().parent_path();
    return (oracle / "../../../../tests/fixtures" / name).lexically_normal().c_str();
}

// An engine with a window that does not exist, and an empty scene. Its files are in a folder that goes
// away with it.
class Stage
{
  public:
    explicit Stage(Dump& out)
    {
        FakeGL::Get().out = &out;
        // It stays if the process crashes.
        const char* parent = getenv("TMPDIR");
        _folder = std::string(parent ? parent : "/tmp") + "/gl33-XXXXXX";
        mkdtemp(_folder.data());
        for (const char* name : {"HOME", "POSEIDON_USER_DIR", "POSEIDON_CACHE_DIR"})
            setenv(name, _folder.c_str(), 1);
        setenv("SDL_VIDEODRIVER", FakeGL::IsReal() ? "offscreen" : "dummy", 1);
        setenv("POSEIDON_TEST", "1", 1); // no log on the screen
        static Foundation::LoggingSystem logging;
        logging.Initialize();
        Foundation::LoggingSystem::ResetErrorCount();
        Foundation::GamePaths::Instance().Initialize("Stage", "Stage");
        static StageApplication app;
        GFileServer = new FileServerST(0);
    }
    ~Stage() { std::filesystem::remove_all(_folder); }

    // The engine is made here and not before, so that an op can set up FakeGL first.
    Engine& Start(int width = 640, int height = 480)
    {
        GEngine = CreateEngineGL33(width, height, true, 32);
        NoteErrors(1); // the debug overlay, which FakeGL lets fail
        GScene = new Scene();
        GScene->SetMainLight(new LightSun);
        Camera camera;
        camera.SetPosition(Vector3(100, 20, 300));
        camera.SetOrientation(M3Identity);
        camera.SetPerspective(0.1f, 900, 1, 0.75f);
        camera.Adjust(GEngine);
        GScene->SetCamera(camera);
        // The only one that the backend asks for.
        auto& preloaded = GPreloadedTextures.*Get(Preloaded{});
        preloaded.Resize(MaxPreloadedTexture);
        preloaded[TextureLine] = GEngine->TextBank()->Load(Fixture("paa/synthetic_argb4444.paa"));
        return *GEngine;
    }
    // Whether an error has been logged since the last time. How many and what they say may differ.
    void NoteErrors(int expected = 0)
    {
        FakeGL::Get().Note("errors", Foundation::LoggingSystem::GetErrorCount() > expected);
        Foundation::LoggingSystem::ResetErrorCount();
    }
    // Deletes the engine, whose calls belong to the result.
    void Stop()
    {
        NoteErrors();
        delete GEngine;
        GEngine = nullptr;
    }
    const std::string& Folder() const { return _folder; }

  private:
    std::string _folder;
};

// Numbers of ordinary size. They have few digits, but arithmetic with them still gets rounded.
inline float Between(Script& script, float low, float high)
{
    return low + (high - low) * static_cast<float>(script.Bits() & 0xfff) / 4095.0f;
}

inline Vector3 VectorBetween(Script& script, float low, float high)
{
    const float x = Between(script, low, high), y = Between(script, low, high);
    return Vector3(x, y, Between(script, low, high));
}

inline Color SomeColor(Script& script)
{
    const float r = Between(script, 0, 1.2f), g = Between(script, 0, 1.2f), b = Between(script, 0, 1.2f);
    return Color(r, g, b, script.Flag() ? 1 : Between(script, 0, 1));
}

inline Matrix4 SomeTransform(Script& script)
{
    Matrix4 matrix;
    const float x = Between(script, -3, 3), y = Between(script, -3, 3);
    matrix.SetOrientation(Matrix3(MRotationY, y) * Matrix3(MRotationX, x));
    matrix.SetPosition(VectorBetween(script, 50, 350));
    return matrix;
}

// The flags of faces and sections, mostly one or two.
inline int SomeFlags(Script& script)
{
    int flags = 0;
    for (int count = script.Choice(4); count > 0; count--)
        flags |= 1 << script.Choice(32);
    return flags;
}

// A picture made in memory; null for index 0. Each index is one texture, made when first asked for.
inline Texture* SomeTexture(Script& script)
{
    static Ref<Texture> textures[4];
    const int index = script.Choice(5);
    if (index == 0)
        return nullptr;
    Ref<Texture>& texture = textures[index - 1];
    if (!texture)
    {
        const int size = 4 << index;
        std::vector<uint32_t> pixels(size * size / 2);
        for (size_t i = 0; i < pixels.size(); i++)
            pixels[i] = static_cast<uint32_t>(i * 0x01030507u) | (index % 2 ? 0xff000000u : 0);
        texture = GEngine->TextBank()->CreateDynamic(size, size / 2, pixels.data(),
                                                     static_cast<uint32_t>(pixels.size() * 4), index > 2);
    }
    return texture;
}

inline MipInfo SomeMip(Script& script)
{
    return GEngine->TextBank()->UseMipmap(SomeTexture(script), 0, 0);
}

// Triangles and quads in one to three sections, with a vertex buffer. Faces get sorted by the
// addresses of their textures, which differ from run to run, so a shape has the same one everywhere.
inline Shape* SomeShape(Script& script)
{
    const int vertices = 3 + script.Choice(20);
    Shape* shape = new Shape;
    shape->ReallocTable(vertices);
    for (int i = 0; i < vertices; i++)
    {
        shape->SetPos(i) = VectorBetween(script, -8, 8);
        shape->SetNorm(i) = VectorBetween(script, -1, 1);
        shape->SetClip(i, 0);
        const float u = Between(script, 0, 2);
        shape->SetUV(i, u, Between(script, 0, 2));
    }
    Texture* texture = SomeTexture(script);
    for (int section = 1 + script.Choice(3); section > 0; section--)
    {
        PolyProperties look;
        look.SetTexture(texture);
        look.SetSpecial(SomeFlags(script));
        for (int faces = 1 + script.Choice(4); faces > 0; faces--)
        {
            Poly face;
            face.Init();
            face.CopyProperties(look);
            face.SetN(3 + script.Choice(2));
            for (int i = 0; i < face.N(); i++)
                face.Set(i, script.Choice(vertices));
            shape->Faces().Add(face);
        }
    }
    shape->FindSections();
    shape->*Get(ShapeBuffer{}) = GEngine->CreateVertexBuffer(*shape, static_cast<VBType>(script.Choice(4)));
    return shape;
}

inline TLMaterial SomeMaterial(Script& script)
{
    TLMaterial material;
    material.emmisive = SomeColor(script);
    material.ambient = SomeColor(script);
    material.diffuse = SomeColor(script);
    material.forcedDiffuse = SomeColor(script);
    material.specular = SomeColor(script);
    material.specFlags = 0;
    material.specularPower = script.Choice(3) * 10;
    return material;
}

// Up to ten lamps; the shaders take eight.
inline void SomeLamps(Script& script, LightList& lamps)
{
    for (int count = script.Choice(4) == 0 ? script.Choice(11) : 0; count > 0; count--)
    {
        Ref<LightPositionedColored> lamp;
        const Color diffuse = SomeColor(script), ambient = SomeColor(script);
        if (script.Flag())
        {
            LightReflector* reflector = new LightReflector(nullptr, diffuse, ambient, Between(script, 5, 60));
            lamp = reflector;
        }
        else
        {
            LightPoint* point = new LightPoint(diffuse, ambient);
            point->SetBrightness(Between(script, 0, 2));
            lamp = point;
        }
        lamp->SetPosition(VectorBetween(script, 50, 350));
        lamp->SetOrientation(Matrix3(MRotationY, Between(script, -3, 3)));
        lamps.Add(lamp.GetRef());
        lamp->AddRef(); // the list may only link to it
    }
}
} // namespace Oracle
