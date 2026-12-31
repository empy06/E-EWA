#include "Stage.hpp"

#include <fstream>

using namespace Oracle;

// A texture from a file: the first two bytes are the kind of file and which levels are asked for.
ORACLE_OP(gl33_texture)
{
    if (in.data.size() < 2)
        return;
    const auto kind = static_cast<unsigned char>(in.data[0]), levels = static_cast<unsigned char>(in.data[1]);
    Stage stage(out);
    Engine& engine = stage.Start();
    const std::string path = stage.Folder() + (kind % 2 ? "/test.pac" : "/test.paa");
    std::ofstream(path, std::ios::binary).write(in.data.data() + 2, static_cast<std::streamsize>(in.data.size() - 2));

    Ref<Texture> texture = engine.TextBank()->Load(path.c_str());
    out.Int("loaded", texture.NotNull());
    if (texture)
    {
        if (kind & 2)
            texture->SetMaxSize(16 << (kind >> 6));
        for (int level : {levels & 7, levels >> 3 & 7, levels >> 6})
        {
            const MipInfo mip = engine.TextBank()->UseMipmap(texture, level, level);
            out.Int("level", mip._level);
            out.Int("handle", mip.IsOK());
            stage.NoteErrors();
        }
        out.Int("width", texture->AWidth());
        out.Int("height", texture->AHeight());
        out.Int("alpha", texture->IsAlpha());
        out.Int("transparent", texture->IsTransparent());
    }
    texture.Free();
    stage.Stop();
}
