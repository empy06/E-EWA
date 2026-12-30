#include <Poseidon/Foundation/Common/Win.h>

#include <Poseidon/Audio/Streaming/WaveLoaders.hpp>
#include <Poseidon/Audio/Streaming/WaveStreamPlain.hpp>
#include <Poseidon/Audio/Core/Format/WaveBuffer.hpp>
#include <Poseidon/IO/FileServer.hpp>
#include <Poseidon/IO/Streams/QBStream.hpp>
#include <Poseidon/Foundation/Types/Pointers.hpp>
#include <Poseidon/Foundation/platform.hpp>
#if POSEIDON_USE_RUST
#include <PoseidonRs/Bridge.hpp>
#endif

namespace Poseidon
{

#if !POSEIDON_USE_RUST
// WSS file format support

#ifdef _MSC_VER
const int WSSMagic = '0SSW';
#else
const int WSSMagic = StrToInt("WSS0");
#endif

struct WSSHeader
{
    int magic;
    char deltaPack;
    char resvd[3];
};
#endif

WaveStream* WSSLoadFile(const char* name)
{
    QIFStream in;
    GFileServer->Open(in, name);
    if (in.fail() || in.eof())
    {
        return nullptr;
    }
#if POSEIDON_USE_RUST
    WAVEFORMATEX header;
    prs_wave_data data;
    if (!prs_wss_open(Rust::Bytes(in.act()), in.rest(), &header, &data))
    {
        return nullptr;
    }
    WaveBuffer buffer(in.GetBuffer(), header, in.tellg() + static_cast<int>(data.offset), static_cast<int>(data.size),
                      data.delta_pack);
    return new WaveStreamPlain(buffer);
#else
    WSSHeader wHeader;
    WAVEFORMATEX header;
    in.read(reinterpret_cast<char*>(&wHeader), sizeof(wHeader));
    if (wHeader.magic != WSSMagic)
    {
        in.seekg(-static_cast<int>(sizeof(wHeader)), QIOS::cur); // Intentional: seek backward
        wHeader.deltaPack = 0;
    }
    int deltaPack = wHeader.deltaPack;
    in.read(reinterpret_cast<char*>(&header), sizeof(header));
    if (in.fail() || in.eof())
    {
        return nullptr;
    }
    header.cbSize = 0;
    IFileBuffer* fBuffer = in.GetBuffer();

    if (in.fail() || in.eof())
    {
        return nullptr;
    }
    if (in.rest() <= 0)
    {
        return nullptr;
    }
    // Return part of file buffer

    WaveBuffer buffer(fBuffer, header, in.tellg(), in.rest(), deltaPack);
    return new WaveStreamPlain(buffer);
#endif
}

} // namespace Poseidon
