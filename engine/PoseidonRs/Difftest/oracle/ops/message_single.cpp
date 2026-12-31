#include "message.hpp"

#include <Poseidon/Foundation/Algorithms/Crc.hpp>
#include <Poseidon/Network/WireBounds.hpp>

// Single values, names, rotations, checksums, and the checks of numbers from others.

namespace Oracle
{
namespace
{
template <class Type>
void PutAndGet(Script& script, Type value, Type before, std::string (*describe)(const Type&), Dump& out)
{
    const auto compression = static_cast<NetworkCompressionType>(script.Below(14));
    NetworkMessageRaw raw;
    raw.Put(value, compression);
    std::string bytes(raw.GetData(), raw.GetSize());
    out.Text("bytes", Hex(bytes.data(), bytes.size()));
    script.Damage(bytes);
    if (script.Below(3) == 0)
        bytes.resize(script.Bits() % (bytes.size() + 1));
    const auto other = script.Below(4) == 0 ? static_cast<NetworkCompressionType>(script.Below(14)) : compression;
    NetworkMessageRaw read(bytes.data(), static_cast<int>(bytes.size()));
    // Twice, to see also a start in the middle.
    for (int i = 0; i < 2; i++)
    {
        Type got = before;
        out.Int("got", read.Get(got, other));
        out.Text("value", describe(got));
        out.Int("pos", read.GetPos());
    }
    Errors::Get().Note(out);
}

template <class Type>
std::string Number(const Type& value)
{
    return std::to_string(int(value));
}
} // namespace

ORACLE_OP(message_single)
{
    Errors::Get().lines.clear();
    Script script(in.data);
    while (!script.Done())
    {
        const int kind = script.Below(9);
        out.Int("kind", kind);
        switch (kind)
        {
            case 0:
                PutAndGet<bool>(script, script.Below(2) != 0, true, Number, out);
                break;
            case 1:
                PutAndGet<char>(script, static_cast<char>(script.Byte()), 'x', Number, out);
                break;
            case 2:
                PutAndGet<int>(script, script.Int(), 1234, Number, out);
                break;
            case 3:
                PutAndGet<float>(
                    script, script.Float(), 3.5f, [](const float& value) { return Hex(value); }, out);
                break;
            case 4:
                PutAndGet<RString>(
                    script, RString(script.Text().c_str()), RString("before"),
                    [](const RString& value) { return Hex(value, value.GetLength()); }, out);
                break;
            case 5:
                PutAndGet<Time>(
                    script, Time(script.Int()), Time(99),
                    [](const Time& value) { return std::to_string(value.toInt()); }, out);
                break;
            case 6:
                PutAndGet<Vector3>(
                    script, script.Vector(), Vector3(1, 2, 3), [](const Vector3& value) { return Hex(value); }, out);
                break;
            case 7:
                PutAndGet<Matrix3>(
                    script, script.Matrix(), M3Identity, [](const Matrix3& value) { return Hex(value); }, out);
                break;
            case 8:
                PutAndGet<NetworkId>(
                    script, script.Id(), NetworkId(7, 8), [](const NetworkId& value)
                    { return std::to_string(value.creator) + ":" + std::to_string(value.id); }, out);
                break;
        }
    }
}

// Every number of a name, and the name as bytes again.
ORACLE_OP(message_names)
{
    Errors::Get().lines.clear();
    for (NetworkCompressionType table : {NCTStringGeneric, NCTStringMove})
    {
        for (int id = 1; id < 130; id++)
        {
            NetworkMessageRaw raw;
            raw.Put(id, NCTSmallUnsigned);
            std::string bytes(raw.GetData(), raw.GetSize());
            NetworkMessageRaw read(bytes.data(), static_cast<int>(bytes.size()));
            RString name;
            out.Int("got", read.Get(name, table));
            out.Text("name", static_cast<const char*>(name));
            NetworkMessageRaw again;
            again.Put(name, table);
            out.Text("bytes", Hex(again.GetData(), again.GetSize()));
        }
    }
}

ORACLE_OP(message_rotation)
{
    Errors::Get().lines.clear();
    Script script(in.data);
    while (!script.Done())
    {
        EncodedMatrix3 rotation;
        rotation.Encode(script.Matrix());
        const auto describe = [&]
        {
            out.Text("rotation", Hex(reinterpret_cast<const char*>(&rotation), sizeof(rotation)));
            Matrix3 matrix;
            rotation.Decode(matrix);
            out.Text("matrix", Hex(matrix));
            Matrix4 frame = MIdentity;
            frame.SetPosition(Vector3(4, 5, 6));
            rotation.Decode(frame);
            out.Text("frame", Hex(frame.Orientation()) + " " + Hex(frame.Position()));
            out.Text("up", Hex(rotation.DirectionUp()));
            out.Text("direction", Hex(rotation.Direction()));
        };
        describe();
        // Whatever a packet can hold.
        std::string bytes(reinterpret_cast<const char*>(&rotation), sizeof(rotation));
        script.Damage(bytes);
        memcpy(&rotation, bytes.data(), sizeof(rotation));
        describe();
        Errors::Get().Note(out);
    }
}

ORACLE_OP(message_crc)
{
    Poseidon::Foundation::CRCCalculator calculator;
    for (size_t size = 0; size <= std::min<size_t>(in.data.size(), 40); size++)
        out.Int("crc", static_cast<uint32_t>(calculator.CRC(in.data.data(), static_cast<int>(size))));
    out.Int("crc", static_cast<uint32_t>(calculator.CRC(in.data.data(), static_cast<int>(in.data.size()))));
}

ORACLE_OP(message_bounds)
{
    using namespace WireBounds;
    Script script(in.data);
    while (!script.Done())
    {
        int n[5];
        for (int& number : n)
            number = script.Int();
        const bool valid = ValidCount(n[0], n[1]);
        out.Int("same", valid == ValidLength(n[0], n[1]) && valid == DecodeCountFits(n[0], n[1]));
        out.Int("valid", valid);
        out.Int("product", MulFitsInt(n[0], n[1]));
        out.Int("range", RangeInBounds(n[0], n[1], n[2]));
        // A header has no negative size.
        out.Int("elements", TrailingElementCount(n[0], n[1] & INT_MAX, n[2]));
        out.Int("serial", SerialWithinSpan(n[0], n[1], n[2], n[3]));
        out.Int("segment", SegmentInBounds(n[0], n[1], n[2], n[3], n[4]));
        const std::string text = script.Text();
        const int length = script.Byte() % 16;
        out.Int("identifier", ValidIdentifier(text.c_str(), length));
        out.Int("long", ValidIdentifier(text.c_str(), 1000));
    }
}
} // namespace Oracle
