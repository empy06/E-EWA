#pragma once

/* C interface of poseidon_net::service. Keep in step with engine/PoseidonRs/Ffi/src/net/service.rs.
 *
 * Results that are one text are passed to write once, also if empty. Results of several values are for
 * Poseidon::Rust::Reply. */

#include <PoseidonRs/PoseidonRs.h>

#ifdef __cplusplus
extern "C"
{
#endif

    /* Of all texts, only the part before the first NUL counts, except where data is said. */
    typedef struct prs_service_text
    {
        const uint8_t* data;
        size_t size;
    } prs_service_text;

    /* --- Requests to the master server: MasterServerServiceClient --- */

    /* This build. */
    typedef struct prs_service_app
    {
        prs_service_text name;
        int32_t version;
        prs_service_text tag;
    } prs_service_app;

    typedef struct prs_service_filter
    {
        prs_service_text server_name;
        prs_service_text mission_name;
        int32_t min_players;
        int32_t max_players;
        bool include_full_servers;
    } prs_service_filter;

    typedef struct prs_service_package
    {
        prs_service_text id;
        int64_t revision;
    } prs_service_package;

    typedef struct prs_service_registration
    {
        prs_service_text app;
        prs_service_text server_id;
        prs_service_text address;
        prs_service_text host_name;
        prs_service_text mission;
        prs_service_text transport;
        prs_service_text version_tag;
        prs_service_text mods;
        prs_service_text platform;
        prs_service_text island;
        prs_service_text description;
        prs_service_text param1;
        prs_service_text param2;
        prs_service_text required_addons;
        const prs_service_package* mod_packages;
        size_t mod_package_count;
        int32_t port;
        int32_t actual_version;
        int32_t required_version;
        int32_t game_state;
        int32_t players;
        int32_t max_players;
        int32_t time_left;
        int32_t state_elapsed_seconds;
        int32_t difficulty;
        int32_t respawn;
        int32_t respawn_delay;
        bool password;
        bool equal_mod_required;
        bool cadet_mode;
        bool join_in_progress;
        bool disabled_ai;
        bool locked;
        bool dedicated;
    } prs_service_registration;

    enum
    {
        PRS_PAGE_SERVER,
        PRS_PAGE_MOD,
        PRS_PAGE_MOD_VERSIONS,
        PRS_PAGE_MOD_SERVERS
    };

    /* Writes the address, also if the result is false because it cannot be used. */
    bool prs_service_split_address(prs_service_text url, int32_t* port, prs_write_fn write, void* context);
    void prs_service_server_id(prs_service_text address, int32_t port, prs_write_fn write, void* context);
    void prs_service_attribution(prs_service_text host, prs_write_fn write, void* context);

    void prs_service_user_agent(const prs_service_app* app, prs_service_text role, prs_write_fn write, void* context);
    /* The URLs are empty if there is no host. */
    void prs_service_url(prs_service_text host, prs_service_text path, prs_write_fn write, void* context);
    void prs_service_page_url(prs_service_text host, int32_t page, prs_service_text id, prs_write_fn write,
                              void* context);
    void prs_service_list_url(const prs_service_app* app, prs_service_text host, const prs_service_filter* filter,
                              prs_write_fn write, void* context);
    void prs_service_mod_list_url(const prs_service_app* app, prs_service_text host, prs_service_text words,
                                  prs_write_fn write, void* context);
    /* app: if the registration has none. */
    void prs_service_registration_json(const prs_service_registration* registration, prs_service_text app,
                                       prs_write_fn write, void* context);

    /* --- Its answers. If the result is false, nothing is written. --- */

    bool prs_service_read_sessions(prs_service_text text, prs_write_fn write, void* context);
    bool prs_service_read_server(prs_service_text text, prs_write_fn write, void* context);
    bool prs_service_read_mods(prs_service_text text, prs_write_fn write, void* context);
    bool prs_service_read_mod(prs_service_text text, prs_write_fn write, void* context);
    bool prs_service_read_mod_users(prs_service_text text, prs_write_fn write, void* context);
    /* text is data. */
    void prs_service_for_log(prs_service_text text, size_t limit, prs_write_fn write, void* context);

    /* --- The token of a server. It is a secret. An empty one is none. --- */

    void prs_service_issued_token(prs_service_text answer, prs_write_fn write, void* context);
    void prs_service_token_path(prs_service_text folder, int32_t port, prs_write_fn write, void* context);
    void prs_service_load_token(prs_service_text path, prs_write_fn write, void* context);
    /* token is data. */
    bool prs_service_store_token(prs_service_text path, prs_service_text token);

    /* --- MasterServerBrowser: when to fetch the list --- */

    typedef struct prs_browser prs_browser;
    prs_browser* prs_browser_new(void);
    void prs_browser_free(prs_browser* browser);
    /* For the result of a fetch. */
    bool prs_browser_is_waiting(const prs_browser* browser);
    /* Whether to start one. */
    bool prs_browser_update(prs_browser* browser);
    enum
    {
        PRS_BROWSER_NOTHING,
        PRS_BROWSER_SHOW,
        PRS_BROWSER_DISCARD
    };
    /* done: the fetch has finished. What to do with its result. */
    int32_t prs_browser_think(prs_browser* browser, bool done);
    void prs_browser_halt(prs_browser* browser);
    void prs_browser_clear(prs_browser* browser);

    /* --- MasterServerPublisher: when to send. Times are in milliseconds. --- */

    typedef struct prs_publisher prs_publisher;
    prs_publisher* prs_publisher_new(void);
    void prs_publisher_free(prs_publisher* publisher);
    bool prs_publisher_is_due(const prs_publisher* publisher, uint64_t now);
    bool prs_publisher_is_registered(const prs_publisher* publisher);
    /* As it is registered; empty if it is not. */
    void prs_publisher_server_id(const prs_publisher* publisher, prs_write_fn write, void* context);
    /* server_id is data. */
    void prs_publisher_sent(prs_publisher* publisher, prs_service_text server_id, bool ok, uint64_t now);

    /* --- SAXParser --- */

    enum
    {
        PRS_XML_EVENTS,
        PRS_XML_END,
        PRS_XML_FAILED
    };
    enum
    {
        PRS_XML_START_ELEMENT,
        PRS_XML_END_ELEMENT,
        PRS_XML_CHARACTERS
    };
    /* Reads up to the next events. They are written only for PRS_XML_EVENTS: a list of their type and name or
     * text, and for the start of an element a list of names and values. */
    int32_t prs_xml_next(prs_stream* stream, prs_write_fn write, void* context);

    /* --- IpBan, MultiplayerAuth, IntegrityCheck --- */

    /* address stays as it is if the result is false. */
    bool prs_parse_ipv4(prs_service_text text, uint32_t* address);
    void prs_format_ipv4(uint32_t address, prs_write_fn write, void* context);
    /* text is data. A list of numbers. */
    void prs_read_ban_list(prs_service_text text, prs_write_fn write, void* context);
    void prs_write_ban_list(const uint32_t* addresses, size_t count, prs_write_fn write, void* context);
    /* As in BanMode. */
    int32_t prs_ban_mode(prs_service_text text);

    uint64_t prs_player_id(prs_service_text machine_id);
    /* data is data. */
    uint32_t prs_file_checksum(prs_service_text data, int32_t offset, int32_t size);

#ifdef __cplusplus
}
#endif
