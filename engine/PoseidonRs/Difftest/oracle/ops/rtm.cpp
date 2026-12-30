#include "Oracle.hpp"

#include <Poseidon/Asset/Formats/RTM/RTMReader.hpp>
#include <Poseidon/IO/Streams/QStream.hpp>

#include <sstream>

using namespace Poseidon::Asset::Formats;

static void DumpAnimation(Oracle::Dump& out, const RTMAnimation& anim)
{
    out.Int("version", static_cast<int>(anim.version));
    const float step[] = {anim.stepX, anim.stepY, anim.stepZ};
    out.Floats("step", step, 3);
    out.Int("bones", anim.boneCount());
    for (const std::string& name : anim.boneNames)
    {
        out.Text("bone", name);
    }
    out.Int("phases", anim.phaseCount());
    // The count can be 100000 in a tiny damaged file; those phases are all empty.
    size_t empty = 0;
    for (const RTMPhase& phase : anim.phases)
    {
        const uint32_t none = 0;
        if (phase.transforms.empty() && memcmp(&phase.time, &none, 4) == 0)
        {
            empty++;
            continue;
        }
        out.Float("time", phase.time);
        out.Int("transforms", phase.transforms.size());
        for (const BoneTransform& transform : phase.transforms)
        {
            out.Floats("m", transform.m, 12);
        }
    }
    out.Int("empty", empty);
}

// What is read before a failure is compared too.
template <typename Stream>
static void Read(Stream& in, Oracle::Dump& out)
{
    RTMAnimation anim;
    const bool header = readRTMHeader(in, anim);
    out.Int("header", header);
    DumpAnimation(out, anim);
    if (header)
    {
        out.Int("read", readRTMPhases(in, anim));
        DumpAnimation(out, anim);
    }
}

ORACLE_OP(rtm)
{
    RTMAnimation anim;
    out.Int("memory", readRTMFromMemory(reinterpret_cast<const uint8_t*>(in.data.data()), in.data.size(), anim));
    std::istringstream standard(in.data, std::ios::binary);
    Read(standard, out);
    // The game reads from its own stream type, which leaves different values after a short read.
    Poseidon::QIStream engine(in.data.data(), static_cast<int>(in.data.size()));
    Read(engine, out);
    out.Int("rest", engine.rest());
}
