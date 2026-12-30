#include "Oracle.hpp"

#include <Poseidon/IO/Streams/QStream.hpp>

#include <memory>
#include <vector>

// The window is uninitialised in the engine. Zero it so that results are repeatable; the Rust
// port defines it as zero.
static std::unique_ptr<SSCompress> ZeroedCompressor()
{
    return std::make_unique<SSCompress>();
}

// Input: i32 output length, then the compressed stream.
ORACLE_OP(lzss_decode)
{
    QIStream stream(in.data.data(), in.data.size());
    int size = 0;
    stream.read(&size, sizeof(size));
    size = stream.fail() ? 0 : size & 0xfffff;
    std::vector<char> data(size);
    const bool ok = ZeroedCompressor()->Decode(data.data(), size, stream);
    out.Int("ok", ok);
    if (ok)
    {
        out.Blob("data", data.data(), data.size());
    }
    out.Int("pos", stream.tellg());
    out.Int("fail", stream.fail());
    out.Int("eof", stream.eof());
}

ORACLE_OP(lzss_encode)
{
    QOStream packed;
    ZeroedCompressor()->Encode(packed, in.data.data(), in.data.size());
    out.Blob("packed", packed.str(), packed.pcount());
}
