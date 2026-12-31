#include "render.hpp"

// Everything that FontDraw.cpp and FontDrawFreeType.cpp include, before names are replaced.
#include <Poseidon/Core/Application.hpp>
#include <Poseidon/Core/Global.hpp>
#include <Poseidon/Foundation/Common/FltOpts.hpp>
#include <Poseidon/Foundation/Containers/Array.hpp>
#include <Poseidon/Foundation/Framework/DebugLog.hpp>
#include <Poseidon/Foundation/Math/Math3D.hpp>
#include <Poseidon/Foundation/Math/Math3DP.hpp>
#include <Poseidon/Foundation/Strings/Bstring.hpp>
#include <Poseidon/Foundation/Types/Pointers.hpp>
#include <Poseidon/Foundation/platform.hpp>
#include <Poseidon/Graphics/Core/Engine.hpp>
#include <Poseidon/Graphics/Rendering/Draw/Font.hpp>
#include <Poseidon/Graphics/Textures/TextureBank.hpp>
#include <Poseidon/IO/Streams/QBStream.hpp>
#include <Poseidon/UI/Text/FontRenderer.hpp>
#include <Poseidon/World/Scene/Camera/Camera.hpp>
#include <Poseidon/World/Scene/ObjLine.hpp>
#include <Poseidon/World/Scene/Scene.hpp>
#include <PoseidonGL33/TextureGL33.hpp>
#if POSEIDON_USE_RUST
#include <PoseidonRs/Bridge.hpp>
#include <PoseidonRs/Render.h>
#endif

#include <filesystem>
#include <fstream>
#include <math.h>
#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <unordered_map>
#include <vector>

using Oracle::Dump;
using Oracle::Script;

// The two files are compiled here once more, with a graphics card, a scene and objects that only
// write down what they are asked to draw.
namespace Poseidon
{
static Dump* sOut;

struct FakeTexture : RefCount
{
    int id = 0;
    float physical = 1; // factor of UToPhysical

    FakeTexture(int id, float physical) : id(id), physical(physical) {}
    int AWidth() const { return 16 << id; }
    int AHeight() const { return 24 + 100 * id; }
    float UToPhysical(float u) const { return u * physical; }
    float VToPhysical(float v) const { return v * physical; }
    unsigned GetHandle() const { return 1; }
};

struct FakeBank
{
    // Texture 2 cannot be used.
    MipInfo UseMipmap(FakeTexture* texture, int, int) { return MipInfo(nullptr, texture->id == 2 ? -1 : texture->id); }
    FakeTexture* CreateDynamic(int, int, const uint8_t*, uint32_t id, bool)
    {
        return id == 3 ? nullptr : new FakeTexture(static_cast<int>(id), 1);
    }
    void UpdateDynamic(FakeTexture*, const uint8_t*, uint32_t) {}
};

namespace ui
{
struct FakeFontRenderer
{
    std::vector<AtlasPage> pages;
    std::vector<GlyphQuad> quads;

    float GetAscent(int) const { return 0; }
    std::vector<GlyphQuad> LayoutText(const char*, float, float ascent, int pixelSize, float, float) const
    {
        sOut->Int("pixel size", pixelSize);
        Oracle::Computed(*sOut, "ascent", ascent);
        return quads;
    }
    TextMetrics MeasureText(const char*, int, float = 1, float = 0) const { return {}; }
    int GetAtlasPageCount() const { return static_cast<int>(pages.size()); }
    const AtlasPage& GetAtlasPage(int i) const { return pages[i]; }
    void ClearAtlasDirtyFlag(int) {}
};
} // namespace ui

struct FakeFont
{
    enum
    {
        StartChar = 32
    };
    int _nChars = 0;
    AutoArray<CharInfo> _infos;
    int _maxHeight = 0;
    ui::FakeFontRenderer* renderer = nullptr;

    float Height() const { return _maxHeight * (1.0 / 600); }
    int MaxHeight() const { return _maxHeight; }
    bool IsFreeType() const { return renderer != nullptr; }
    ui::FakeFontRenderer* FTRenderer() const { return renderer; }
    int FTReferencePx() const { return 24; }
    float FTWidthScale() const { return 1; }
    float FTBaselineOffset() const { return 0; }
    float FTLetterSpacing() const { return 0; }
    int FTPixelSizeForSizeH(float size) const
    {
        Oracle::Computed(*sOut, "size", size);
        return 24;
    }
};

struct FakeFonts
{
    Ref<FakeTexture> textures[4];

    FakeTexture* Load(FakeFont*, const RStringB& name) { return textures[atoi(name)]; }
};

struct FakePoly
{
    FakeTexture* texture = nullptr;

    void Init() {}
    void SetN(int) {}
    void Set(int, int) {}
    void SetSpecial(int) {}
    void SetTexture(FakeTexture* to) { texture = to; }
};

struct FakeShape : RefCount
{
    Vector3 pos[4], norm[4];
    float uv[4][2] = {};
    FakePoly face;

    void ReallocTable(int) {}
    Vector3& SetPos(int i) { return pos[i]; }
    Vector3& SetNorm(int i) { return norm[i]; }
    void SetClip(int, ClipFlags) {}
    void SetUV(int i, float u, float v) { uv[i][0] = u, uv[i][1] = v; }
    void CalculateHints() {}
    void AddFace(const FakePoly&) {}
    void OrSpecial(int) {}
    int NPos() const { return 4; }
    int NNorm() const { return 4; }
    int NVertex() const { return 4; }
    int NFaces() const { return 1; }
    int BeginFaces() const { return 0; }
    FakePoly& Face(int) { return face; }
    void FindSections() {}
};

struct FakeLodShape : RefCount
{
    Ref<FakeShape> shape;

    void AddShape(FakeShape* to, float) { shape = to; }
    FakeShape* Level(int) { return shape; }
    void CalculateHints() {}
    void CalculateMinMax(bool) {}
    void OrSpecial(int) {}
    void SetAutoCenter(bool) {}
};

struct FakeObject : RefCount
{
    Ref<FakeLodShape> shape;
    Vector3 position;

    FakeObject(FakeLodShape* shape, int = -1) : shape(shape) {}
    void SetOrientation(const Matrix3&) {}
    void SetConstantColor(PackedColor) {}
    void SetSpecial(int) {}
    void SetPosition(Vector3Par to) { position = to; }
    FakeLodShape* GetShape() const { return shape; }
    void Draw(int, ClipFlags, const FakeObject&)
    {
        const FakeShape& drawn = *shape->shape;
        sOut->Int("texture", drawn.face.texture ? drawn.face.texture->id : -1);
        const float at[] = {position.X(), position.Y(), position.Z()};
        Oracle::Computed(*sOut, "position", at, 3);
        for (int i = 0; i < 4; i++)
        {
            const float corner[] = {drawn.pos[i].X(), drawn.pos[i].Y(), drawn.pos[i].Z(), drawn.uv[i][0], drawn.uv[i][1]};
            Oracle::Computed(*sOut, "corner", corner, 5);
        }
    }
};

struct FakeObjectLine
{
    static FakeLodShape* CreateShape() { return new FakeLodShape; }
    static void SetPos(FakeLodShape*, Vector3Par, Vector3Par) {}
};

struct FakeCamera : FrameBase
{
    float left = 1, top = 1;
    Matrix4 inverse;

    float Left() const { return left; }
    float Top() const { return top; }
    Matrix4 GetInvTransform() const override { return inverse; }
};

struct FakeScene
{
    FakeCamera camera;
    FakeCamera* GetCamera() { return &camera; }
};
static FakeScene sScene;
static FakeScene* gFakeScene = &sScene;

struct FakeEngine
{
    int width = 0, height = 0, height2D = 0;
    AspectSettings aspect;
    FakeFonts _fonts;
    FakeBank bank;

    int Width() const { return width; }
    int Height() const { return height; }
    int Width2D() const { return 1; }
    int Height2D() const { return height2D; }
    void GetAspectSettings(AspectSettings& to) const { to = aspect; }
    FakeBank* TextBank() { return &bank; }
    void Convert(Point2DAbs& to, const Point2DFloat& from) { to = Point2DAbs(from.x, from.y); }
    void Convert(Rect2DAbs& to, const Rect2DFloat& from) { to = Rect2DAbs(from.x, from.y, from.w, from.h); }
    void Draw2D(const Draw2DPars& pars, const Rect2DAbs& rect, const Rect2DAbs&)
    {
        sOut->Int("texture", pars.mip._level);
        const float place[] = {rect.x, rect.y, rect.w, rect.h, pars.uTL, pars.vTL, pars.uBR, pars.vBR};
        Oracle::Computed(*sOut, "letter", place, 8);
    }

    void DrawText(const Point2DAbs&, float, FakeFont*, PackedColor, const char*);
    void DrawText(const Point2DFloat&, float, FakeFont*, PackedColor, const char*);
    void DrawText(const Point2DFloat&, float, const Rect2DFloat&, FakeFont*, PackedColor, const char*);
    void DrawText(const Point2DAbs&, float, const Rect2DAbs&, FakeFont*, PackedColor, const char*);
    void DrawTextFreeType(const Point2DAbs&, float, const Rect2DAbs&, FakeFont*, PackedColor, const char*);
    void DrawTextFreeType3D(Vector3Par, Vector3Par, Vector3Par, ClipFlags, FakeFont*, PackedColor, int, const char*,
                            float, float, float, float);
    float GetText3DWidthFreeType(FakeFont*, const char*);
    void Draw3D(Vector3Par, Vector3Par, Vector3Par, ClipFlags, PackedColor, int, FakeTexture*, float, float, float,
                float);
    void DrawLine3D(Vector3Par, Vector3Par, PackedColor, int);
    void DrawText3D(Vector3Par, Vector3Par, Vector3Par, ClipFlags, FakeFont*, PackedColor, int, const char*,
                    float = 0, float = 0, float = 1e6, float = 1);
    void DrawText3DF(Vector3Par, Vector3Par, Vector3Par, ClipFlags, FakeFont*, PackedColor, int, const char*, ...);
    Vector3 GetText3DWidth(Vector3Par, FakeFont*, const char*);
    Vector3 CCALL GetText3DWidthF(Vector3Par, FakeFont*, const char*, ...);
    float GetTextWidth(float, FakeFont*, const char*);
    float CCALL GetTextWidthF(float, FakeFont*, const char*, ...);
    void CCALL DrawTextF(const Point2DAbs&, float, FakeFont*, PackedColor, const char*, ...);
    void CCALL DrawTextF(const Point2DFloat&, float, FakeFont*, PackedColor, const char*, ...);
    void CCALL DrawTextF(const Point2DFloat&, float, const Rect2DFloat&, FakeFont*, PackedColor, const char*, ...);
    void DrawTextVertical(const Point2DFloat&, float, FakeFont*, PackedColor, const char*);
    void DrawTextVertical(const Point2DFloat&, float, const Rect2DFloat&, FakeFont*, PackedColor, const char*);
    void CCALL DrawTextVerticalF(const Point2DFloat&, float, FakeFont*, PackedColor, const char*, ...);
    void CCALL DrawTextVerticalF(const Point2DFloat&, float, const Rect2DFloat&, FakeFont*, PackedColor, const char*,
                                 ...);
};

void FakePrepareTexture(FakeTexture* texture, float, int, float area)
{
    if (texture)
    {
        Oracle::Computed(*sOut, "area", area);
    }
}
} // namespace Poseidon

#define Engine FakeEngine
#define Font FakeFont
#define FontRenderer FakeFontRenderer
#define Texture FakeTexture
#define TextureGL33 FakeTexture
#define Shape FakeShape
#define LODShape FakeLodShape
#define LODShapeWithShadow FakeLodShape
#define Poly FakePoly
#define ObjectColored FakeObject
#define ObjectLine FakeObjectLine
#define ObjectLineDiag FakeObject
#define Camera FakeCamera
#define GScene gFakeScene
#define PrepareTexture FakePrepareTexture
#define ClearFreeTypeAtlasTextures ClearFakeAtlasTextures
#include <Poseidon/Graphics/Rendering/Draw/FontDraw.cpp>
#include <Poseidon/Graphics/Rendering/Draw/FontDrawFreeType.cpp>
#undef Engine
#undef Font
#undef FontRenderer
#undef Texture
#undef TextureGL33
#undef Shape
#undef LODShape
#undef LODShapeWithShadow
#undef Poly
#undef ObjectColored
#undef ObjectLine
#undef ObjectLineDiag
#undef Camera
#undef GScene
#undef PrepareTexture
#undef ClearFreeTypeAtlasTextures

using namespace Poseidon;

static Vector3 Vector(Script& script)
{
    const auto v = script.Floats<3>();
    return Vector3(v[0], v[1], v[2]);
}

static Matrix4 Matrix(Script& script)
{
    const Vector3 aside = Vector(script);
    const Vector3 up = Vector(script);
    const Vector3 direction = Vector(script);
    const Vector3 position = Vector(script);
    Matrix4 matrix;
    matrix.SetDirectionAside(aside);
    matrix.SetDirectionUp(up);
    matrix.SetDirection(direction);
    matrix.SetPosition(position);
    return matrix;
}

static void Characters(Script& script, FakeFont& font, int count)
{
    font._maxHeight = script.Int();
    font._nChars = count;
    font._infos.Resize(count);
    for (int i = 0; i < count; i++)
    {
        CharInfo& info = font._infos[i];
        info.nameTex = std::to_string(i % 4).c_str();
        info.width = script.Choice(40);
        info.height = script.Choice(40);
        info.xTex = script.Choice(256);
        info.yTex = script.Choice(256);
        info.wTex = 1 << script.Choice(6);
        info.hTex = 1 << script.Choice(6);
    }
}

// Characters around those that the font has.
static std::string Text(Script& script, int glyphs)
{
    std::string text;
    for (int count = script.Choice(12); count > 0; count--)
    {
        static const unsigned char some[] = {' ', 1, '\n', 'o', 255, 'o'};
        const int choice = script.Choice(4);
        text += static_cast<char>(choice == 0 ? some[script.Choice(6)] : 32 + script.Choice(glyphs + 1));
    }
    return text;
}

static void Flat(Script& script, FakeEngine& engine)
{
    static const int counts[] = {0, 1, 40, 80, 100, 150};
    FakeFont font;
    const int count = counts[script.Choice(6)];
    Characters(script, font, count);
    const std::string text = Text(script, count);
    engine.width = script.Int();
    engine.height = script.Int();
    engine.height2D = script.Int();
    const auto view = script.Floats<2>();
    engine.aspect.topFOV = view[0];
    engine.aspect.leftFOV = view[1];
    const auto place = script.Floats<3>();
    engine.DrawText(Point2DAbs(place[0], place[1]), place[2], Rect2DAbs(0, 0, 1, 1), &font, PackedColor(0),
                    text.c_str());
    Oracle::Computed(*sOut, "width", engine.GetTextWidth(place[2], &font, text.c_str()));
}

struct TextPlane
{
    Vector3 position, up, direction;
    std::array<float, 4> window;

    explicit TextPlane(Script& script)
    {
        position = Vector(script);
        up = Vector(script);
        direction = Vector(script);
        window = script.Floats<4>();
    }
};

static void Space(Script& script, FakeEngine& engine)
{
    FakeFont font;
    // C++ would read behind the end of a smaller font.
    Characters(script, font, 224);
    const std::string text = Text(script, 223);
    const TextPlane plane(script);
    engine.DrawText3D(plane.position, plane.up, plane.direction, 0, &font, PackedColor(0), 0, text.c_str(),
                      plane.window[0], plane.window[1], plane.window[2], plane.window[3]);
    const Vector3 width = engine.GetText3DWidth(plane.direction, &font, text.c_str());
    const float values[] = {width.X(), width.Y(), width.Z()};
    Oracle::Computed(*sOut, "width", values, 3);
}

static void FreeType(Script& script, FakeEngine& engine)
{
    static ui::FakeFontRenderer renderer;
    ClearFakeAtlasTextures();
    FakeFont font;
    font.renderer = &renderer;
    font._maxHeight = script.Int();
    // The size of the pixels tells the bank which texture to make.
    renderer.pages.assign(4, {});
    for (int i = 0; i < 4; i++)
    {
        renderer.pages[i].pixels.resize(i);
        renderer.pages[i].dirty = true;
    }
    renderer.quads.resize(script.Choice(5));
    for (ui::GlyphQuad& quad : renderer.quads)
    {
        const auto r = script.Floats<4>();
        quad.x = r[0], quad.y = r[1], quad.w = r[2], quad.h = r[3];
        const auto uv = script.Floats<4>();
        quad.u0 = uv[0], quad.v0 = uv[1], quad.u1 = uv[2], quad.v1 = uv[3];
        quad.atlasPage = script.Choice(5);
    }
    engine.width = script.Int();
    engine.height = script.Int();
    const auto view = script.Floats<2>();
    sScene.camera.left = view[0];
    sScene.camera.top = view[1];
    static_cast<Matrix4&>(sScene.camera) = Matrix(script);
    sScene.camera.inverse = Matrix(script);
    const TextPlane plane(script);
    engine.DrawText3D(plane.position, plane.up, plane.direction, 0, &font, PackedColor(0), 0, "text", plane.window[0],
                      plane.window[1], plane.window[2], plane.window[3]);
}

ORACLE_OP(render_letters)
{
    sOut = &out;
    FakeEngine engine;
    for (int i = 0; i < 4; i++)
    {
        engine._fonts.textures[i] = new FakeTexture(i, i == 1 ? 0.75f : 1.0f);
    }
    Oracle::Play(in,
                 [&](Script& script)
                 {
                     switch (script.Choice(3))
                     {
                         case 0:
                             return Flat(script, engine);
                         case 1:
                             return Space(script, engine);
                         default:
                             return FreeType(script, engine);
                     }
                 });
}

// Pieces of the names of fonts and their files.
static std::string FontName(Script& script)
{
    static const char* const pieces[] = {"cz_", "ru_", "pl_", "cwrbody", "cwrtitle", "cwr", "ru_audreyshand",
                                         "audreyshand", "tahomab", "24", "impact", "garamond", "a", "steelfishb"};
    std::string name;
    for (int count = script.Choice(4); count > 0; count--)
    {
        name += pieces[script.Choice(14)];
    }
    return name;
}

ORACLE_OP(render_font_names)
{
    const std::filesystem::path before = std::filesystem::current_path();
    const std::filesystem::path folder = std::filesystem::absolute(in.path + ".files");
    std::filesystem::create_directories(folder);
    std::filesystem::current_path(folder);
    Oracle::Play(
        in,
        [&](Script& script)
        {
            const FreeTypeFontMapping* font = FindFontMapping(FontName(script).c_str());
            out.Text("font", font ? font->prefix : "");

            // Which of three files are there.
            static const char* const files[] = {"dir/a.ttf", "Fonts/a.ttf", "a.ttf"};
            const int there = script.Choice(8);
            std::filesystem::create_directories("dir");
            std::filesystem::create_directories("Fonts");
            for (int i = 0; i < 3; i++)
            {
                std::filesystem::remove(files[i]);
                if (there >> i & 1)
                {
                    std::ofstream(files[i]) << "x";
                }
            }
            static const char* const paths[] = {"dir\\a.ttf", "dir/a.ttf", "a.ttf", "Fonts\\a.ttf", ""};
            out.Text("file", ResolveMappedFontPath(paths[script.Choice(5)]));
        });
    std::filesystem::current_path(before);
    std::filesystem::remove_all(folder);
}
