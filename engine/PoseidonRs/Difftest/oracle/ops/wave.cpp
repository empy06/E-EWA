#include "Oracle.hpp"

#include <Poseidon/Foundation/Common/Win.h>
#include <Poseidon/Audio/Core/Format/WaveBuffer.hpp>
#include <Poseidon/Audio/Core/Format/WaveFile.hpp>
#include <Poseidon/Audio/Streaming/WaveStream.hpp>
#include <Poseidon/Audio/Streaming/WaveStreamPlain.hpp>

#include <memory>
#include <vector>

using namespace Poseidon;

static_assert(sizeof(WAVEFORMATEX) == 18);

static Ref<IFileBuffer> MakeBuffer(const std::string& data)
{
    auto* buffer = new FileBufferMemory(static_cast<int>(data.size()));
    memcpy(buffer->GetWritableData(), data.data(), data.size());
    return buffer;
}

static void DumpFormat(Oracle::Dump& out, const WAVEFORMATEX& format)
{
    out.Int("tag", format.wFormatTag);
    out.Int("channels", format.nChannels);
    out.Int("samples per sec", format.nSamplesPerSec);
    out.Int("bytes per sec", format.nAvgBytesPerSec);
    out.Int("block align", format.nBlockAlign);
    out.Int("bits", format.wBitsPerSample);
    out.Int("extra", format.cbSize);
}

static void DumpSound(Oracle::Dump& out, const WaveStream* sound)
{
    out.Int("sound", sound != nullptr);
    if (!sound)
    {
        return;
    }
    WAVEFORMATEX format;
    sound->GetFormat(format);
    DumpFormat(out, format);
    const int total = sound->GetUncompressedSize();
    out.Int("total", total);
    // Marked, because some bytes may be left alone.
    auto read = [&](int offset, int size)
    {
        std::vector<char> data(size, '\xee');
        const int done = sound->GetData(data.data(), offset, size);
        out.Int("read", done);
        out.Blob("data", data.data(), data.size());
    };
    read(0, total);
    for (int offset = 0, i = 0; i < 4; offset += 40, i++)
    {
        read(offset, 40);
    }
    // Not in order, not on sample boundaries, past the end.
    const int offsets[] = {8, 28, 30, 34, 37, 0, 1, 4, 6, 8, total - 5, total - 1, total, total + 9};
    const int sizes[] = {20, 2, 4, 3, 11, 1, 3, 2, 2, 8, 20, 3, 4, 4};
    for (int i = 0; i < 14; i++)
    {
        read(offsets[i] < 0 ? 0 : offsets[i], sizes[i]);
    }
}

ORACLE_OP(wave_wav)
{
    std::unique_ptr<WaveStream> sound(SoundLoadMemory(in.data.data(), in.data.size(), ".WAV"));
    DumpSound(out, sound.get());

    QIFStream stream;
    stream.open(MakeBuffer(in.data));
    WaveFile file;
    file.Open(stream);
    out.Int("open", !file.GetError());
    if (file.GetError())
    {
        return;
    }
    DumpFormat(out, file.Format());
    file.StartDataRead();
    out.Int("data", !file.GetError());
    if (file.GetError())
    {
        return;
    }
    out.Int("offset", file.DataOffset());
    out.Int("size", file.DataSize());
    out.Int("samples", file.GetSamples());
    for (UINT size : {100, 0, 1, 700, 5000, 100000, 1})
    {
        std::vector<char> data(size);
        const UINT done = file.Read(size, data.data());
        out.Int("error", file.GetError());
        out.Blob("piece", data.data(), done);
    }
}

ORACLE_OP(wave_wss)
{
    std::unique_ptr<WaveStream> sound(SoundLoadMemory(in.data.data(), in.data.size(), ".wss"));
    DumpSound(out, sound.get());
}

// Input: start, size and packing, then anything. They index the whole input.
ORACLE_OP(wave_buffer)
{
    int header[3] = {};
    if (in.data.size() >= sizeof(header))
    {
        memcpy(header, in.data.data(), sizeof(header));
    }
    WAVEFORMATEX format{};
    WaveBuffer buffer(MakeBuffer(in.data), format, header[0], header[1], header[2]);
    out.Int("packing", buffer.GetFormat());
    out.Blob("packed", buffer.Data(), buffer.PackedSize());
    std::vector<char> all(buffer.UnpackedSize());
    buffer.Unpack(all.data(), static_cast<int>(all.size()));
    out.Blob("unpacked", all.data(), all.size());
    const WaveStreamPlain sound(buffer);
    DumpSound(out, &sound);
}
