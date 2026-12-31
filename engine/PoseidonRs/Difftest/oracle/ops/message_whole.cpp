#include "message.hpp"

#include <Poseidon/Core/Global.hpp>

// Whole messages: random values as bytes, their size, damaged bytes as values, and the difference
// of two states. Also packets of several.

namespace Oracle
{
namespace
{
class Component : public NetworkComponent
{
  public:
    Component() : NetworkComponent(nullptr) {}

    NetworkMessageFormatBase* GetFormat(int type) override
    {
        return type < 0 || type >= NMTN ? nullptr : GMsgFormats[type];
    }
    void OnMessage(int, NetworkMessage* message, NetworkMessageType type) override;
    void OnSimulate() override {}
    unsigned CleanUpMemory() override { return 0; }
    const char* GetDebugName() const override { return "oracle"; }
    bool DXSendMsg(int, NetworkMessageRaw& raw, DWORD&, NetMsgFlags) override
    {
        packet.assign(raw.GetData(), raw.GetSize());
        sent = Hex(raw.GetData(), raw.GetSize());
        return true;
    }
    void EnqueueMsg(int, NetworkMessage*, NetworkMessageType) override {}
    void EnqueueMsgNonGuaranteed(int, NetworkMessage*, NetworkMessageType) override {}
    NetworkObject* GetObject(NetworkId&) override { return nullptr; }

    std::string packet, sent; // the same as bytes and in hexadecimal
    std::vector<std::string> received;

    using NetworkComponent::CalculateMessageSize;
    using NetworkComponent::CalculateMsgSize;
    using NetworkComponent::DecodeMessage;
    using NetworkComponent::DecodeMsg;
    using NetworkComponent::EncodeMsg;
    using NetworkComponent::SendMsgQueue;
    using NetworkComponent::SendMsgRemote;
};

struct Manager : NetworkManager
{
    static constexpr auto Server = &Manager::_server;
};

Component& GetComponent()
{
    static Component& component = []() -> Component&
    {
        InitMsgFormats();
        Component* made = new Component;
        // CalculateError of magazines asks the server for the format, and nothing else.
        GNetworkManager.*Manager::Server = reinterpret_cast<NetworkServer*>(made);
        return *made;
    }();
    return component;
}

template <class Type>
Type& Get(const RefNetworkData& value)
{
    return static_cast<const RefNetworkDataTyped<Type>&>(value).GetVal();
}

int NestedType(const NetworkMessageFormatItem& item)
{
    return Get<int>(item.defValue);
}

NetworkMessage MakeMessage(Script& script, int type);

template <class Type>
RefNetworkData MakeArray(Script& script, Type (Script::*make)())
{
    RefNetworkDataTyped<AutoArray<Type>> value;
    for (int i = script.Below(5); i > 0; i--)
        value.GetVal().Add((script.*make)());
    return value;
}

RefNetworkData MakeValue(Script& script, const NetworkMessageFormatItem& item)
{
    switch (item.type)
    {
        case NDTBool:
            return RefNetworkDataTyped<bool>(script.Below(2) != 0);
        case NDTInteger:
            return RefNetworkDataTyped<int>(script.Int());
        case NDTFloat:
            return RefNetworkDataTyped<float>(script.Float());
        case NDTString:
            return RefNetworkDataTyped<RString>(RString(script.Text().c_str()));
        case NDTRawData:
        {
            RefNetworkDataTyped<AutoArray<char>> value;
            for (char byte : script.Bytes())
                value.GetVal().Add(byte);
            return value;
        }
        case NDTTime:
            return RefNetworkDataTyped<Time>(Time(script.Int()));
        case NDTVector:
            return RefNetworkDataTyped<Vector3>(script.Vector());
        case NDTMatrix:
            return RefNetworkDataTyped<Matrix3>(script.Matrix());
        case NDTIntArray:
            return MakeArray<int>(script, &Script::Int);
        case NDTFloatArray:
            return MakeArray<float>(script, &Script::Float);
        case NDTStringArray:
        {
            RefNetworkDataTyped<AutoArray<RString>> value;
            for (int i = script.Below(5); i > 0; i--)
                value.GetVal().Add(RString(script.Text().c_str()));
            return value;
        }
        case NDTSentence:
        {
            RefNetworkDataTyped<RadioSentence> value;
            for (int i = script.Below(5); i > 0; i--)
            {
                const std::string text = script.Text();
                value.GetVal().Add(RString(text.c_str()), script.Float());
            }
            return value;
        }
        case NDTObject:
            return RefNetworkDataTyped<NetworkMessage>(MakeMessage(script, NestedType(item)));
        case NDTObjectArray:
        {
            RefNetworkDataTyped<AutoArray<NetworkMessage>> value;
            for (int i = script.Below(4); i > 0; i--)
                value.GetVal().Add(MakeMessage(script, NestedType(item)));
            return value;
        }
        case NDTRef:
            return RefNetworkDataTyped<NetworkId>(script.Id());
        case NDTRefArray:
            return MakeArray<NetworkId>(script, &Script::Id);
        case NDTData:
        {
            NetworkMessageFormatItem data;
            data.type = static_cast<NetworkDataType>(script.Below(NDTData));
            data.compression = static_cast<NetworkCompressionType>(script.Below(3));
            RefNetworkDataWithFormat value(data.type, data.compression, ND_NULL);
            if (data.type == NDTObject || data.type == NDTObjectArray)
                data.type = NDTInteger;
            value->format.defValue = MakeValue(script, data);
            return value;
        }
    }
    return ND_NULL;
}

NetworkMessage MakeMessage(Script& script, int type)
{
    NetworkMessage message;
    const NetworkMessageFormat& format = *GMsgFormats[type];
    message.values.Resize(format.NItems());
    for (int i = 0; i < format.NItems(); i++)
        message.values[i] = MakeValue(script, format.GetItem(i));
    return message;
}

std::string Describe(const NetworkMessage& message, int type);

std::string Describe(const NetworkId& id)
{
    return std::to_string(id.creator) + ":" + std::to_string(id.id);
}
std::string Describe(int value)
{
    return std::to_string(value);
}
std::string Describe(float value)
{
    return Hex(value);
}
std::string Describe(const RString& value)
{
    return "s" + Hex(value, value.GetLength());
}
std::string Describe(const RadioWord& value)
{
    return Describe(value.id) + " " + Describe(value.pauseAfter);
}

template <class Array>
std::string DescribeArray(const Array& array)
{
    std::string text = "[";
    for (int i = 0; i < array.Size(); i++)
        text += Describe(array[i]) + " ";
    return text + "]";
}

std::string Describe(const RefNetworkData& value, const NetworkMessageFormatItem& item)
{
    switch (item.type)
    {
        case NDTBool:
            return Describe(int(Get<bool>(value)));
        case NDTInteger:
            return Describe(Get<int>(value));
        case NDTFloat:
            return Describe(Get<float>(value));
        case NDTString:
            return Describe(Get<RString>(value));
        case NDTRawData:
        {
            const AutoArray<char>& bytes = Get<AutoArray<char>>(value);
            return "r" + Hex(bytes.Data(), bytes.Size());
        }
        case NDTTime:
            return Describe(Get<Time>(value).toInt());
        case NDTVector:
            return Hex(Get<Vector3>(value));
        case NDTMatrix:
            return Hex(Get<Matrix3>(value));
        case NDTIntArray:
            return DescribeArray(Get<AutoArray<int>>(value));
        case NDTFloatArray:
            return DescribeArray(Get<AutoArray<float>>(value));
        case NDTStringArray:
            return DescribeArray(Get<AutoArray<RString>>(value));
        case NDTSentence:
            return DescribeArray(Get<RadioSentence>(value));
        case NDTObject:
            return Describe(Get<NetworkMessage>(value), NestedType(item));
        case NDTObjectArray:
        {
            const AutoArray<NetworkMessage>& array = Get<AutoArray<NetworkMessage>>(value);
            std::string text = "[";
            for (int i = 0; i < array.Size(); i++)
                text += Describe(array[i], NestedType(item)) + " ";
            return text + "]";
        }
        case NDTRef:
            return Describe(Get<NetworkId>(value));
        case NDTRefArray:
            return DescribeArray(Get<AutoArray<NetworkId>>(value));
        case NDTData:
        {
            if (value.IsNull())
                return "-";
            const NetworkMessageFormatItem& data = static_cast<const RefNetworkDataWithFormat&>(value)->format;
            NetworkMessageFormatItem as = data;
            if (data.type == NDTObject || data.type == NDTObjectArray)
                as.type = NDTInteger;
            return "d" + Describe(int(data.type)) + "," + Describe(int(data.compression)) + ":" +
                   Describe(data.defValue, as);
        }
    }
    return "?";
}

std::string Describe(const NetworkMessage& message, int type)
{
    std::string text = "{";
    for (int i = 0; i < message.values.Size(); i++)
        text += Describe(message.values[i], GMsgFormats[type]->GetItem(i)) + " ";
    return text + "}";
}

void Component::OnMessage(int, NetworkMessage* message, NetworkMessageType type)
{
    received.push_back(std::to_string(type) + "@" + Describe(message->time.toInt()) + Describe(*message, type));
}

void ReadPacket(std::string bytes, Dump& out)
{
    NetworkMessageRaw raw(bytes.data(), static_cast<int>(bytes.size()));
    Component& component = GetComponent();
    component.received.clear();
    component.DecodeMessage(1, raw);
    for (const std::string& message : component.received)
        out.Text("message", message);
    out.Int("pos", raw.GetPos());
    Errors::Get().Note(out);
}

void Read(std::string bytes, int type, Dump& out)
{
    NetworkMessageRaw raw(bytes.data(), static_cast<int>(bytes.size()));
    NetworkMessage message;
    message.time = Time(77);
    GetComponent().DecodeMsg(&message, raw, GMsgFormats[type]);
    out.Text("read", Describe(message, type));
    out.Int("pos", raw.GetPos());
    Errors::Get().Note(out);
}

// Not a measure for arrays of messages that are not magazines.
NetworkMessageErrorType MakeMeasure(Script& script, const NetworkMessageFormatItem& item)
{
    const int measure = 1 + script.Below(9);
    const bool magazines = item.type == NDTObjectArray && NestedType(item) == NMTMagazine;
    return static_cast<NetworkMessageErrorType>(measure == ET_MAGAZINES && !magazines ? ET_DER_DIF : measure);
}

// The Rust side only counts the errors of a comparison.
void NoteSorted(Dump& out)
{
    std::sort(Errors::Get().lines.begin(), Errors::Get().lines.end());
    Errors::Get().Note(out);
}

void Steps(Script& script, int types, int most, Dump& out)
{
    Component& component = GetComponent();
    Errors::Get().lines.clear();
    for (; most > 0 && !script.Done(); most--)
    {
        const int type = script.Byte() % types;
        NetworkMessageFormat* format = GMsgFormats[type];
        const size_t start = script.Pos();
        NetworkMessage a = MakeMessage(script, type);
        Script changed = script.Changed(start);
        NetworkMessage b = MakeMessage(changed, type);
        a.time = Time(5);

        out.Int("type", type);
        NetworkMessageRaw raw;
        component.EncodeMsg(raw, &a, format);
        std::string bytes(raw.GetData(), raw.GetSize());
        out.Text("bytes", Hex(bytes.data(), bytes.size()));
        Errors::Get().Note(out);
        out.Int("size", component.CalculateMsgSize(&a, format));
        Errors::Get().Note(out);
        out.Int("message size", component.CalculateMessageSize(&a, static_cast<NetworkMessageType>(type)));
        Errors::Get().lines.clear();

        // As a packet, alone and together with the other state.
        NetworkMessageQueue queue;
        for (const NetworkMessage& message : {a, b})
        {
            NetworkMessageQueueItem& item = queue[queue.Add()];
            item.type = static_cast<NetworkMessageType>(type);
            item.msg = new NetworkMessage(message);
        }
        Glob.time = Time(9);
        component.SendMsgRemote(1, queue[0].msg, queue[0].type, NMFNone);
        out.Text("packet", component.sent);
        out.Int("packet size", queue[0].msg->size);
        component.SendMsgQueue(1, queue, 0, 2, NMFNone);
        out.Text("packets", component.sent);
        Errors::Get().lines.clear();

        Read(bytes, type, out);
        script.Damage(bytes);
        if (script.Below(3) == 0)
            bytes.resize(script.Bits() % (bytes.size() + 1));
        Read(bytes, type, out);

        const float time = script.Byte() / 32.0f;
        for (int i = 0; i < format->NItems(); i++)
        {
            NetworkMessageFormatItem& item = format->GetItem(i);
            const NetworkMessageErrorType own = format->GetErrorInfo(i).type;
            if (own != ET_NONE)
                out.Float("error", Plain(a.values[i].CalculateError(own, b.values[i], item, time)));
            const NetworkMessageErrorType other = MakeMeasure(script, item);
            out.Float("other", Plain(a.values[i].CalculateError(other, b.values[i], item, time)));
            NoteSorted(out);
        }
        NetworkMessageFormatItem all;
        all.type = NDTObject;
        all.defValue = RefNetworkDataTyped<int>(type);
        const RefNetworkData stateA = RefNetworkDataTyped<NetworkMessage>(a);
        const RefNetworkData stateB = RefNetworkDataTyped<NetworkMessage>(b);
        out.Float("difference", Plain(stateA.CalculateError(ET_NONE, stateB, all, time)));
        NoteSorted(out);
    }
}
} // namespace

// The formats of the game, which the Rust side has in message_formats.txt.
ORACLE_OP(message_formats)
{
    GetComponent();
    for (int type = 0; type < NMTN; type++)
    {
        const NetworkMessageFormat& format = *GMsgFormats[type];
        std::string text;
        for (int i = 0; i < format.NItems(); i++)
        {
            const NetworkMessageFormatItem& item = format.GetItem(i);
            const bool nested = item.type == NDTObject || item.type == NDTObjectArray;
            const NetworkMessageErrorInfo& error = format.GetErrorInfo(i);
            text += std::to_string(item.type) + "," + std::to_string(item.compression) + "," +
                    std::to_string(nested ? NestedType(item) : 0) + "," + std::to_string(error.type) + "," +
                    Hex(error.type == ET_NONE ? 0 : error.coef) + " ";
        }
        out.Text("format", text);
    }
}

ORACLE_OP(message_game)
{
    Script script(in.data);
    Steps(script, NMTN, INT_MAX, out);
}

// Formats that the script makes up take the place of the first ones, and change after some messages.
ORACLE_OP(message_any)
{
    GetComponent();
    Script script(in.data);
    constexpr int types = 4;
    static NetworkMessageFormat formats[types];
    while (!script.Done())
    {
        for (int type = 0; type < types; type++)
        {
            NetworkMessageFormat* format = &formats[type];
            format->Clear();
            for (int i = script.Below(12); i > 0; i--)
            {
                NetworkMessageFormatItem item;
                item.type = static_cast<NetworkDataType>(script.Below(NDTData + 1));
                if (type == types - 1 && (item.type == NDTObject || item.type == NDTObjectArray))
                    item.type = NDTInteger;
                const int compression = script.Below(32);
                item.compression =
                    static_cast<NetworkCompressionType>(compression < 14 ? compression : compression % 3);
                item.defValue =
                    RefNetworkDataTyped<int>(type < types - 1 ? type + 1 + script.Below(types - 1 - type) : 0);
                const NetworkMessageErrorType measure = script.Below(4) == 0 ? ET_NONE : MakeMeasure(script, item);
                const float coef = (1 + script.Byte()) / 16.0f;
                format->Add("item", item.type, item.compression, item.defValue, "", measure, coef);
            }
            GMsgFormats[type] = format;
        }
        Steps(script, types, 3, out);
    }
}

// Packets of several messages, some of whose strings may not end.
ORACLE_OP(message_packet)
{
    Component& component = GetComponent();
    Errors::Get().lines.clear();
    Script script(in.data);
    while (!script.Done())
    {
        NetworkMessageQueue queue;
        for (int i = 2 + script.Below(6); i > 0; i--)
        {
            NetworkMessageQueueItem& item = queue[queue.Add()];
            const int type = script.Byte() % NMTN;
            item.type = static_cast<NetworkMessageType>(type);
            item.msg = new NetworkMessage(MakeMessage(script, type));
        }
        Glob.time = Time(script.Int());
        component.SendMsgQueue(1, queue, 0, queue.Size(), NMFNone);
        Errors::Get().lines.clear();
        std::string bytes = component.packet;
        ReadPacket(bytes, out);

        const size_t end = script.Bits() % (bytes.size() + 1);
        std::replace(bytes.begin() + end, bytes.end(), '\0', '\1');
        ReadPacket(bytes, out);
        script.Damage(bytes);
        ReadPacket(bytes, out);
    }
}

// Bytes that are no message at all.
ORACLE_OP(message_bytes)
{
    GetComponent();
    Errors::Get().lines.clear();
    Script script(in.data);
    while (!script.Done())
    {
        const int type = script.Byte() % NMTN;
        std::string bytes;
        for (int i = script.Byte(); i > 0; i--)
        {
            // Counts and lengths are often small.
            const int byte = script.Byte();
            bytes += static_cast<char>(byte < 128 ? byte % 8 : byte);
        }
        out.Int("type", type);
        Read(bytes, type, out);
    }
}
} // namespace Oracle
