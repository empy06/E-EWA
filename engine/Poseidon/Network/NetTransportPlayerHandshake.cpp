#include <Poseidon/Network/NetTransportPlayerHandshake.hpp>
#include <string.h>
#if POSEIDON_USE_RUST
#include <PoseidonRs/NetWorld.h>
#endif

namespace Poseidon
{

AckPlayerPacket BuildAckPlayerPacket(ConnectResult result, int32 playerNo)
{
#if POSEIDON_USE_RUST
    static_assert(sizeof(AckPlayerPacket) == 12, "AckPlayerPacket layout mismatch");
    AckPlayerPacket packet{};
    poseidon_net_world_build_ack_player_packet(static_cast<int32_t>(result), playerNo,
                                               reinterpret_cast<uint8_t*>(&packet));
    return packet;
#else
    AckPlayerPacket packet{};
    packet.magic = MAGIC_ACK_PLAYER;
    packet.result = result;
    packet.playerNo = playerNo;
    return packet;
#endif
}

ReconnectPlayerPacket BuildReconnectPlayerPacket(int32 playerNo)
{
#if POSEIDON_USE_RUST
    static_assert(sizeof(ReconnectPlayerPacket) == 8, "ReconnectPlayerPacket layout mismatch");
    ReconnectPlayerPacket packet{};
    poseidon_net_world_build_reconnect_player_packet(playerNo, reinterpret_cast<uint8_t*>(&packet));
    return packet;
#else
    ReconnectPlayerPacket packet{};
    packet.magic = MAGIC_RECONNECT_PLAYER;
    packet.playerNo = playerNo;
    return packet;
#endif
}

CreatePlayerPacket BuildCreatePlayerPacket(int32 magicApplication, const char* playerName, const char* password,
                                           const MPVersionInfo& versionInfo, bool botClient, int32 uniqueId)
{
#if POSEIDON_USE_RUST
    static_assert(sizeof(CreatePlayerPacket) == 206, "CreatePlayerPacket layout mismatch");
    CreatePlayerPacket packet{};
    poseidon_net_world_build_create_player_packet(
        magicApplication, playerName, password, versionInfo.mod, versionInfo.versionTag, versionInfo.versionActual,
        versionInfo.versionRequired, botClient, uniqueId, reinterpret_cast<uint8_t*>(&packet));
    return packet;
#else
    CreatePlayerPacket packet{};
    packet.magic = MAGIC_CREATE_PLAYER;
    packet.magicApplication = magicApplication;
    strncpy(packet.name, playerName != nullptr ? playerName : "", LEN_PLAYER_NAME);
    packet.name[LEN_PLAYER_NAME - 1] = 0;
    strncpy(packet.password, password != nullptr ? password : "", LEN_PASSWORD_NAME);
    packet.password[LEN_PASSWORD_NAME - 1] = 0;
    strncpy(packet.mod, versionInfo.mod, MOD_LENGTH);
    packet.mod[MOD_LENGTH - 1] = 0;
    strncpy(packet.versionTag, versionInfo.versionTag, VERSION_TAG_LENGTH);
    packet.versionTag[VERSION_TAG_LENGTH - 1] = 0;
    packet.actualVersion = versionInfo.versionActual;
    packet.requiredVersion = versionInfo.versionRequired;
    packet.botClient = botClient ? 1 : 0;
    packet.uniqueID = uniqueId;
    return packet;
#endif
}

} // namespace Poseidon
