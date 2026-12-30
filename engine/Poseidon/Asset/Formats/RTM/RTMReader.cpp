// The Rust version of the readers. In C++ they are templates in the header.

#if POSEIDON_USE_RUST

#include <Poseidon/Asset/Formats/RTM/RTMReader.hpp>
#include <PoseidonRs/Bridge.hpp>

namespace Poseidon::Asset::Formats
{

static_assert(sizeof(BoneTransform) == 48);

static bool ReadHeader(QIStream& in, bool standard, RTMAnimation& anim)
{
    Rust::Reply reply;
    const bool ok = prs_rtm_header(Rust::Stream(in), standard, Rust::Reply::Write, &reply);
    anim = RTMAnimation{};
    anim.version = static_cast<RTMVersion>(reply.Count());
    anim.stepX = reply.Float();
    anim.stepY = reply.Float();
    anim.stepZ = reply.Float();
    anim.phases.resize(reply.Count());
    anim.boneNames.resize(reply.Count());
    for (std::string& name : anim.boneNames)
        name = reply.Text();
    return ok;
}

static bool ReadPhases(QIStream& in, bool standard, RTMAnimation& anim)
{
    Rust::Reply reply;
    const bool ok = prs_rtm_phases(Rust::Stream(in), standard, anim.boneNames.size(), anim.phases.size(),
                                   Rust::Reply::Write, &reply);
    for (RTMPhase& phase : anim.phases)
    {
        phase.time = reply.Float();
        reply.Array(phase.transforms);
    }
    return ok;
}

// Rust takes the rest of the stream, of which it may use only a part.
template <class Read>
static bool FromStandardStream(std::istream& in, RTMAnimation& anim, Read read)
{
    const std::streampos start = in.tellg();
    const std::string data = Rust::ReadAll(in);
    QIStream stream(data.data(), static_cast<int>(data.size()));
    const bool ok = read(stream, true, anim);
    in.clear();
    in.seekg(start + static_cast<std::streamoff>(stream.tellg()));
    if (!ok)
        in.setstate(std::ios::failbit);
    return ok;
}

bool readRTMHeader(QIStream& in, RTMAnimation& anim)
{
    return ReadHeader(in, false, anim);
}

bool readRTMHeader(std::istream& in, RTMAnimation& anim)
{
    return FromStandardStream(in, anim, ReadHeader);
}

bool readRTMPhases(QIStream& in, RTMAnimation& anim)
{
    return ReadPhases(in, false, anim);
}

bool readRTMPhases(std::istream& in, RTMAnimation& anim)
{
    return FromStandardStream(in, anim, ReadPhases);
}

bool readRTM(QIStream& in, RTMAnimation& anim)
{
    return readRTMHeader(in, anim) && readRTMPhases(in, anim);
}

static bool ReadBoth(QIStream& in, bool standard, RTMAnimation& anim)
{
    return ReadHeader(in, standard, anim) && ReadPhases(in, standard, anim);
}

bool readRTM(std::istream& in, RTMAnimation& anim)
{
    return FromStandardStream(in, anim, ReadBoth);
}

bool readRTMFromMemory(const uint8_t* data, size_t size, RTMAnimation& anim)
{
    QIStream in(data, static_cast<int>(size));
    return ReadBoth(in, true, anim);
}

bool readRTMFromFile(const char* path, RTMAnimation& anim)
{
    std::ifstream file(path, std::ios::binary);
    if (!file.good())
        return false;
    return readRTM(file, anim);
}

} // namespace Poseidon::Asset::Formats

#endif // POSEIDON_USE_RUST
