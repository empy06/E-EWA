#include <Poseidon/Foundation/PoseidonPCH.hpp>
#include <catch2/catch_test_macros.hpp>

#include <cstdint>
#include <vector>

#include <Poseidon/Core/IdString.hpp>
#include <Poseidon/Network/NetworkImpl.hpp>
#include <Poseidon/Network/NetworkMessages.hpp>
#include <Poseidon/Network/NetworkIndices.hpp>
#include <Poseidon/Network/NetworkMissionTransfer.hpp>

// Robustness regressions for the network message decoder. Each case drives the
// real DecodeMessage path with crafted wire bytes and asserts the decoder
// rejects malformed input cleanly instead of reading or allocating past the
// buffer. They lock the input validation in place so a later refactor can be
// proven not to reopen it.

namespace
{
// NCTSmallUnsigned varint, byte-compatible with NetworkMessageRaw::Put(int, ...).
void PutVarint(std::vector<uint8_t>& buf, uint32_t v)
{
    while (true)
    {
        uint8_t c = static_cast<uint8_t>(v & 0x7f);
        v >>= 7;
        if (v != 0)
        {
            buf.push_back(static_cast<uint8_t>(c | 0x80));
        }
        else
        {
            buf.push_back(c);
            break;
        }
    }
}

void PutBytes(std::vector<uint8_t>& buf, int n)
{
    for (int i = 0; i < n; i++)
    {
        buf.push_back(0);
    }
}

// Minimal concrete NetworkComponent that drives the real DecodeMessage with no
// dispatch, so a test can feed it raw bytes directly.
class DecodeHarness : public NetworkComponent
{
  public:
    DecodeHarness() : NetworkComponent(nullptr) {}

    NetworkMessageFormatBase* GetFormat(int type) override
    {
        if (type < 0 || type >= NMTN)
        {
            return nullptr;
        }
        return GMsgFormats[type];
    }
    void OnMessage(int from, NetworkMessage* msg, NetworkMessageType type) override {}
    void OnSimulate() override {}
    unsigned CleanUpMemory() override { return 0; }
    const char* GetDebugName() const override { return "decode-harness"; }
    bool DXSendMsg(int to, NetworkMessageRaw& rawMsg, DWORD& msgID, NetMsgFlags dwFlags) override { return false; }
    void EnqueueMsg(int to, NetworkMessage* msg, NetworkMessageType type) override {}
    void EnqueueMsgNonGuaranteed(int to, NetworkMessage* msg, NetworkMessageType type) override {}
    NetworkObject* GetObject(NetworkId& id) override { return nullptr; }

    void Decode(std::vector<uint8_t>& bytes)
    {
        NetworkMessageRaw raw(reinterpret_cast<char*>(bytes.data()), static_cast<int>(bytes.size()));
        DecodeMessage(2, raw);
    }
};

// One harness for the whole binary; InitMsgFormats() populates GMsgFormats once.
DecodeHarness& Harness()
{
    static const bool inited = []
    {
        InitMsgFormats();
        return true;
    }();
    (void)inited;
    static DecodeHarness h;
    return h;
}

// Exposes the protected Read so a test can drive its bounds check directly.
struct ProbeRaw : public NetworkMessageRaw
{
    ProbeRaw(char* buf, int size) : NetworkMessageRaw(buf, size) {}
    bool ProbeRead(void* dst, int size) { return Read(dst, size); }
};
} // namespace

TEST_CASE("decoder rejects a negative wire message type", "[network][decode]")
{
    // type decodes to -1 (0xFFFFFFFF varint), followed by a 4-byte time header.
    // GetFormat must return nullptr rather than index the format table with it.
    std::vector<uint8_t> msg;
    PutVarint(msg, 0xFFFFFFFFu); // (int)type == -1
    PutBytes(msg, 4);            // time
    Harness().Decode(msg);
    SUCCEED("negative wire type handled without an out-of-range table index");
}

TEST_CASE("decoder accepts a well-formed empty aggregate", "[network][decode]")
{
    // NMTMessages with a sub-message count of zero — the valid path through GetCount.
    std::vector<uint8_t> msg;
    PutVarint(msg, static_cast<uint32_t>(NMTMessages));
    PutBytes(msg, 4);  // time
    PutVarint(msg, 0); // sub-message count = 0
    Harness().Decode(msg);
    SUCCEED("empty aggregate decoded");
}

TEST_CASE("decoder stops on a truncated header", "[network][decode]")
{
    std::vector<uint8_t> empty;
    Harness().Decode(empty); // no type byte -> header Get fails -> early return
    SUCCEED("empty buffer handled");
}

TEST_CASE("NetworkMessageRaw::GetCount bounds an element count to the input", "[network][decode]")
{
    SECTION("negative count rejected")
    {
        std::vector<uint8_t> buf;
        PutVarint(buf, 0xFFFFFFFFu); // decodes to -1
        PutBytes(buf, 8);
        NetworkMessageRaw raw(reinterpret_cast<char*>(buf.data()), static_cast<int>(buf.size()));
        int count = 1234;
        REQUIRE_FALSE(raw.GetCount(count, NCTSmallUnsigned));
    }
    SECTION("count larger than the remaining bytes rejected")
    {
        std::vector<uint8_t> buf;
        PutVarint(buf, 1000); // claims 1000 elements...
        PutBytes(buf, 4);     // ...but only 4 bytes remain
        NetworkMessageRaw raw(reinterpret_cast<char*>(buf.data()), static_cast<int>(buf.size()));
        int count = 0;
        REQUIRE_FALSE(raw.GetCount(count, NCTSmallUnsigned));
    }
    SECTION("an in-range count is accepted")
    {
        std::vector<uint8_t> buf;
        PutVarint(buf, 3);
        PutBytes(buf, 8);
        NetworkMessageRaw raw(reinterpret_cast<char*>(buf.data()), static_cast<int>(buf.size()));
        int count = -1;
        REQUIRE(raw.GetCount(count, NCTSmallUnsigned));
        REQUIRE(count == 3);
    }
}

TEST_CASE("NetworkMessageRaw::Read bounds check is overflow-safe", "[network][decode]")
{
    char buf[4] = {1, 2, 3, 4};
    char dst[8] = {};

    SECTION("a size that overflows the position sum is rejected")
    {
        ProbeRaw raw(buf, sizeof(buf));
        char one;
        REQUIRE(raw.ProbeRead(&one, 1)); // advance _pos to 1
        REQUIRE_FALSE(raw.ProbeRead(dst, 0x7FFFFFFF));
    }
    SECTION("a negative size is rejected")
    {
        ProbeRaw raw(buf, sizeof(buf));
        REQUIRE_FALSE(raw.ProbeRead(dst, -1));
    }
    SECTION("a read past the end is rejected, a read to the end succeeds")
    {
        ProbeRaw raw(buf, sizeof(buf));
        REQUIRE_FALSE(raw.ProbeRead(dst, 5)); // one past the end
        REQUIRE(raw.ProbeRead(dst, 4));       // exactly to the end
    }
}

TEST_CASE("IdStringTable::GetString bounds the id before indexing", "[network][decode]")
{
    RStringB names[3] = {RStringB("alpha"), RStringB("bravo"), RStringB("charlie")};
    Poseidon::IdStringTable table(names, 3);

    // A valid id resolves to a real entry; out-of-range ids return an empty
    // string instead of indexing the name array past its bounds.
    REQUIRE(table.GetString(0).GetLength() > 0);
    REQUIRE(table.GetString(-1).GetLength() == 0);
    REQUIRE(table.GetString(3).GetLength() == 0);
    REQUIRE(table.GetString(0x7FFFFFFF).GetLength() == 0);
}

int IndicesMsgFormatGetIndex(const NetworkMessageIndices* ind);

namespace
{
// Sends formats to itself, as a server does to a client.
class FormatHarness : public DecodeHarness
{
  public:
    NetworkMessageFormatBase received;
    TMError result = TMGeneric;

    bool DXSendMsg(int to, NetworkMessageRaw& rawMsg, DWORD& msgID, NetMsgFlags dwFlags) override
    {
        const char* data = rawMsg.GetData();
        std::vector<uint8_t> bytes(data, data + rawMsg.GetSize() - sizeof(int)); // without the checksum
        Decode(bytes);
        return true;
    }
    void OnMessage(int from, NetworkMessage* msg, NetworkMessageType type) override
    {
        NetworkMessageContext ctx(msg, GetFormat(type), this, from, MSG_RECEIVE);
        received.Clear();
        result = received.TransferMsg(ctx);
    }
    void Send(NetworkMessageFormatBase& format)
    {
        Ref<NetworkMessage> msg = new NetworkMessage();
        NetworkMessageContext ctx(msg, GetFormat(NMTMsgFormat), this, 2, MSG_SEND);
        int index = 0;
        ctx.IdxTransfer(IndicesMsgFormatGetIndex(ctx.GetIndices()), index);
        REQUIRE(format.TransferMsg(ctx) == TMOK);
        result = TMGeneric;
        SendMsgRemote(2, msg, NMTMsgFormat, NMFGuaranteed | NMFStatsAlreadyDone);
    }
};
} // namespace

TEST_CASE("message formats arrive as they were sent and fit", "[network][decode]")
{
    Harness();
    FormatHarness h;
    for (int type = NMTFirstVariant; type < NMTN; type++)
    {
        INFO(NetworkMessageTypeNames[type]);
        h.Send(*GMsgFormats[type]);
        REQUIRE(h.result == TMOK);
        REQUIRE(h.received.NItems() > 0);
        REQUIRE(h.received.NItems() == GMsgFormats[type]->NItems());
        CHECK(h.received.IsCompatibleWith(*GMsgFormats[type]));
    }
}

TEST_CASE("a message format with other types does not fit", "[network][decode]")
{
    Harness();
    NetworkMessageFormat known;
    known.Add("number", NDTInteger, NCTNone, DEFVALUE(int, 0), "");
    known.Add("part", NDTObject, NCTNone, DEFVALUE_MSG(NMTMagazine), "");

    NetworkMessageFormat other;
    SECTION("fewer items, and a new simple one")
    {
        other.Add("part", NDTObject, NCTNone, DEFVALUE_MSG(NMTMagazine), "");
        other.Add("new", NDTString, NCTNone, DEFVALUE(RString, ""), "");
        known.Init(GMsgFormats[NMTMsgFormat]->GetIndices()->Clone());
        CHECK(other.IsCompatibleWith(known));
    }
    SECTION("another type")
    {
        other.Add("number", NDTString, NCTNone, DEFVALUE(RString, ""), "");
        known.Init(GMsgFormats[NMTMsgFormat]->GetIndices()->Clone());
        CHECK_FALSE(other.IsCompatibleWith(known));
    }
    SECTION("another object")
    {
        other.Add("part", NDTObject, NCTNone, DEFVALUE_MSG(NMTWaypoint), "");
        known.Init(GMsgFormats[NMTMsgFormat]->GetIndices()->Clone());
        CHECK_FALSE(other.IsCompatibleWith(known));
    }
    SECTION("a new object")
    {
        other.Add("new", NDTObject, NCTNone, DEFVALUE_MSG(NMTMagazine), "");
        known.Init(GMsgFormats[NMTMsgFormat]->GetIndices()->Clone());
        CHECK_FALSE(other.IsCompatibleWith(known));
    }
    SECTION("no default value")
    {
        other.Add("number", NDTInteger, NCTNone, ND_NULL, "");
        known.Init(GMsgFormats[NMTMsgFormat]->GetIndices()->Clone());
        CHECK_FALSE(other.IsCompatibleWith(known));
    }
}

TEST_CASE("strings that do not end are found missing at once", "[network][decode]")
{
    std::vector<char> bytes = {'a', 'b', 0, 'c', 'd'};
    NetworkMessageRaw raw(bytes.data(), static_cast<int>(bytes.size()));
    RString value;
    REQUIRE(raw.Get(value, NCTNone));
    CHECK(value == RString("ab"));
    CHECK_FALSE(raw.Get(value, NCTNone));
    CHECK(raw.GetPos() == 3);

    // Without the end found once, each of these reads would search the rest of the buffer again.
    std::vector<char> noEnd(200000, 'x');
    NetworkMessageRaw rest(noEnd.data(), static_cast<int>(noEnd.size()));
    int failed = 0;
    char c = 0;
    while (rest.GetRemaining() > 0)
    {
        if (!rest.Get(value, NCTNone))
            failed++;
        REQUIRE(rest.Get(c, NCTNone));
    }
    CHECK(failed == 200000);
    CHECK(c == 'x');
}

TEST_CASE("command strings end inside the command", "[network][decode]")
{
    SimpleStream stream;
    stream.Write("ab", 2);
    stream.WriteString("cd");
    stream.Write("ef", 2);
    SimpleStream reader;
    static_cast<AutoArray<char>&>(reader) = stream;
    char skipped[2];
    REQUIRE(reader.Read(skipped, 2));
    REQUIRE(reader.ReadString() == RString("cd"));
    REQUIRE(reader.GetPos() == 5);
    // "ef" has no end in the command
    REQUIRE(reader.ReadString() == RString(""));
    REQUIRE(reader.GetPos() == 5);
    REQUIRE(reader.Read(skipped, 2));
    REQUIRE(reader.ReadString() == RString(""));
}

TEST_CASE("segments seen again are counted for transfers of a size that can be received", "[network][decode]")
{
    AutoArray<bool> seen;
    REQUIRE(Poseidon::MarkNetworkMissionBulkSegmentSeen(seen, 1024 * 1024, 3));
    REQUIRE(seen.Size() == 1024 * 1024);
    REQUIRE_FALSE(Poseidon::MarkNetworkMissionBulkSegmentSeen(seen, 1024 * 1024 + 1, 3));
    REQUIRE_FALSE(Poseidon::MarkNetworkMissionBulkSegmentSeen(seen, 0x7fffffff, 3));
    REQUIRE(seen.Size() == 1024 * 1024);
}

namespace
{
class FileReceiver : public NetworkComponent
{
  public:
    FileReceiver() : NetworkComponent(nullptr) {}

    using NetworkComponent::DropUnfinishedFiles;
    using NetworkComponent::IsReceivingFile;
    using NetworkComponent::ReceiveFileSegment;
    using NetworkComponent::UnfinishedFileBytes;

    bool DXSendMsg(int, NetworkMessageRaw&, DWORD&, NetMsgFlags) override { return false; }
    void OnSimulate() override {}
    void OnMessage(int, NetworkMessage*, NetworkMessageType) override {}
    unsigned CleanUpMemory() override { return 0; }
    const char* GetDebugName() const override { return "test"; }
    NetworkMessageFormatBase* GetFormat(int) override { return nullptr; }
    NetworkObject* GetObject(NetworkId&) override { return nullptr; }

  protected:
    void EnqueueMsg(int, NetworkMessage*, NetworkMessageType) override {}
    void EnqueueMsgNonGuaranteed(int, NetworkMessage*, NetworkMessageType) override {}
};

TransferFileMessage FirstByteOf(const char* path, int size)
{
    TransferFileMessage msg;
    msg.path = path;
    msg.totSize = size;
    msg.totSegments = 2;
    msg.curSegment = 0;
    msg.offset = 0;
    msg.data.Resize(1);
    msg.data[0] = 1;
    return msg;
}
} // namespace

TEST_CASE("files that do not arrive whole take a bounded amount of memory", "[network][decode]")
{
    FileReceiver receiver;
    const int big = 200 * 1024 * 1024;
    TransferFileMessage first = FirstByteOf("unfinished/a.bin", big);
    REQUIRE(receiver.ReceiveFileSegment(first) == 0);
    TransferFileMessage second = FirstByteOf("unfinished/b.bin", big);
    REQUIRE(receiver.ReceiveFileSegment(second) == -1);
    REQUIRE(receiver.UnfinishedFileBytes(RString()) == big);
    REQUIRE(receiver.IsReceivingFile(RString("unfinished/a.bin")));
    REQUIRE_FALSE(receiver.IsReceivingFile(RString("unfinished/b.bin")));

    TransferFileMessage other = FirstByteOf("other/c.bin", 1000);
    REQUIRE(receiver.ReceiveFileSegment(other) == 0);
    REQUIRE(receiver.UnfinishedFileBytes(RString("UNFINISHED/")) == big);
    receiver.DropUnfinishedFiles(RString("unfinished/"));
    REQUIRE(receiver.UnfinishedFileBytes(RString()) == 1000);
    REQUIRE(receiver.ReceiveFileSegment(second) == 0);
}

TEST_CASE("a raw mission packet has the path it says it has", "[network][decode]")
{
    Poseidon::NetworkMissionBulkRawHeader header{};
    header.kind = static_cast<int>(Poseidon::NetworkMissionBulkRawKind::Data);
    header.totalSegments = 1;
    std::vector<char> payload(sizeof(header) + 4, 'x');
    Poseidon::NetworkMissionBulkRawPacket packet;
    for (const int pathSize : {0x7ffffff0, 0x7fffffff, 5})
    {
        header.transferPathSize = pathSize;
        memcpy(payload.data(), &header, sizeof(header));
        REQUIRE_FALSE(
            Poseidon::DecodeNetworkMissionBulkRawPayload(payload.data(), static_cast<int>(payload.size()), packet));
    }
    header.transferPathSize = 4;
    header.totalSize = 0;
    memcpy(payload.data(), &header, sizeof(header));
    Poseidon::DecodeNetworkMissionBulkRawPayload(payload.data(), static_cast<int>(payload.size()), packet);
    REQUIRE(packet.transferPath == RString("xxxx"));
}
