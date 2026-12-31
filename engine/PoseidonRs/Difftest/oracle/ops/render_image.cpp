#include "render.hpp"

#include <Poseidon/Graphics/Rendering/Font/Pactext.hpp>
#include <Poseidon/Graphics/Shared/ScreenshotWriter.hpp>
#include <Poseidon/Graphics/Textures/DDSConverter.hpp>
#include <Poseidon/Graphics/Textures/Image.hpp>
#include <Poseidon/IO/Streams/QStream.hpp>

#include <filesystem>
#include <fstream>
#include <iterator>

using namespace Poseidon;
using Oracle::Dump;
using Oracle::Script;

static std::string ReadBack(const std::string& path)
{
    std::ifstream file(path, std::ios::binary);
    return {std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>()};
}

static void DumpDds(Dump& out, const DDSFile& dds)
{
    out.Int("format", static_cast<int>(dds.format));
    out.Int("width", dds.width);
    out.Int("height", dds.height);
    out.Int("valid", dds.valid());
    for (const DDSMipLevel& level : dds.mipmaps)
    {
        out.Int("width", level.width);
        out.Int("height", level.height);
        out.Blob("level", level.data.data(), level.data.size());
    }
}

ORACLE_OP(render_dds)
{
    const DDSFile dds = DDSConverter::ReadDDS(in.path);
    DumpDds(out, dds);
    const std::vector<uint8_t> written = DDSConverter::WriteDDSBuffer(dds);
    out.Blob("written", written.data(), written.size());
}

// Drops the levels from the first one on whose pixels come from past the end of its data. That
// happens for an ARGB8888 level after the first, if its data is there but too short; the last half
// row is not used and may be missing. The port stops there, a marked divergence.
static void StopAtShortData(const Oracle::Input& in, DDSFile& dds)
{
    if (in.data.size() < 2 || memcmp(in.data.data(), "\x88\x88", 2) != 0)
    {
        return;
    }
    QIStream stream(in.data.data(), static_cast<int>(in.data.size()));
    stream.seekg(2, QIOS::beg);
    PacPalette palette;
    int offsets[16];
    if (palette.Load(stream, offsets, 16))
    {
        return;
    }
    for (size_t level = 0; level < dds.mipmaps.size(); level++)
    {
        PacLevelMem mip;
        if (mip.Init(stream, PacARGB8888) != 0)
        {
            return;
        }
        const int next = stream.tellg();
        mip.SeekLevel(stream);
        stream.seekg(4, QIOS::cur);
        const int size = fgeti24(stream);
        if (level > 0 && size < mip._w * mip._h * 4 - mip._w * 2)
        {
            dds.mipmaps.resize(level);
            return;
        }
        stream.seekg(next, QIOS::beg);
    }
}

ORACLE_OP(render_paa_dds)
{
    DDSFile dds = DDSConverter::PAAFileToDDS(in.path);
    StopAtShortData(in, dds);
    DumpDds(out, dds);
}

ORACLE_OP(render_pac_dds)
{
    DumpDds(out, DDSConverter::PAAFileToDDS(in.path));
}

static void Describe(const PixelFormatInfo* info, Dump& out)
{
    if (!info)
    {
        return out.Int("format", -1);
    }
    out.Int("format", static_cast<int>(info->format));
    out.Text("name", info->name);
    out.Int("bits", info->bitsPerPixel);
    out.Int("compressed", info->isCompressed);
    out.Int("alpha", info->hasAlpha);
    out.Int("magic", info->paaMagic);
}

static PixelFormat Format(Script& script)
{
    return static_cast<PixelFormat>(script.Choice(11));
}

static void Catalogue(Script& script, Dump& out)
{
    static const char* const names[] = {"dxt1", "DXT5", "p8", "Rgba8888", "rgb565", "unknown", "", "DXT"};
    static const uint16_t magic[] = {0, 0x8080, 0xff01, 0xff02, 0xff03, 0x1555, 0x8888};
    static const char* const extensions[] = {".paa", ".PAC", ".png", ".bMp", ".tga", ".dds", "dds", "", ".jpg"};
    Describe(&PixelFormatRegistry::Get(static_cast<PixelFormat>(script.Choice(12))), out);
    Describe(PixelFormatRegistry::FindByName(names[script.Choice(8)]), out);
    Describe(PixelFormatRegistry::FindByPaaMagic(magic[script.Choice(7)]), out);
    const ImageContainerInfo* container = ImageContainerRegistry::FindByExtension(extensions[script.Choice(9)]);
    out.Int("container", container ? static_cast<int>(container->container) : -1);
    const PixelFormat format = Format(script);
    const int width = script.Int();
    out.Int("size", static_cast<int64_t>(ComputeDataSize(width, script.Int(), format)));
}

// Made of a few numbers, shifted a little with each repetition.
static std::vector<uint8_t> Pixels(Script& script, size_t size)
{
    std::vector<uint8_t> words(4 * (1 + script.Choice(12)));
    for (size_t i = 0; i < words.size(); i += 4)
    {
        const uint32_t word = script.Bits();
        memcpy(&words[i], &word, sizeof(word));
    }
    std::vector<uint8_t> pixels(size);
    for (size_t i = 0; i < size; i++)
    {
        pixels[i] = static_cast<uint8_t>(words[i % words.size()] + i / words.size() * 3);
    }
    return pixels;
}

static int Side(Script& script)
{
    const bool large = script.Choice(16) == 0;
    return 1 + script.Choice(large ? 256 : 18);
}

static void Convert(Script& script, Dump& out)
{
    const PixelFormat from = Format(script);
    const PixelFormat to = Format(script);
    const int width = Side(script);
    const int height = Side(script);
    const std::vector<uint8_t> source = Pixels(script, ComputeDataSize(width, height, from));
    std::vector<uint8_t> target(ComputeDataSize(width, height, to));
    const bool converted = ConvertPixels(source.data(), target.data(), width, height, from, to);
    out.Int("converted", converted);
    out.Blob("pixels", target.data(), converted ? target.size() : 0);
}

static void Files(Script& script, const std::string& folder, Dump& out)
{
    static const char* const names[] = {"a.bmp", "a.BMP", "a.dds", "a.x", "a.dds.", "a.bmp/x"};
    const PixelFormat format = Format(script);
    const int width = Side(script);
    const int height = Side(script);
    std::vector<uint8_t> data = Pixels(script, ComputeDataSize(width, height, format));
    const Image image(width, height, format, std::move(data));
    const std::string path = folder + "/" + names[script.Choice(6)];
    const bool saved = image.Save(path);
    out.Int("saved", saved);
    const std::string file = saved ? ReadBack(path) : std::string();
    out.Blob("file", file.data(), file.size());
}

static void Screenshot(Script& script, const std::string& folder, Dump& out)
{
    static const char* const names[] = {"", ".png", ".PNG", ".bmp", ".Bmp", ".jpg", ".png.", ".png\\x", ".x\\y.bmp"};
    const int width = Side(script);
    const int height = Side(script);
    const std::vector<uint8_t> rgb = Pixels(script, static_cast<size_t>(width) * height * 3);
    const std::string prefix = folder + "/shot";
    ScreenshotWriter::WriteRGB((prefix + names[script.Choice(9)]).c_str(), width, height, rgb.data());
    std::string png, bmp, file;
    for (const auto& entry : std::filesystem::directory_iterator(folder))
    {
        const std::string name = entry.path().string();
        const std::string data = ReadBack(name);
        (data.starts_with("BM") ? bmp : png) = name.substr(prefix.size());
        file = data.starts_with("BM") ? data : file;
    }
    out.Text("png", png);
    out.Text("bmp", bmp);
    out.Blob("file", file.data(), file.size());
}

ORACLE_OP(render_image)
{
    const std::string folder = in.path + ".files";
    Oracle::Play(in,
                 [&](Script& script)
                 {
                     std::filesystem::remove_all(folder);
                     std::filesystem::create_directory(folder);
                     switch (script.Choice(8))
                     {
                         case 0:
                             return Catalogue(script, out);
                         case 1:
                             return Files(script, folder, out);
                         case 2:
                             return Screenshot(script, folder, out);
                         default:
                             return Convert(script, out);
                     }
                 });
    std::filesystem::remove_all(folder);
}
