#pragma once

/* C interface of poseidon_net::session. Keep in step with engine/PoseidonRs/Ffi/src/net/session.rs. */

#include <PoseidonRs/NetChannel.h>
#include <PoseidonRs/PoseidonRs.h>

#ifdef __cplusplus
extern "C"
{
#endif

    typedef struct prs_net_host
    {
        uint64_t (*now_us)(void);
        uint32_t (*tick_ms)(void);
        void (*sleep_ms)(uint32_t ms);
        bool (*local_address)(uint16_t port, prs_net_address* out);
        bool (*local_name)(uint8_t* buf, size_t cap, size_t* out_len);
        /* ip == nullptr requests the broadcast address. */
        bool (*host_address)(const uint8_t* ip, size_t ip_len, uint16_t port, prs_net_address* out);
        /* Opens the first free port in ports[0..count]. */
        bool (*open_udp)(const uint16_t* ports, size_t count, prs_net_udp* out_udp, uint16_t* out_port);
    } prs_net_host;

    typedef struct prs_net_version_info
    {
        int32_t version_actual;
        int32_t version_required;
        const uint8_t* mod_ptr;
        size_t mod_len;
        const uint8_t* tag_ptr;
        size_t tag_len;
    } prs_net_version_info;

    typedef struct prs_net_remote_host
    {
        const uint8_t* ip_ptr;
        size_t ip_len;
        int32_t port;
    } prs_net_remote_host;

    typedef struct prs_net_session_info
    {
        const uint8_t* guid_ptr;
        size_t guid_len;
        const uint8_t* name_ptr;
        size_t name_len;
        uint32_t last_time;
        bool password;
        int32_t actual_version;
        int32_t required_version;
        int32_t game_state;
        const uint8_t* mission_ptr;
        size_t mission_len;
        int32_t num_players;
        int32_t max_players;
        uint32_t ping;
        const uint8_t* mod_ptr;
        size_t mod_len;
        const uint8_t* tag_ptr;
        size_t tag_len;
        bool equal_mod_required;
    } prs_net_session_info;

    void prs_net_session_set_host(const prs_net_host* host);
    void prs_net_session_set_params(const struct NetworkParams* params);

    /* --- Browser (NetSessionEnum) --- */
    typedef struct prs_net_browser prs_net_browser;
    prs_net_browser* prs_net_browser_new(const uint16_t* ports, size_t count);
    void prs_net_browser_free(prs_net_browser* browser);
    void prs_net_browser_init(prs_net_browser* browser, int32_t magic, const uint16_t* ports, size_t count);
    void prs_net_browser_done(prs_net_browser* browser);
    bool prs_net_browser_is_running(const prs_net_browser* browser);
    bool prs_net_browser_start(prs_net_browser* browser, const uint8_t* ip, size_t ip_len, int32_t port,
                               const prs_net_remote_host* hosts, size_t host_count);
    void prs_net_browser_stop(prs_net_browser* browser);
    int32_t prs_net_browser_count(const prs_net_browser* browser);
    void prs_net_browser_get_sessions(const prs_net_browser* browser,
                                      void (*cb)(const prs_net_session_info* info, void* ctx), void* ctx);

    /* --- Client (NetClient) --- */
    typedef struct prs_net_client prs_net_client;
    prs_net_client* prs_net_client_new(const uint16_t* ports, size_t count);
    void prs_net_client_free(prs_net_client* client);
    int32_t prs_net_client_player_no(const prs_net_client* client);
    bool prs_net_client_take_accepted_voice_player(const prs_net_client* client, int32_t* out_player);
    int32_t prs_net_client_init(prs_net_client* client, const uint8_t* addr, size_t addr_len, const uint8_t* pwd,
                                size_t pwd_len, bool bot, int32_t* port, const uint8_t* player, size_t player_len,
                                const prs_net_version_info* version, int32_t magic);
    int32_t prs_net_client_reinit(prs_net_client* client);
    bool prs_net_client_send_msg(prs_net_client* client, const uint8_t* data, size_t len, uint32_t* out_id,
                                 uint32_t flags);
    bool prs_net_client_send_raw_magic(prs_net_client* client, int32_t magic, const uint8_t* data, size_t len);
    bool prs_net_client_get_connection_info(const prs_net_client* client, int32_t* latency_ms, int32_t* throughput_bps);
    float prs_net_client_get_last_msg_age(const prs_net_client* client);
    float prs_net_client_get_last_msg_age_reported(const prs_net_client* client);
    void prs_net_client_mark_last_msg_age_reported(const prs_net_client* client);
    bool prs_net_client_is_terminated(const prs_net_client* client);
    int32_t prs_net_client_why_terminated(const prs_net_client* client);
    void prs_net_client_drain_user(const prs_net_client* client, void (*cb)(const uint8_t* data, size_t len, void* ctx),
                                   void* ctx);
    void prs_net_client_drain_raw_magic(const prs_net_client* client,
                                        void (*cb)(int32_t magic, const uint8_t* data, size_t len, void* ctx),
                                        void* ctx);
    void prs_net_client_remove_user(const prs_net_client* client);
    void prs_net_client_drain_send_complete(const prs_net_client* client,
                                            void (*cb)(uint32_t id, bool was_sent, void* ctx), void* ctx);
    void prs_net_client_remove_send_complete(const prs_net_client* client);
    size_t prs_net_client_get_statistics(const prs_net_client* client, uint8_t* out_buf, size_t cap);

    /* --- Server (NetServer) --- */
    typedef struct prs_net_server prs_net_server;
    prs_net_server* prs_net_server_new(const uint16_t* ports, size_t count, uint16_t* out_port);
    void prs_net_server_free(prs_net_server* server);
    uint16_t prs_net_server_session_port(const prs_net_server* server);
    size_t prs_net_server_session_name(const prs_net_server* server, uint8_t* out_buf, size_t cap);
    bool prs_net_server_init(prs_net_server* server, const uint8_t* pwd, size_t pwd_len, const uint8_t* host,
                             size_t host_len, int32_t max_players, const uint8_t* init_name, size_t init_len,
                             const uint8_t* fmt, size_t fmt_len, const uint8_t* player, size_t player_len,
                             const prs_net_version_info* version, bool equal_mod_required, int32_t magic);
    bool prs_net_server_send_msg(prs_net_server* server, int32_t to, const uint8_t* data, size_t len, uint32_t* out_id,
                                 uint32_t flags);
    bool prs_net_server_send_raw_magic(prs_net_server* server, int32_t to, int32_t magic, const uint8_t* data,
                                       size_t len);
    void prs_net_server_cancel_all(prs_net_server* server);
    void prs_net_server_get_send_queue_info(const prs_net_server* server, int32_t to, int32_t* n_msg, int32_t* n_bytes,
                                            int32_t* n_msg_g, int32_t* n_bytes_g);
    bool prs_net_server_get_connection_info(const prs_net_server* server, int32_t to, int32_t* latency_ms,
                                            int32_t* throughput_bps);
    float prs_net_server_get_last_msg_age_reliable(const prs_net_server* server, int32_t player);
    void prs_net_server_update_description(prs_net_server* server, int32_t state, const uint8_t* mission,
                                           size_t mission_len);
    bool prs_net_server_get_url(const prs_net_server* server, uint8_t* out_buf, size_t cap);
    void prs_net_server_kick_off(prs_net_server* server, int32_t player, int32_t reason);
    bool prs_net_server_get_player_host_ip(const prs_net_server* server, int32_t player, uint8_t* out_buf, size_t cap);
    void prs_net_server_drain_user(const prs_net_server* server,
                                   void (*cb)(int32_t from, const uint8_t* data, size_t len, void* ctx), void* ctx);
    void prs_net_server_drain_raw_magic(const prs_net_server* server,
                                        void (*cb)(int32_t from, int32_t magic, const uint8_t* data, size_t len,
                                                   void* ctx),
                                        void* ctx);
    void prs_net_server_remove_user(const prs_net_server* server);
    void prs_net_server_drain_send_complete(const prs_net_server* server,
                                            void (*cb)(uint32_t id, bool was_sent, void* ctx), void* ctx);
    void prs_net_server_remove_send_complete(const prs_net_server* server);
    void prs_net_server_drain_players(const prs_net_server* server, void (*on_delete)(int32_t player, void* ctx),
                                      void (*on_create)(int32_t player, bool bot, const uint8_t* name, size_t name_len,
                                                        const uint8_t* mod, size_t mod_len, void* ctx),
                                      void (*on_voice_gone)(int32_t player, void* ctx), void* ctx);
    void prs_net_server_remove_players(const prs_net_server* server);
    size_t prs_net_server_get_statistics(const prs_net_server* server, int32_t player, uint8_t* out_buf, size_t cap);

#ifdef __cplusplus
}
#endif
