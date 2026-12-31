#include "Stage.hpp"

#include <Poseidon/Core/Config/EngineConfig.hpp>
#include <Poseidon/Core/Global.hpp>
#include <Poseidon/Foundation/Memory/MemFreeReq.hpp>
#include <Poseidon/Graphics/Textures/Image.hpp>
#include <Poseidon/IO/ParamFile/ParamFile.hpp>
#include <Poseidon/IO/Streams/QBStream.hpp>
#include <PoseidonGL33/TextureGL33.hpp>

#include <spdlog/sinks/base_sink.h>

#include <fstream>

extern ParamFile Remaster;

namespace Oracle
{
ORACLE_EXPOSE(InterpolateOf, &TextureGL33::_interpolate);
}
using namespace Oracle;

namespace
{
void SaveFile(const std::string& path, const std::string& data)
{
    // Someone may still have the old file open.
    std::filesystem::remove(path);
    std::ofstream(path, std::ios::binary).write(data.data(), static_cast<std::streamsize>(data.size()));
}

void DumpColor(Dump& out, const char* name, ColorVal color)
{
    const float parts[] = {color.R(), color.G(), color.B(), color.A()};
    out.Floats(name, parts, 4);
}

// What callers can ask a texture for. Its headers must be loaded.
void Describe(Dump& out, Texture& texture)
{
    out.Int("levels", texture.ANMipmaps());
    out.Int("limit", texture.AMaxSize());
    out.Int("width", texture.AWidth());
    out.Int("height", texture.AHeight());
    out.Int("alpha", texture.IsAlpha());
    out.Int("transparent", texture.IsTransparent());
    for (int level = 0; level < std::min(texture.ANMipmaps(), MAX_MIPMAPS); level++)
    {
        const AbstractMipmapLevel& mip = texture.AMipmap(level);
        out.Int("level width", mip._w);
        out.Int("level height", mip._h);
        out.Int("pitch", mip._pitch);
        out.Int("source", mip.SrcFormat());
        out.Int("format", mip.DstFormat());
        out.Int("start", mip._start);
    }
    DumpColor(out, "average", texture.GetColor());
}

// Counts the errors that the decoders in Pactext.cpp report. Their Rust reports fewer for the same
// pixels, so NoteErrors leaves them out.
struct DecoderErrors : spdlog::sinks::base_sink<std::mutex>
{
    int count = 0;

    static DecoderErrors& Get()
    {
        static const std::shared_ptr<DecoderErrors> sink = []
        {
            auto added = std::make_shared<DecoderErrors>();
            for (spdlog::logger* logger : LogDetail::g_loggers)
                logger->sinks().push_back(added);
            return added;
        }();
        return *sink;
    }

  protected:
    void sink_it_(const spdlog::details::log_msg& message) override
    {
        const std::string_view text(message.payload.data(), message.payload.size());
        const auto has = [text](std::string_view part) { return text.find(part) != text.npos; };
        // The backend asks for these three itself.
        const bool isOwn =
            has(" : Texture format") || has(" : Unsupported interpolation format.") || has(" : Bad texture format.");
        const bool isDecoder = has("Pactext.cpp(") || has("Extreme texture size");
        if (message.level >= spdlog::level::err && isDecoder && !isOwn)
            count++;
    }
    void flush_() override {}
};

void ForgetErrors()
{
    DecoderErrors::Get().count = 0;
    Foundation::LoggingSystem::ResetErrorCount();
}

void NoteErrors()
{
    FakeGL::Get().Note("errors", Foundation::LoggingSystem::GetErrorCount() - DecoderErrors::Get().count);
    ForgetErrors();
}

const char* const Extensions[] = {".paa", ".pac", ".jpg", ".png", ".tga", ".bmp"};
} // namespace

// A texture from a file: the first two bytes are the kind of file and which levels are asked for.
ORACLE_OP(gl33_texture)
{
    if (in.data.size() < 2)
        return;
    const auto kind = static_cast<unsigned char>(in.data[0]), levels = static_cast<unsigned char>(in.data[1]);
    Stage stage(out);
    Engine& engine = stage.Start();
    ForgetErrors();
    const std::string path = stage.Folder() + "/test" + Extensions[(kind & 7) % 6];
    SaveFile(path, in.data.substr(2));

    Ref<Texture> texture = engine.TextBank()->Load(path.c_str());
    out.Int("loaded", texture.NotNull());
    if (texture)
    {
        if (kind & 8)
            texture->SetMaxSize(16 << (kind >> 6));
        for (int level : {levels & 7, levels >> 3 & 7, levels >> 6})
        {
            const MipInfo mip = engine.TextBank()->UseMipmap(texture, level, level);
            out.Int("level", mip._level);
            out.Int("handle", mip.IsOK());
            NoteErrors();
        }
        Describe(out, *texture);
        NoteErrors();
        if (kind & 16)
        {
            for (int level = 0; level < texture->ANMipmaps(); level++)
                DumpColor(out, "pixel", texture->GetPixel(level, 0.3f, 0.7f));
        }
        NoteErrors();
        out.Int("kind of alpha", texture->GetAlphaClass());
    }
    texture.Free();
    ForgetErrors();
    stage.Stop();
}

// --- Many textures, over several frames ---

namespace
{
void Append(std::string& to, uint32_t value, int bytes)
{
    for (int i = 0; i < bytes; i++)
        to += static_cast<char>(value >> (8 * i));
}

// The compression of the files, without any repeated part.
void AppendPacked(std::string& to, const std::string& data)
{
    int32_t sum = 0;
    for (size_t i = 0; i < data.size(); i++)
    {
        if (i % 8 == 0)
            to += '\xff';
        to += data[i];
        sum += static_cast<signed char>(data[i]);
    }
    Append(to, static_cast<uint32_t>(sum), 4);
}

std::string Noise(size_t size, uint32_t seed)
{
    std::string noise(size, 0);
    for (char& byte : noise)
    {
        seed = seed * 1103515245 + 12345;
        // Some equal neighbours, and many bytes of 0 and 255.
        byte = static_cast<char>(seed & 0x10000 ? seed >> 24 : seed & 0x20000 ? 0xff : 0);
    }
    return noise;
}

void AppendTag(std::string& to, const char* name, const std::string& data)
{
    to += "GGAT";
    to += std::string(name, 4);
    Append(to, static_cast<uint32_t>(data.size()), 4);
    to += data;
}

struct FileLook
{
    int format; // magic of a PAA file, 0 for a PAC
    int width, height;
    int levels;
    uint32_t seed;
    bool hasOffsets, hasAverage, hasFlags;
    bool isCut; // only the sizes of the levels
};

std::string MakeFile(const FileLook& look)
{
    std::string file;
    if (look.format)
        Append(file, static_cast<uint32_t>(look.format), 2);
    if (look.hasAverage)
    {
        std::string average;
        Append(average, look.seed | (look.seed & 0x100 ? 0xff000000u : 0), 4);
        AppendTag(file, "CGVA", average);
    }
    if (look.hasFlags)
    {
        std::string flags;
        Append(flags, look.seed >> 5 & 3, 4);
        AppendTag(file, "GALF", flags);
    }
    size_t offsets = 0;
    if (look.hasOffsets)
    {
        AppendTag(file, "SFFO", std::string(64, 0));
        offsets = file.size() - 64;
    }
    const int colors = look.format ? 0 : 16;
    Append(file, static_cast<uint32_t>(colors), 2);
    for (int i = 0; i < colors; i++)
        Append(file, i == 3 && (look.seed & 0x200) ? 0xff00ff : look.seed * static_cast<uint32_t>(i + 1), 3);
    for (int level = 0; level < look.levels; level++)
    {
        const int width = look.width >> level, height = look.height >> level;
        if (width < 1 || height < 1)
            break;
        if (look.hasOffsets && level < 16)
        {
            std::string start;
            Append(start, static_cast<uint32_t>(file.size()), 4);
            file.replace(offsets + level * 4, 4, start);
        }
        const size_t pixels = static_cast<size_t>(width) * height;
        const size_t blocks = static_cast<size_t>((width + 3) / 4) * ((height + 3) / 4);
        const uint32_t seed = look.seed + level;
        std::string data;
        const bool isPacked = look.format == 0 && (look.seed & 0x400);
        if (look.isCut)
            ;
        else if (look.format == 0)
        {
            std::string indices = Noise(pixels, seed);
            for (char& index : indices)
                index &= 15;
            if (isPacked)
                AppendPacked(data, indices);
            else
            {
                // Runs of up to 128 different values.
                for (size_t i = 0; i < pixels; i += 128)
                {
                    const size_t run = std::min<size_t>(128, pixels - i);
                    data += static_cast<char>(run - 1);
                    data += indices.substr(i, run);
                }
            }
        }
        else if (look.format == 0x8888)
            data = Noise(pixels * 4, seed);
        else if (look.format >= 0xff01)
            data = Noise(blocks * (look.format == 0xff01 ? 8 : 16), seed);
        else
            AppendPacked(data, Noise(pixels * 2, seed));
        if (isPacked)
        {
            Append(file, 1234, 2);
            Append(file, 8765, 2);
        }
        Append(file, static_cast<uint32_t>(width), 2);
        Append(file, static_cast<uint32_t>(height), 2);
        Append(file, static_cast<uint32_t>(data.size()), 3);
        file += data;
    }
    Append(file, 0, 4);
    return file;
}

struct Bank
{
    Stage& stage;
    Script& script;
    Dump& out;
    Engine& engine;
    AbstractTextBank* bank; // the one of the engine
    // C++ writes past the end of its memory for many inputs that are not from the game, and mostly crashes
    // sooner or later. Most scripts avoid these, so that the other steps can be compared:
    // - A pixel of a texture with DXT, for which C++ takes no memory.
    // - Widths for which a row is longer in memory than on the graphics card.
    // - A file that got larger, or has another format, while a texture made from it is still there.
    // - A texture mixed with one whose headers no one loaded, or that has other sizes.
    const bool isCareful;
    QFBank* files = nullptr;
    Ref<Texture> held[8] = {};
    int skies = 0;

    // The folder and the kind of file decide what a texture may be.
    static constexpr const char* Names[] = {
        "a.paa",          "b.paa",
        "c.paa",          "d.pac",
        "e.pac",          "fonts\\f.paa",
        "merged\\g.paa",  "x\\anim.00.paa",
        "x\\anim.01.paa", "h.png",
        "i.tga",          "j.jpg",
        "k.bmp",          "bank/l.paa",
        "bank/m.paa",     "bank/n.pac",
        "missing.paa",    "#(argb,8,8,3)color",
        "o.dds",          "",
        "bank\\l.paa",
    };
    static constexpr int Files = 13; // that get written

    const char* Name() { return Names[script.Choice(8) < 7 ? script.Choice(16) : script.Choice(std::size(Names))]; }

    static std::string Slashes(std::string name)
    {
        std::replace(name.begin(), name.end(), '\\', '/');
        return name;
    }

    FileLook Look(bool isPac)
    {
        static const int formats[] = {0x4444, 0x1555, 0x8080, 0x8888, 0xff01, 0xff02, 0xff03, 0xff04, 0xff05, 0xff01};
        FileLook look{};
        look.format = isPac ? 0 : formats[script.Choice(10)];
        look.width = 4 << script.Choice(6);
        look.height = script.Flag() ? look.width : 4 << script.Choice(6);
        look.levels = 1 + script.Choice(8);
        if (script.Choice(12) == 0)
        {
            look.width = isCareful ? 4 + 4 * script.Choice(15) : 2 + script.Choice(60);
            look.height = isCareful ? 4 + 4 * script.Choice(15) : 2 + script.Choice(60);
        }
        look.seed = script.Bits();
        look.hasOffsets = script.Choice(3) != 0;
        look.hasAverage = script.Flag();
        look.hasFlags = script.Flag();
        look.isCut = script.Choice(16) == 0 && !(isCareful && isPac);
        return look;
    }

    FileLook looks[13] = {};

    void Write(int index, bool isFirst = false)
    {
        const std::string name = Slashes(Names[index]);
        const std::string extension = name.substr(name.size() - 4);
        if (extension == ".paa" || extension == ".pac")
        {
            FileLook look = Look(extension == ".pac");
            const FileLook before = looks[index];
            // Without a new look at the headers, data gets read from the old offsets.
            const bool isBounded = look.format != 0 && look.format < 0x8888 && look.format == before.format;
            const bool reloads = !isFirst && (script.Flag() || (isCareful && !isBounded));
            if (isCareful && !isFirst)
            {
                // Data of 8888 has any size, even that of a level that is not there.
                if (look.format == 0x8888)
                    look = before;
                look.width = std::min(look.width, before.width);
                look.height = std::min(look.height, before.height);
                look.hasOffsets |= look.format == 0 || look.format == 0x8888;
            }
            const auto isPower = [](int size) { return (size & (size - 1)) == 0; };
            if (isCareful && !(isPower(look.width) && isPower(look.height)))
                look.levels = 1; // the others would have such a width
            looks[index] = look;
            SaveFile(name, MakeFile(look));
            if (reloads)
                Reload();
            return;
        }
        if (extension == ".jpg")
        {
            static const char* const pictures[] = {"jpg/checker_32x32.jpg", "jpg/gradient_128x64.jpg",
                                                   "jpg/gradient_64x64.jpg", "jpg/nonpow2_33x33.jpg"};
            std::filesystem::copy_file(static_cast<const char*>(Fixture(pictures[script.Choice(4)])), name,
                                       std::filesystem::copy_options::overwrite_existing);
            return;
        }
        const int width = 1 << script.Choice(8), height = script.Flag() ? width : 1 << script.Choice(8);
        const std::string noise = Noise(static_cast<size_t>(width) * height * 4, script.Bits());
        Image::FromRGBA(width, height, std::vector<uint8_t>(noise.begin(), noise.end())).Save(name);
    }

    // A PBO file with three textures.
    void Pack()
    {
        std::string entries, contents;
        // The bank forgets textures that are in it by their whole name, as only the last one here.
        for (const char* name : {"m.paa", "l.paa", "n.pac", "a.paa"})
        {
            const std::string data = MakeFile(Look(name[0] == 'n'));
            entries += std::string(name) + '\0';
            for (uint32_t number : {0u, 0u, 0u, 0u, static_cast<uint32_t>(data.size())})
                Append(entries, number, 4);
            contents += data;
        }
        SaveFile("bank.pbo", entries + std::string(21, 0) + contents);
        const int index = GFileBanks.Add();
        files = &GFileBanks.Set(index);
        files->open("bank");
        files->SetPrefix("bank\\");
        files->Lock();
        GUseFileBanks = true;
    }

    Ref<Texture>& Slot() { return held[script.Choice(8)]; }

    void Load(Ref<Texture>& slot)
    {
        slot = script.Choice(6) == 0 ? GlobLoadTexture(Name()) : bank->Load(Name());
        out.Int("loaded", slot.NotNull());
    }

    void Reload()
    {
        // The file server keeps the last file.
        GFileServer->FlushBank(nullptr);
        bank->ForceReloadAll();
    }

    // Loads the headers of the texture that is mixed into another one, which the bank does not do.
    void Prepare(Texture& texture)
    {
        Texture* other = (static_cast<TextureGL33&>(texture).*Get(InterpolateOf{})).GetRef();
        if (other && isCareful)
            other->LoadHeaders();
    }

    void Use(Texture* texture)
    {
        if (texture)
            Prepare(*texture);
        if (texture && script.Choice(4) == 0)
        {
            const int wanted = script.Choice(6);
            bank->PrepareMipmap(texture, wanted, script.Choice(6));
        }
        const int level = script.Choice(16) == 0 ? script.Choice(12) - 2 : script.Choice(5);
        const int top = script.Flag() ? 0 : script.Choice(8) - 1;
        const MipInfo mip = bank->UseMipmap(texture, level, top);
        out.Int("level", mip._level);
        out.Int("same", mip._texture == texture);
        if (texture)
            out.Int("handle", static_cast<TextureGL33*>(texture)->GetHandle());
    }

    void Mix(Ref<Texture>& slot)
    {
        std::string from = Name(), to = Name();
        if (isCareful)
        {
            // Like the weather, which goes from one sky to the next.
            if (skies == 0 || script.Flag())
            {
                skies += skies == 0 ? 2 : 1;
                for (int i = skies == 2 ? 0 : skies - 1; i < skies; i++)
                {
                    FileLook look = Look(false);
                    look.width = 64, look.height = 32, look.levels = 4;
                    // Mixed with another format, its last row is too long.
                    if (look.format == 0x8888)
                        look.format = 0x8080;
                    SaveFile("sky" + std::to_string(i) + ".paa", MakeFile(look));
                }
            }
            from = "sky" + std::to_string(skies - 2) + ".paa";
            to = "sky" + std::to_string(skies - 1) + ".paa";
            if (script.Choice(8) == 0)
                std::filesystem::remove(from);
        }
        // Around the numbers where it is one of the two or gets changed.
        const float factor = script.Flag() ? Between(script, 0, 1) : static_cast<float>(script.Choice(65)) / 64;
        slot = bank->LoadInterpolated(from.c_str(), to.c_str(), factor);
        out.Int("mixed", slot.NotNull());
        if (slot && script.Choice(8) != 0)
        {
            // As the sky does.
            if (script.Flag())
                slot->SetMaxSize(1024);
            slot->LoadHeaders();
            SetLevels(*slot, script.Choice(4) == 0 ? 1 + script.Choice(8) : 1);
        }
    }

    static void SetLevels(Texture& texture, int count)
    {
        // C++ would look at the size of the level before the first.
        texture.LoadHeaders();
        if (texture.ANMipmaps() > 0)
            texture.ASetNMipmaps(count);
    }

    void Ask(Texture& texture)
    {
        switch (script.Choice(5))
        {
            case 0:
                texture.LoadHeaders();
                break;
            case 1:
                out.Int("height", texture.AHeight(script.Choice(4)));
                break;
            case 2:
                DumpColor(out, "average", texture.GetColor());
                break;
            case 3:
                out.Int("kind of alpha", texture.GetAlphaClass());
                break;
            case 4:
                out.Int("valid", texture.VerifyChecksum(MipInfo(&texture, 0)));
                texture.LoadHeaders();
                break;
        }
        Prepare(texture);
        texture.LoadHeaders();
        Describe(out, texture);
        const int levels = std::min(texture.ANMipmaps(), MAX_MIPMAPS);
        // Those made in memory have no file to read.
        if (levels > 0 && texture.GetName().GetLength() > 0 && script.Flag())
        {
            const int level = script.Choice(levels);
            if (isCareful && texture.AMipmap(level).DstFormat() >= PacDXT1)
                return;
            const float u = Between(script, -0.1f, 1.1f), v = Between(script, -0.1f, 1.1f);
            Texture* other = static_cast<TextureGL33&>(texture).*Get(InterpolateOf{});
            const std::string file = other ? static_cast<const char*>(other->GetName()) : "";
            const bool hides = other && script.Choice(4) == 0 && std::filesystem::exists(file);
            if (hides)
            {
                std::filesystem::rename(file, "hidden");
                GFileServer->FlushBank(nullptr);
            }
            DumpColor(out, "pixel", texture.GetPixel(level, u, v));
            if (hides)
                std::filesystem::rename("hidden", file);
        }
    }

    void Change(Texture& texture)
    {
        switch (script.Choice(5))
        {
            case 0:
            case 1:
                texture.SetMaxSize(8 << script.Choice(8));
                break;
            case 2:
            {
                const int min = script.Choice(6) - 1;
                texture.SetMipmapRange(min, script.Choice(6));
                break;
            }
            case 3:
                SetLevels(texture, 1 + script.Choice(8));
                break;
            case 4:
                texture.SetMultitexturing(script.Choice(2));
                break;
        }
    }

    void Paint(Ref<Texture>& slot)
    {
        if (slot && script.Choice(slot->GetName().GetLength() == 0 ? 2 : 8) == 0)
        {
            const std::string pixels = Noise(static_cast<size_t>(slot->AWidth()) * slot->AHeight() * 4, script.Bits());
            bank->UpdateDynamic(slot, script.Choice(8) ? pixels.data() : nullptr, static_cast<uint32_t>(pixels.size()));
            return;
        }
        const int width = 1 << script.Choice(7), height = script.Flag() ? width : 1 + script.Choice(100);
        const std::string pixels = Noise(static_cast<size_t>(width) * height * 4, script.Bits());
        slot = bank->CreateDynamic(width, height, script.Choice(8) ? pixels.data() : nullptr,
                                  static_cast<uint32_t>(pixels.size()), script.Flag());
        out.Int("painted", slot.NotNull());
    }

    void Whole()
    {
        switch (script.Choice(16))
        {
            case 0:
                bank->FlushTextures();
                break;
            case 1:
                bank->ReleaseAllTextures();
                break;
            case 2:
            case 3:
                if (script.Choice(8))
                    Reload();
                else
                    bank->ForceReloadAll();
                break;
            case 4:
                bank->Compact();
                break;
            case 5:
            case 6:
                bank->Preload();
                break;
            case 7:
                if (files)
                    bank->FlushBank(files);
                break;
            case 8:
            case 9:
                bank->BoostLoadBudget(script.Choice(4));
                break;
            case 10:
                out.Int("valid", bank->VerifyChecksums());
                break;
            case 11:
                bank->LockAllTextures();
                bank->UnlockAllTextures();
                break;
            case 12:
                if (script.Flag())
                {
                    engine.ResetForRemount();
                    break;
                }
                // The engine forgets its bank and makes a new one. The textures stay.
                static int rate = 60;
                engine.OnFullscreenChanged(false);
                engine.SwitchRefreshRate(++rate);
                bank = engine.TextBank();
                break;
            case 13:
                ENGINE_CONFIG.maxObjText = 16 << script.Choice(9);
                break;
            case 14:
                ENGINE_CONFIG.maxAnimText = 16 << script.Choice(9);
                break;
            case 15:
                for (int i = 0; i < bank->NTextures(); i++)
                {
                    Texture* texture = bank->GetTexture(i);
                    // Not where this program was built.
                    const char* name = texture ? texture->Name() : "none";
                    out.Text("name", name[0] == '/' ? "of the stage" : name);
                }
                break;
        }
    }

    void Trouble()
    {
        FakeGL& gl = FakeGL::Get();
        switch (script.Choice(4))
        {
            case 0:
                // Each try to make one calls it twice, once more for each level, and then for a small one.
                gl.failTextureIn = 1 + script.Choice(3);
                gl.failTextures = script.Flag() ? script.Choice(4) : script.Choice(16);
                break;
            case 1:
                gl.errors.assign(script.Choice(8), 0);
                gl.errors.push_back(0x0502);
                break;
            case 2:
                gl.memoryInfo[0] = Megabytes() * 1024;
                break;
            case 3:
                gl.hideExtensions = !gl.hideExtensions;
                break;
        }
    }

    // Around the sizes with special meaning: less than 32 MB is not believed, more than 512 MB is not used.
    int Megabytes()
    {
        static const int sizes[] = {0, 31, 32, 33, 40, 64, 300, 511, 512, 600, 2047};
        return sizes[script.Choice(std::size(sizes))];
    }

    void Frame()
    {
        if (script.Choice(4) == 0)
        {
            engine.InitDraw(false, PackedColor(0));
            engine.FinishDraw();
            engine.NextFrame();
        }
        else
        {
            bank->FinishFrame();
            bank->StartFrame();
        }
        out.Float("drop down", Glob.fullDropDownChange);
        Glob.fullDropDownChange = 0;
    }

    void Memory()
    {
        Foundation::MemoryDomainStat domains[32];
        const int count = Foundation::MemorySnapshotDomains(domains, 32);
        // A bank that the engine has forgotten is still listed. Its numbers mean nothing.
        const Foundation::MemoryDomainStat* newest = nullptr;
        for (int i = 0; i < count; i++)
        {
            if (!strcmp(domains[i].name, "Textures"))
                newest = &domains[i];
        }
        if (!newest)
            return;
        out.Int("held", static_cast<int64_t>(newest->heldBytes));
        out.Int("budget", static_cast<int64_t>(newest->budgetBytes));
        out.Int("textures", static_cast<int64_t>(newest->heldItems));
    }

    void Step()
    {
        const int kind = script.Choice(32);
        Ref<Texture>& slot = Slot();
        if (kind < 6)
            Load(slot);
        else if (kind < 15)
            Use(slot);
        else if (kind == 15 && bank->NTextures() > 0)
            // Can be one that failed to be made, or belongs to another one.
            Use(bank->GetTexture(script.Choice(bank->NTextures())));
        else if (kind < 20)
            Frame();
        else if (kind == 20)
            Mix(slot);
        else if (kind == 21)
            slot.Free();
        else if (kind == 22)
            Paint(slot);
        else if (kind < 25 && slot)
            Ask(*slot);
        else if (kind == 25 && slot)
            Change(*slot);
        else if (kind == 26)
        {
            const int index = script.Choice(Files);
            if (script.Choice(4) == 0)
            {
                std::filesystem::remove(Slashes(Names[index]));
                GFileServer->FlushBank(nullptr);
                for (int i = 0; i < bank->NTextures(); i++)
                {
                    Texture* texture = bank->GetTexture(i);
                    if (texture && texture->GetName() == RStringB(Names[index]))
                        Ask(*texture);
                }
            }
            else
                Write(index);
        }
        else if (kind < 29)
            Whole();
        else if (kind == 29)
            Trouble();
        else if (kind == 30)
        {
            for (int i = 0; i < bank->NTextures(); i++)
                Use(bank->GetTexture(i));
        }
        Memory();
        NoteErrors();
    }
};
} // namespace

ORACLE_OP(gl33_textures)
{
    Script script(in.data);
    const bool isCareful = script.Choice(8) != 0;
    // What C++ gives after it has written past the end of its memory means nothing, even if it does not
    // crash. These scripts only show that Rust does not crash.
    Dump ignored;
    Dump& result = isCareful ? out : ignored;
    Stage stage(result);
    Fixture("");
    std::filesystem::current_path(stage.Folder());
    for (const char* folder : {"fonts", "merged", "x"})
        std::filesystem::create_directory(folder);

    FakeGL& gl = FakeGL::Get();
    static const char* const vendors[] = {"", "GL_NVX_gpu_memory_info", "GL_ATI_meminfo", "GL_NVX_gpu_memory_info"};
    gl.vendorExtension = vendors[script.Choice(4)];
    gl.memoryInfo[0] = 32 * 1024 << script.Choice(3);
    if (script.Choice(4) == 0)
        gl.maxAnisotropy = static_cast<float>(script.Choice(10));

    static constexpr const char* details[] = {"detail", "specular", "grass", "waterBump"};
    std::string config = "class CfgDetailTextures {";
    const int present = script.Choice(3) == 0 ? script.Choice(16) : 0;
    for (int i = 0; i < 4; i++)
    {
        config += std::string(details[i]) + "=\"" + details[i] + ".paa\";";
        if (present >> i & 1)
            SaveFile(std::string(details[i]) + ".paa", MakeFile({0xff01, 64, 64, 5, 7u + i, true, true, false, false}));
    }
    SaveFile("remaster.cpp", config + "};");
    Remaster.Parse("remaster.cpp");

    Engine& engine = stage.Start();
    ForgetErrors();
    Bank bank{stage, script, result, engine, engine.TextBank(), isCareful};
    for (int i = 0; i < Bank::Files; i++)
        bank.Write(i, true);
    if (script.Flag())
        bank.Pack();
    engine.TextBank()->StartFrame();
    ForgetErrors();
    while (script.More())
    {
        result.Text("step", "");
        bank.Step();
    }
    for (Ref<Texture>& texture : bank.held)
        texture.Free();
    ForgetErrors();
    stage.Stop();
}

// Textures so large that they do not all fit. Their files are cut, which no one has to read then.
ORACLE_OP(gl33_memory)
{
    Script script(in.data);
    Stage stage(out);
    Fixture("");
    std::filesystem::current_path(stage.Folder());
    FakeGL& gl = FakeGL::Get();
    gl.vendorExtension = script.Flag() ? "GL_NVX_gpu_memory_info" : "GL_ATI_meminfo";
    gl.memoryInfo[0] = (32 + script.Choice(16)) * 1024;
    Engine& engine = stage.Start();
    ForgetErrors();
    Bank bank{stage, script, out, engine, engine.TextBank(), true};
    Ref<Texture> textures[24];
    for (int i = 0; i < 24; i++)
    {
        FileLook look{};
        look.format = script.Choice(4) == 0 ? 0x1555 : 0xff05;
        look.width = 1024 << script.Choice(2);
        look.height = 1024 << script.Choice(2);
        look.levels = 7;
        look.isCut = true;
        // The last ones are mixed from two others, which cannot go while that is done.
        const auto name = [](int i) { return "large" + std::to_string(i) + ".paa"; };
        if (i < 20)
        {
            SaveFile(name(i), MakeFile(look));
            textures[i] = engine.TextBank()->Load(name(i).c_str());
            continue;
        }
        for (int part : {i, i + 4})
        {
            look.width = look.height = 1024, look.format = 0x1555;
            SaveFile(name(part), MakeFile(look));
        }
        textures[i] = engine.TextBank()->LoadInterpolated(name(i).c_str(), name(i + 4).c_str(), 0.5f);
        textures[i]->LoadHeaders();
        textures[i]->ASetNMipmaps(7);
    }
    ForgetErrors();
    // Two or three of them at a time, as when someone walks through a town.
    while (script.More())
    {
        out.Text("step", "");
        const int kind = script.Choice(16);
        if (kind < 9)
        {
            Texture* texture = textures[script.Choice(3) ? script.Choice(24) : 20 + script.Choice(4)];
            const int level = script.Choice(3);
            if (script.Choice(4) == 0)
                texture = static_cast<TextureGL33*>(texture)->*Get(InterpolateOf{});
            if (texture)
                out.Int("level", engine.TextBank()->UseMipmap(texture, level, level)._level);
        }
        else if (kind < 14)
            bank.Frame();
        else if (kind == 14 && script.Choice(3) == 0)
            bank.Trouble();
        else if (kind == 15)
            engine.TextBank()->BoostLoadBudget(20);
        bank.Memory();
        NoteErrors();
    }
    for (Ref<Texture>& texture : textures)
        texture.Free();
    ForgetErrors();
    stage.Stop();
}
