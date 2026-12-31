#pragma once

/* C interface of poseidon_net::channel. Keep in step with engine/PoseidonRs/Ffi/src/net/channel.rs. */

#include <PoseidonRs/PoseidonRs.h>

#ifdef __cplusplus
extern "C"
{
#endif

    /* 127.0.0.1 is 0x7f000001. */
    typedef struct prs_net_address
    {
        uint32_t ip;
        uint16_t port;
    } prs_net_address;

    /* A UDP port, the clock and threads, for Rust. Made by Poseidon::Rust::UdpPort. */
    typedef struct prs_net_udp
    {
        void* port;
        /* Waits up to 5 ms. */
        bool (*receive)(void* port, uint8_t* buffer, size_t capacity, size_t* size, prs_net_address* from);
        bool (*send)(void* port, prs_net_address to, const uint8_t* packet, size_t size);
        /* Runs listen(peer) and send_all(peer) in two new threads. */
        void (*start)(void* port, void (*listen)(void* peer), void (*send_all)(void* peer), void* peer);
        /* Waits for the threads to end, and closes the port. */
        void (*finish)(void* port);
        uint64_t (*now)(void);
        void (*sleep)(uint32_t milliseconds);
    } prs_net_udp;

    /* The settings of all peers. Laid out as NetworkParams of Legacy/NetApi.hpp. */
    struct NetworkParams;
    void prs_net_params(struct NetworkParams* params);
    void prs_net_set_params(const struct NetworkParams* params);

    /* --- Peers. The sessions, in Rust, use them directly; this is for comparing them with C++. --- */

    typedef struct prs_net_message
    {
        prs_net_address from;
        uint32_t serial;
        uint16_t flags;
        uint64_t time;
        const uint8_t* data;
        size_t size;
    } prs_net_message;

    /* What becomes of a message. The status is as in poseidon_net::channel::Status. */
    typedef struct prs_net_progress prs_net_progress;
    int32_t prs_net_progress_status(const prs_net_progress* progress);
    bool prs_net_progress_was_sent(const prs_net_progress* progress);
    uint32_t prs_net_progress_serial(const prs_net_progress* progress);
    void prs_net_progress_free(prs_net_progress* progress);

    /* Called by the threads of the peer, and by who closes something. Channel 0 is for broadcasts. */
    typedef struct prs_net_owner
    {
        void* context;
        void (*received)(void* context, uint32_t channel, const prs_net_message* message);
        /* With the status at that time. progress belongs to the callee. */
        void (*sent)(void* context, uint32_t channel, uint64_t tag, int32_t status, prs_net_progress* progress);
    } prs_net_owner;

    typedef struct prs_net_outgoing
    {
        const uint8_t* data;
        size_t size;
        uint64_t timeout;
        uint64_t tag;
        prs_net_address to; /* only for channel 0 */
        uint16_t flags;
        bool in_order;
        bool urgent;
        bool has_tag;
    } prs_net_outgoing;

    typedef struct prs_net_state
    {
        prs_net_address address;
        struct
        {
            uint32_t average, last, best;
        } latency;
        struct
        {
            uint32_t output, acknowledged, good, sent, measured_out, measured_in;
            int32_t grow, grow_lost, grow_ping;
        } bandwidth;
        struct
        {
            uint32_t messages, bytes, vim_messages, vim_bytes;
        } queue;
        struct
        {
            uint32_t waiting, average_age, max_age, ack_total, ack_lost;
        } statistics;
        uint64_t last_arrival;
        bool dropped;
    } prs_net_state;

    typedef struct prs_net_peer prs_net_peer;
    prs_net_peer* prs_net_peer_open(const prs_net_udp* udp, const prs_net_owner* owner);
    /* Starts the threads, which call the owner. */
    void prs_net_peer_start(prs_net_peer* peer);
    /* Not to be called by the owner's functions, nor with a lock that they take. Channels that lost
       their address in prs_net_reconnect stay open. */
    void prs_net_peer_close(prs_net_peer* peer);
    /* Closes the rest, too. */
    void prs_net_peer_free(prs_net_peer* peer);
    void prs_net_peer_cancel_all(prs_net_peer* peer);
    uint32_t prs_net_max_message_data(const prs_net_peer* peer);

    /* 0 if there is a channel for this address already. */
    uint32_t prs_net_create_channel(prs_net_peer* peer, prs_net_address address);
    /* 0 if there is none. */
    uint32_t prs_net_find_channel(const prs_net_peer* peer, prs_net_address address);
    bool prs_net_reconnect(prs_net_peer* peer, uint32_t channel, prs_net_address address);
    void prs_net_close_channel(prs_net_peer* peer, uint32_t channel);
    void prs_net_check_channel(prs_net_peer* peer, uint32_t channel);
    void prs_net_send(prs_net_peer* peer, uint32_t channel, const prs_net_outgoing* message);
    bool prs_net_channel_state(const prs_net_peer* peer, uint32_t channel, prs_net_state* state);
    /* When a message was sent, or 0. */
    uint64_t prs_net_time_of(const prs_net_peer* peer, uint32_t channel, uint32_t serial);

#ifdef __cplusplus
}
#endif
