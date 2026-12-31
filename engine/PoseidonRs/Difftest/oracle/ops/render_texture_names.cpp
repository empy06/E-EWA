#include "render.hpp"

#include <Poseidon/Foundation/Platform/AppConfig.hpp>
#include <Poseidon/Graphics/Dummy/TextBankDummy.hpp>
#include <Poseidon/Graphics/Textures/JpgImport.hpp>
#include <Poseidon/Graphics/Textures/LooseTextures.hpp>
#include <Poseidon/IO/ParamFileExt.hpp>

#include <filesystem>
#include <fstream>

using namespace Poseidon;
using Oracle::Dump;
using Oracle::Script;

// Access to a private member: explicit instantiation may name it. Reading the option from a command
// line needs a whole application.
template <auto Member>
struct Reveal
{
    friend void AllowLooseTextures(AppConfig& config) { config.*Member = true; }
};
template struct Reveal<&AppConfig::_looseTextures>;
void AllowLooseTextures(AppConfig& config);

// Pieces of names and patterns, chosen by a script.
static std::string Name(Script& script, int longest)
{
    static const std::string pieces[] = {
        "a",    "fire", "road", "default", "x",     ".",    ".", "..", "01", "7",      "9999999999", "\\",
        "/",    "\\",   "paa",  ".paa",    ".PAC",  ".jpg", ".JpEg", ".png", "*", "?", "?", "??????",
        "-1",   " ",    std::string(73, 'b'), std::string(250, 'c')};
    std::string name;
    for (int count = script.Choice(longest); count > 0; count--)
    {
        name += pieces[script.Choice(28)];
    }
    return name;
}

static void Animated(Script& script, Dump& out)
{
    static const char* const numbers[] = {"01", "7", "12x", "123456", "007"};
    static const char* const extensions[] = {".paa", ".x.paa", ""};
    std::string path = Name(script, 9);
    if (script.Flag())
    {
        path += std::string("\\fire.") + numbers[script.Choice(5)];
        path += extensions[script.Choice(3)];
    }
    out.Int("number", AbstractTextBank::AnimatedNumber(path.c_str()));
    if (path.size() < 256 && path.find_first_of("/\\") != std::string::npos)
    {
        char prefix[256];
        char postfix[256];
        AbstractTextBank::AnimatedName(path.c_str(), prefix, postfix);
        out.Text("prefix", prefix);
        out.Text("postfix", postfix);
    }
}

// Gives access to the surfaces that the bank has read from the settings.
class Surfaces : public TextBankDummy
{
  public:
    int Find(const std::string& path) const { return static_cast<int>(GetSurface(path.c_str())._roughness) - 1; }
};

static void Surface(Script& script, const std::string& file, Dump& out)
{
    std::vector<std::string> patterns(script.Choice(6));
    for (std::string& pattern : patterns)
    {
        pattern = Name(script, 5);
    }
    if (script.Flag())
    {
        patterns.push_back("default");
    }
    {
        std::ofstream settings(file);
        settings << "class CfgSurfaces\n{\n";
        for (size_t i = 0; i < patterns.size(); i++)
        {
            settings << "class S" << i << "\n{\nfiles=\"" << patterns[i] << "\";\nrough=" << i + 1
                     << ";\ndust=0;\nsoundEnviron=\"\";\n};\n";
        }
        settings << "};\n";
    }
    Pars.Clear();
    Pars.Parse(file.c_str());
    const Surfaces bank;
    for (int i = 0; i < 4; i++)
    {
        std::string path = Name(script, 6);
        if (script.Flag() && !patterns.empty())
        {
            path = patterns[script.Choice(static_cast<unsigned>(patterns.size()))];
            path.resize(path.size() - std::min<size_t>(path.size(), 6 * script.Choice(2)));
            path += ".paa";
        }
        out.Int("surface", bank.Find(path));
    }
}

static void Loose(Script& script, const std::string& folder, Dump& out)
{
    static const char* const stems[] = {"a", "a.b", ".", "a."};
    static const char* const extensions[] = {".paa", ".PAC", ".jpg", ".jpeg", ".png", ".tga", ".x", ""};
    static const char* const loose[] = {".png", ".tga", ".jpg", ".jpeg"};
    const int there = script.Choice(32);
    const std::string stem = folder + "/dir/" + stems[script.Choice(4)];
    std::filesystem::remove_all(folder);
    std::filesystem::create_directories(folder + "/dir");
    for (int i = 0; i < 4; i++)
    {
        if (there >> i & 1)
        {
            std::ofstream(stem + loose[i]) << "x";
        }
    }
    const std::string path = stem + extensions[script.Choice(8)];
    const std::string found = Graphics::ResolveLooseTexturePath(path.c_str()).Data();
    out.Text("file", found.substr(folder.size() + 1));
    std::filesystem::remove_all(folder);
}

ORACLE_OP(render_texture_names)
{
    AllowLooseTextures(AppConfig::Instance());
    const std::string temporary = in.path + ".files";
    Oracle::Play(in,
                 [&](Script& script)
                 {
                     switch (script.Choice(3))
                     {
                         case 0:
                             return Animated(script, out);
                         case 1:
                             return Surface(script, in.path + ".cfg", out);
                         default:
                             return Loose(script, temporary, out);
                     }
                 });
    std::filesystem::remove(in.path + ".cfg");
}

// The whole file that the picture is in: TGA with 32 bits, rows from top to bottom.
static std::vector<uint8_t> Tga(int width, int height, const std::vector<uint8_t>& rgba)
{
    std::vector<uint8_t> file(18);
    file[2] = 2;
    file[12] = static_cast<uint8_t>(width);
    file[14] = static_cast<uint8_t>(height);
    file[16] = 32;
    file[17] = 0x28;
    for (size_t i = 0; i < rgba.size(); i += 4)
    {
        file.insert(file.end(), {rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]});
    }
    return file;
}

ORACLE_OP(render_pictures)
{
    static const int sides[] = {1, 2, 4, 8, 16, 32, 64, 128, 3, 12};
    Oracle::Play(in,
                 [&](Script& script)
                 {
                     const int width = sides[script.Choice(10)];
                     const int height = sides[script.Choice(10)];
                     std::vector<uint32_t> words(script.Choice(16) + 1);
                     for (uint32_t& word : words)
                     {
                         word = script.Bits();
                     }
                     std::vector<uint8_t> rgba(static_cast<size_t>(width) * height * 4);
                     for (size_t i = 0; i < rgba.size(); i++)
                     {
                         rgba[i] = reinterpret_cast<const uint8_t*>(words.data())[i % (words.size() * 4)];
                     }
                     const std::vector<uint8_t> file = Tga(width, height, rgba);
                     TextureSourceJPEG source;
                     const bool loaded = source.InitFromMemory(file.data(), file.size(), "picture");
                     out.Int("levels", source.GetMipmapCount());
                     if (!loaded)
                     {
                         return;
                     }
                     out.Int("average", static_cast<DWORD>(source.GetAverageColor()));
                     for (int format = 0; format < PacFormatN; format++)
                     {
                         PacLevelMem mip;
                         mip._w = static_cast<short>(width);
                         mip._h = static_cast<short>(height);
                         mip._dFormat = static_cast<PacFormat>(format);
                         std::vector<uint8_t> texture(rgba.size());
                         const bool supported = source.GetMipmapData(texture.data(), mip, 0);
                         const size_t size = format == PacARGB8888 ? rgba.size() : rgba.size() / 2;
                         out.Blob("texture", texture.data(), supported ? size : 0);
                     }
                 });
}
