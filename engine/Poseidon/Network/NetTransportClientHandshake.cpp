#include <Poseidon/Network/NetTransportClientHandshake.hpp>
#if POSEIDON_USE_RUST
#include <PoseidonRs/NetWorld.h>
#endif

namespace Poseidon
{

unsigned64 ComputeNetTransportHandshakeTimeout(unsigned64 now)
{
#if POSEIDON_USE_RUST
    return poseidon_net_world_compute_handshake_timeout(now);
#else
    return now + 1000 * NetTransportAckPlayerTimeoutMs;
#endif
}

unsigned64 ComputeNetTransportHandshakeNextRetry(unsigned64 now)
{
#if POSEIDON_USE_RUST
    return poseidon_net_world_compute_handshake_next_retry(now);
#else
    return now + 1000 * NetTransportCreatePlayerResendMs;
#endif
}

double ComputeNetTransportHandshakeElapsedSeconds(unsigned64 now, unsigned64 timeout)
{
#if POSEIDON_USE_RUST
    return poseidon_net_world_compute_handshake_elapsed_seconds(now, timeout);
#else
    return 1.e-6 * (now - (timeout - 1000 * NetTransportAckPlayerTimeoutMs));
#endif
}

bool ShouldContinueNetTransportHandshakeWait(int ackPlayer, unsigned64 now, unsigned64 timeout)
{
#if POSEIDON_USE_RUST
    return poseidon_net_world_should_continue_handshake_wait(ackPlayer, now, timeout);
#else
    return ackPlayer == CRNone && now < timeout;
#endif
}

bool TryApplyNetTransportAckPlayer(const AckPlayerPacket& packet, int& ackPlayer, int& playerNo)
{
#if POSEIDON_USE_RUST
    return poseidon_net_world_try_apply_ack_player(packet.result, packet.playerNo, &ackPlayer, &playerNo);
#else
    if (ackPlayer != CRNone)
    {
        return false;
    }

    playerNo = packet.playerNo;
    ackPlayer = packet.result;
    return true;
#endif
}

ConnectResult ResolveNetTransportHandshakeResult(int ackPlayer)
{
#if POSEIDON_USE_RUST
    return static_cast<ConnectResult>(poseidon_net_world_resolve_handshake_result(ackPlayer));
#else
    return ackPlayer == CRNone ? CRError : static_cast<ConnectResult>(ackPlayer);
#endif
}

} // namespace Poseidon
