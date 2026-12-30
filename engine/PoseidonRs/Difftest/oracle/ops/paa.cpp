#include "Oracle.hpp"

#include <Poseidon/Graphics/Rendering/Font/Pactext.hpp>
#include <Poseidon/Graphics/Textures/Image.hpp>
#include <Poseidon/Graphics/Textures/PAADecoder.hpp>
#include <Poseidon/Graphics/Textures/PAAEncoder.hpp>
#include <Poseidon/IO/Streams/QStream.hpp>

#include <cstring>
#include <fstream>
#include <iterator>

using namespace Poseidon;

static void DumpDouble(Oracle::Dump& out, const char* key, double value)
{
    int64_t bits;
    memcpy(&bits, &value, sizeof(bits));
    out.Int(key, bits);
}

static void DumpImage(Oracle::Dump& out, const DecodedImage& image)
{
    out.Int("width", image.width);
    out.Int("height", image.height);
    out.Blob("rgba", image.rgba.data(), image.rgba.size());
    if (!image.valid())
    {
        return;
    }
    for (double threshold : {2.0, 50.0})
    {
        const AlphaStats stats =
            ClassifyAlpha(image.rgba.data(), size_t(image.width) * image.height, threshold, threshold);
        out.Text("kind", AlphaKindName(stats.kind));
        out.Int("alpha min", stats.aMin);
        out.Int("alpha max", stats.aMax);
        out.Int("alpha mean", stats.aMean);
        DumpDouble(out, "clear", stats.pctClear);
        DumpDouble(out, "opaque", stats.pctOpaque);
        DumpDouble(out, "partial", stats.pctPartial);
    }
}

static void Info(const Oracle::Input& in, Oracle::Dump& out)
{
    PAAInfo info;
    out.Int("valid", ReadPAAInfo(in.path, info));
    out.Int("is paa", info.isPaa);
    out.Int("magic", info.magic);
    out.Text("format", info.formatName ? info.formatName : "");
    out.Int("width", info.width);
    out.Int("height", info.height);
    out.Int("mipmaps", info.mipmapCount);
    out.Int("palette", info.paletteColors);
    out.Int("transparent blocks", info.hasTransparentBlocks);
}

static void Decode(const Oracle::Input& in, Oracle::Dump& out)
{
    DumpImage(out, DecodePAAFile(in.path));
}

// Whether `DecodePAAFileMip` would return pixels from past the end of its copy of the mipmap's
// data. It does so for an ARGB8888 mipmap in a .paa whose data is there but too short. It uses
// only the first half of each row, so the last half row may be missing. Finds the mipmap as the
// decoder does.
static bool ReadsPastData(const Oracle::Input& in, int level)
{
    if (!in.path.ends_with(".paa") || in.data.size() < 2 || memcmp(in.data.data(), "\x88\x88", 2) != 0)
    {
        return false;
    }
    QIStream stream(in.data.data(), static_cast<int>(in.data.size()));
    stream.seekg(2, QIOS::beg);
    PacPalette palette;
    int offsets[16];
    if (palette.Load(stream, offsets, 16))
    {
        return false;
    }
    PacLevelMem mip;
    for (int i = 0; i <= level; i++)
    {
        mip = PacLevelMem();
        if (mip.Init(stream, PacARGB8888) != 0)
        {
            return false;
        }
    }
    mip.SeekLevel(stream);
    stream.seekg(4, QIOS::cur);
    const int size = fgeti24(stream);
    return size < mip._w * mip._h * 4 - mip._w * 2 && size <= stream.rest();
}

// One level for each input, picked by its bytes. The decoder can write past its pixel buffer
// (ARGB8888 mipmaps, long runs of palette indices), and a second call in the same process then
// sometimes fails because the heap is damaged.
static void Mipmaps(const Oracle::Input& in, Oracle::Dump& out)
{
    uint32_t sum = 0;
    for (char c : in.data)
    {
        sum += static_cast<uint8_t>(c);
    }
    const int levels[] = {1, 2, 3, 1, 2, 4, 6, 40};
    const int level = levels[sum % 8];
    out.Int("level", level);
    DecodedImage image = DecodePAAFileMip(in.path, level);
    if (ReadsPastData(in, level))
    {
        // The port treats this as damaged pixels, a marked divergence.
        image.rgba.clear();
    }
    DumpImage(out, image);
}

// The file name decides between the PAA and the PAC loader, so each input runs as both. The
// pieces are separate ops because a crash hides everything else about an input.
ORACLE_OP(paa_info)
{
    Info(in, out);
}
ORACLE_OP(paa_decode)
{
    Decode(in, out);
}
ORACLE_OP(paa_mipmaps)
{
    Mipmaps(in, out);
}
ORACLE_OP(pac_info)
{
    Info(in, out);
}
ORACLE_OP(pac_decode)
{
    Decode(in, out);
}
ORACLE_OP(pac_mipmaps)
{
    Mipmaps(in, out);
}

// Input: width and height as 16-bit numbers, then pixels, repeated as often as needed.
static Image MakeImage(const Oracle::Input& in, int maxSize)
{
    std::string data = in.data;
    data.resize(std::max<size_t>(data.size(), 5));
    const auto* bytes = reinterpret_cast<const uint8_t*>(data.data());
    const int width = 1 + (bytes[0] | bytes[1] << 8) % maxSize;
    const int height = 1 + (bytes[2] | bytes[3] << 8) % maxSize;
    std::vector<uint8_t> rgba(size_t(width) * height * 4);
    for (size_t i = 0; i < rgba.size(); i++)
    {
        rgba[i] = bytes[4 + i % (data.size() - 4)];
    }
    return Image::FromRGBA(width, height, std::move(rgba));
}

static void DumpEncoded(const Oracle::Input& in, Oracle::Dump& out, const Image& image, PixelFormat format)
{
    const char* name = PixelFormatRegistry::Get(format).name;
    const std::string path = in.path + ".encoded";
    if (!PAAEncoder::WritePAA(path, image, format))
    {
        out.Int(name, -1);
        return;
    }
    std::ifstream file(path, std::ios::binary);
    const std::string data((std::istreambuf_iterator<char>(file)), std::istreambuf_iterator<char>());
    out.Blob(name, data.data(), data.size());
}

ORACLE_OP(paa_encode)
{
    const Image image = MakeImage(in, 100);
    for (PixelFormat format : {PixelFormat::P8, PixelFormat::ARGB8888, PixelFormat::ARGB4444, PixelFormat::ARGB1555,
                               PixelFormat::AI88, PixelFormat::DXT1, PixelFormat::DXT3, PixelFormat::DXT5})
    {
        DumpEncoded(in, out, image, format);
    }
}

// ARGB8888 is lossless, so this compares the generated mipmaps, for more sizes than the
// compressor has time for.
ORACLE_OP(paa_resize)
{
    DumpEncoded(in, out, MakeImage(in, 1000), PixelFormat::ARGB8888);
}
