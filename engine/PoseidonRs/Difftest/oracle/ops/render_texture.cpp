#include "render.hpp"

#include <Poseidon/Graphics/Core/MipmapLayout.hpp>
#include <Poseidon/Graphics/Rendering/Font/Pactext.hpp>
#include <Poseidon/Graphics/Textures/JpgImport.hpp>
#include <Poseidon/IO/FileServer.hpp>

#include <algorithm>
#include <memory>

using namespace Poseidon;
using Oracle::Dump;
using Oracle::Script;

// Opens files by their name.
class PlainFiles : public FileServer
{
  public:
    void Request(const char*, float, int, int) override {}
    void CancelRequest(const char*, int, int) override {}
    void Open(QIFStream& stream, const char* name) override { stream.open(name); }
    void Start() override {}
    void Stop() override {}
    void FlushBank(QFBank*) override {}
};

static const int LevelCount = 7;
// Larger levels take too long.
static const int MostPixels = 1 << 16;

static int MemorySize(const PacLevelMem& mip)
{
    if (mip.DstFormat() >= PacDXT1)
    {
        return render::mipmap::ComputeLayout(mip.DstFormat(), mip._w, mip._h).dataSize;
    }
    return mip.Size();
}

// Whether loading the level with this result leaves in memory what C++ found outside its data.
static bool IsUndefined(const Oracle::Input& in, const PacLevelMem& mip, bool loaded)
{
    QIStream stream(in.data.data(), static_cast<int>(in.data.size()));
    if (mip._start >= 0)
    {
        stream.seekg(mip._start, QIOS::beg);
    }
    const int width = fgetiw(stream);
    const int height = fgetiw(stream);
    const int size = fgeti24(stream);
    switch (mip.SrcFormat())
    {
        case PacP8: // run lengths that end too early
            return !loaded && !(width == 1234 && height == 8765);
        case PacARGB8888: // pixels that are not there
            return loaded && mip.DstFormat() != PacARGB8888 && size < mip._w * mip._h * 4;
        default:
            return false;
    }
}

// Run lengths go by the size in the file, however much memory there is for the level.
static size_t RunsSize(const Oracle::Input& in, const PacLevelMem& mip)
{
    QIStream stream(in.data.data(), static_cast<int>(in.data.size()));
    if (mip._start >= 0)
    {
        stream.seekg(mip._start, QIOS::beg);
    }
    const int width = fgetiw(stream);
    const int height = fgetiw(stream);
    const bool hasRuns = mip.SrcFormat() == PacP8 && !(width == 1234 && height == 8765) && width <= 4096;
    return hasRuns ? static_cast<size_t>(height) * std::max<int>(mip._pitch, width * 2) : 0;
}

static const size_t MostRuns = 1 << 24;

static void LoadLevel(const Oracle::Input& in, const ITextureSource& source, PacLevelMem mip, int level, Dump& out)
{
    if (mip._w * mip._h == 0 || mip._w * mip._h > MostPixels)
    {
        return;
    }
    for (int format = 0; format < PacFormatN; format++)
    {
        mip._pitch = 0;
        mip.SetDestFormat(static_cast<PacFormat>(format), 8);
        const size_t runs = RunsSize(in, mip);
        if (runs > MostRuns)
        {
            continue;
        }
        // Enough for everything that is written past the end.
        std::vector<char> memory(MemorySize(mip) + in.data.size() + MostPixels * 4 + runs);
        // Colours that are in no file, to see what is left as it was.
        memset(memory.data(), 0xcd, MemorySize(mip));
        const bool loaded = source.GetMipmapData(memory.data(), mip, level);
        out.Int("loaded", loaded);
        if (IsUndefined(in, mip, loaded))
        {
            continue;
        }
        out.Blob("memory", memory.data(), MemorySize(mip));
        static const float places[][2] = {{0, 0}, {0.3f, 0.6f}, {0.71f, 0.24f}, {1, 1}};
        for (const auto& place : places)
        {
            out.Int("pixel", static_cast<DWORD>(mip.GetPixel(memory.data(), place[0], place[1])));
        }
    }
}

static void File(const Oracle::Input& in, Dump& out)
{
    GFileServer = new PlainFiles;
    PacLevelMem mips[LevelCount];
    // The second time, the sizes are known.
    for (int i = 0; i < 2; i++)
    {
        for (PacLevelMem& mip : mips)
        {
            mip._sFormat = PacFormatN;
        }
        ITextureSourceFactory* factory = SelectTextureSourceFactory(in.path.c_str());
        const std::unique_ptr<ITextureSource> source(factory->Create(in.path.c_str(), mips, LevelCount));
        out.Int("header", source != nullptr);
        const auto isSeen = [](const PacLevelMem& mip) { return mip.SrcFormat() != PacFormatN; };
        const int seen = static_cast<int>(std::count_if(mips, mips + LevelCount, isSeen));
        out.Int("seen", seen);
        for (const PacLevelMem& mip : mips)
        {
            out.Int("width", mip._w);
            out.Int("height", mip._h);
            out.Int("start", mip._start);
        }
        if (!source)
        {
            return;
        }
        out.Int("format", source->GetFormat());
        out.Int("levels", source->GetMipmapCount());
        out.Int("average", static_cast<DWORD>(source->GetAverageColor()));
        out.Int("alpha", source->IsAlpha());
        out.Int("transparent", source->IsTransparent());
        for (int level = 0; level < seen; level++)
        {
            LoadLevel(in, *source, mips[level], level, out);
        }
    }
}

ORACLE_OP(render_paa)
{
    File(in, out);
}

ORACLE_OP(render_pac)
{
    File(in, out);
}

// Some numbers of a script, repeated.
static std::vector<char> Words(Script& script, size_t size)
{
    std::vector<uint32_t> words(script.Choice(8) + 1);
    for (uint32_t& word : words)
    {
        word = script.Bits();
    }
    std::vector<char> bytes(size);
    for (size_t i = 0; i < size; i++)
    {
        bytes[i] = reinterpret_cast<const char*>(words.data())[i % (words.size() * 4)];
    }
    return bytes;
}

static int LoaderOf(const char* name)
{
    ITextureSourceFactory* factory = SelectTextureSourceFactory(name);
    return !factory ? 0 : factory == GTextureSourceJPEGFactory ? 2 : 1;
}

ORACLE_OP(render_pixels)
{
    static const char* const names[] = {"",       "a/",    "c:",      "c:a.pac", "a.PAA",   "a.b\\", "a/b.jpg",
                                        "a.JpEg", ".png",  "a.tga",   "a.b.bmp", "a.paa ", "a.paa/b", "a"};
    Oracle::Play(in,
                 [&](Script& script)
                 {
                     PacLevelMem mip;
                     const PacFormat format = static_cast<PacFormat>(script.Choice(11));
                     mip._dFormat = format;
                     switch (script.Choice(4))
                     {
                         case 0:
                         {
                             out.Int("loader", LoaderOf(names[script.Choice(14)]));
                             mip._w = static_cast<short>(script.Int());
                             const int align = 1 << script.Choice(5);
                             mip._pitch = static_cast<short>(script.Int());
                             mip.SetDestFormat(format, align);
                             out.Int("pitch", mip._pitch);
                             break;
                         }
                         case 1:
                         {
                             mip._w = static_cast<short>(1 + script.Choice(12));
                             mip._h = static_cast<short>(1 + script.Choice(4));
                             mip._pitch = static_cast<short>(mip._w * 2 + (script.Flag() ? 6 : 0));
                             std::vector<char> data = Words(script, mip.Size());
                             std::vector<char> with = Words(script, mip.Size());
                             mip.Interpolate(data.data(), with.data(), mip, script.Float());
                             out.Blob("mixed", data.data(), data.size());
                             break;
                         }
                         default:
                         {
                             mip._w = static_cast<short>(1 + script.Choice(12));
                             mip._h = static_cast<short>(1 + script.Choice(12));
                             std::vector<char> data = Words(script, 12 * 12 * 2);
                             const float u = script.Float();
                             out.Int("pixel", static_cast<DWORD>(mip.GetPixel(data.data(), u, script.Float())));
                             const int x = script.Choice(mip._w);
                             out.Int("pixel", static_cast<DWORD>(mip.GetPixelInt(data.data(), x, script.Choice(mip._h))));
                         }
                     }
                 });
}
