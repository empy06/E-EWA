#include "Oracle.hpp"

#include <Poseidon/Graphics/Rendering/Draw/FontData.hpp>

#include <cmath>
#include <cstring>

using namespace Poseidon;

static void DumpFont(Oracle::Dump& out, const std::string& data, const char* name)
{
    QIStream stream(data.data(), static_cast<int>(data.size()));
    const FXYData font = ParseFXY(stream, name);
    out.Text("name", font.name);
    out.Int("valid", font.valid());
    out.Int("glyphs", font.nChars);
    out.Int("max width", font.maxWidth);
    out.Int("max height", font.maxHeight);
    for (int number : font.textureSetNums)
    {
        out.Int("texture", number);
    }
    for (const std::string& texture : font.GetTextureNames())
    {
        out.Text("texture name", texture);
    }
    for (const FXYGlyph& glyph : font.glyphs)
    {
        const int fields[] = {glyph.charCode, glyph.setNum, glyph.x,    glyph.y,
                              glyph.w,        glyph.h,      glyph.wTex, glyph.hTex};
        for (int field : fields)
        {
            out.Int("g", field);
        }
        out.Text("glyph texture", glyph.textureName);
    }
}

ORACLE_OP(font_fxy)
{
    DumpFont(out, in.data, "TaHoMa\xc4%s");
    DumpFont(out, in.data, std::string(249, 'N').c_str());
    DumpFont(out, in.data, std::string(300, 'N').c_str());
}

// Input: floats.
ORACLE_OP(font_bucket)
{
    for (size_t at = 0; at + sizeof(float) <= in.data.size(); at += sizeof(float))
    {
        float ideal;
        memcpy(&ideal, in.data.data() + at, sizeof(ideal));
        // Beyond this the C++ conversion to int is undefined.
        if (std::fabs(ideal) < 2e9f)
        {
            out.Int("bucket", BucketFTPixelSize(ideal));
        }
    }
}
