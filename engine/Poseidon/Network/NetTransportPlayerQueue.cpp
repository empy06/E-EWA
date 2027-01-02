#include <Poseidon/Network/NetTransportPlayerQueue.hpp>
#include <string.h>
#if POSEIDON_USE_RUST
#include <PoseidonRs/NetWorld.h>
#endif

namespace Poseidon
{

CreatePlayerInfo BuildNetTransportCreatePlayerInfo(int player, const CreatePlayerPacket& request)
{
#if POSEIDON_USE_RUST
    static_assert(sizeof(CreatePlayerPacket) == 206, "CreatePlayerPacket layout mismatch");
    static_assert(sizeof(CreatePlayerInfo::name) == 56, "CreatePlayerInfo::name size mismatch");
    static_assert(sizeof(CreatePlayerInfo::mod) == 80, "CreatePlayerInfo::mod size mismatch");
    static_assert(sizeof(CreatePlayerInfo::versionTag) == 24, "CreatePlayerInfo::versionTag size mismatch");
    CreatePlayerInfo info{};
    int32_t outPlayer = 0;
    poseidon_net_world_build_create_player_info(player, reinterpret_cast<const uint8_t*>(&request), &outPlayer,
                                                &info.botClient, info.name, info.mod, info.versionTag);
    info.player = outPlayer;
    return info;
#else
    CreatePlayerInfo info{};
    info.player = player;
    info.botClient = request.botClient != 0;
    strncpy(info.name, request.name, sizeof(info.name));
    info.name[sizeof(info.name) - 1] = 0;
    strncpy(info.mod, request.mod, sizeof(info.mod));
    info.mod[sizeof(info.mod) - 1] = 0;
    strncpy(info.versionTag, request.versionTag, sizeof(info.versionTag));
    info.versionTag[sizeof(info.versionTag) - 1] = 0;
    return info;
#endif
}

bool WasNetTransportCreatePlayerNameTruncated(const CreatePlayerPacket& request, const CreatePlayerInfo& info)
{
#if POSEIDON_USE_RUST
    return poseidon_net_world_was_create_player_name_truncated(request.name, info.name);
#else
    return strcmp(request.name, info.name) != 0;
#endif
}

DeletePlayerInfo BuildNetTransportDeletePlayerInfo(int player)
{
#if POSEIDON_USE_RUST
    DeletePlayerInfo info{};
    info.player = poseidon_net_world_build_delete_player_info(player);
    return info;
#else
    DeletePlayerInfo info{};
    info.player = player;
    return info;
#endif
}

} // namespace Poseidon
