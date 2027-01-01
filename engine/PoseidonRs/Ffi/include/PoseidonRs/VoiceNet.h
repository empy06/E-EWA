#pragma once

/* C interface of poseidon_audio::voice::net. Keep in step with engine/PoseidonRs/Ffi/src/audio/voice_net.rs. */

#include <PoseidonRs/PoseidonRs.h>

#ifdef __cplusplus
extern "C"
{
#endif

    typedef struct prs_von_notes prs_von_notes;
    typedef struct prs_von_recorder prs_von_recorder;
    typedef struct prs_von_replayer prs_von_replayer;
    typedef struct prs_von_client prs_von_client;
    typedef struct prs_von_server prs_von_server;

    /* Functions of a VoNCodec. */
    typedef struct prs_von_codec_fns
    {
        int32_t (*encode)(void* codec, const int16_t* pcm, int32_t samples, uint8_t* out, int32_t room);
        int32_t (*decode)(void* codec, const uint8_t* data, int32_t bytes, int16_t* pcm, int32_t room);
        int32_t (*frame_size)(void* codec);
        int32_t (*sample_rate)(void* codec);
        int32_t (*max_encoded_size)(void* codec);
        void (*free)(void* codec);
    } prs_von_codec_fns;

    /* A VoNCapture and functions for it. */
    typedef struct prs_von_mic
    {
        void* mic;
        bool (*open)(void* mic, const char* device, int32_t sample_rate, int32_t buffer_samples);
        void (*close)(void* mic);
        void (*start)(void* mic);
        bool (*is_open)(void* mic);
        bool (*is_capturing)(void* mic);
        int32_t (*available)(void* mic);
        int32_t (*read)(void* mic, int16_t* out, int32_t max_samples);
    } prs_von_mic;

    /* Log lines from the last calls; valid until the next prs_von_notes_next. */
    const uint8_t* prs_von_notes_next(prs_von_notes* notes, uint8_t* level, size_t* size);
    void prs_von_notes_set_level(prs_von_notes* notes, uint8_t lowest);

    /* Packet checks. header must have room for 21 bytes. */
    bool prs_von_read_data(const uint8_t* packet, int32_t size, uint8_t* header);
    bool prs_von_is_data(const uint8_t* packet, int32_t size);
    bool prs_von_is_control(const uint8_t* packet, int32_t size);

    /* VoNRecorder. codec must outlive the recorder. */
    prs_von_recorder* prs_von_recorder_new(void* codec, const prs_von_codec_fns* fns);
    void prs_von_recorder_free(prs_von_recorder* recorder);
    bool prs_von_recorder_update(prs_von_recorder* recorder, const prs_von_mic* mic, uint32_t sender, uint8_t chat,
                                 const uint8_t** packet, size_t* size);
    void prs_von_recorder_set_recording(prs_von_recorder* recorder, bool on);
    bool prs_von_recorder_is_recording(const prs_von_recorder* recorder);
    uint64_t prs_von_recorder_total(const prs_von_recorder* recorder);
    prs_von_notes* prs_von_recorder_notes(prs_von_recorder* recorder);

    /* VoNReplayer. Takes ownership of codec, freeing it with fns->free. */
    prs_von_replayer* prs_von_replayer_new(void* codec, const prs_von_codec_fns* fns, int32_t capacity);
    void prs_von_replayer_free(prs_von_replayer* replayer);
    bool prs_von_replayer_push(prs_von_replayer* replayer, const uint8_t* header, const uint8_t* data);
    int32_t prs_von_replayer_pull(prs_von_replayer* replayer, int16_t* out, int32_t max_samples);
    bool prs_von_replayer_is_playing(const prs_von_replayer* replayer);
    int32_t prs_von_replayer_buffered(const prs_von_replayer* replayer);
    void prs_von_replayer_reset(prs_von_replayer* replayer);
    prs_von_notes* prs_von_replayer_notes(prs_von_replayer* replayer);

    /* VoNClient. */
    prs_von_client* prs_von_client_new(void);
    void prs_von_client_free(prs_von_client* client);
    void prs_von_client_set_factory(prs_von_client* client, void* (*make)(void*), void* context,
                                    const prs_von_codec_fns* fns);
    void prs_von_client_set_sender(prs_von_client* client, uint32_t sender);
    void prs_von_client_set_chat(prs_von_client* client, uint8_t chat);
    void prs_von_client_set_sink(prs_von_client* client, bool has_sink);
    bool prs_von_client_open_capture(prs_von_client* client, const prs_von_mic* mic, const char* device,
                                     int32_t sample_rate, int32_t buffer_samples);
    void prs_von_client_close_capture(prs_von_client* client, const prs_von_mic* mic);
    void prs_von_client_set_transmit(prs_von_client* client, const prs_von_mic* mic, bool on, int64_t now);
    bool prs_von_client_is_transmitting(const prs_von_client* client);
    uint8_t prs_von_client_health(const prs_von_client* client, const prs_von_mic* mic, int64_t now);
    bool prs_von_client_data(prs_von_client* client, const uint8_t* header, const uint8_t* data, bool muted);
    size_t prs_von_client_update(prs_von_client* client, const prs_von_mic* mic, int64_t now);
    size_t prs_von_client_test_tone(prs_von_client* client, int32_t frames, int32_t amplitude);
    const uint8_t* prs_von_client_sent(const prs_von_client* client, size_t index, size_t* size);
    int32_t prs_von_client_pull(prs_von_client* client, uint32_t channel, int16_t* out, int32_t max_samples);
    void prs_von_client_create_channel(prs_von_client* client, uint32_t channel);
    void prs_von_client_remove_channel(prs_von_client* client, uint32_t channel);
    bool prs_von_client_has_channel(const prs_von_client* client, uint32_t channel);
    size_t prs_von_client_channels(const prs_von_client* client, uint32_t* out, size_t room);
    prs_von_notes* prs_von_client_notes(prs_von_client* client);

    /* VoNServer. */
    prs_von_server* prs_von_server_new(void);
    void prs_von_server_free(prs_von_server* server);
    void prs_von_server_set_forwarder(prs_von_server* server, bool has_forwarder);
    size_t prs_von_server_set_routing(prs_von_server* server, uint32_t sender, uint8_t chat, const uint32_t* targets,
                                      size_t count);
    size_t prs_von_server_data(prs_von_server* server, const uint8_t* packet, int32_t size);
    const uint32_t* prs_von_server_targets(const prs_von_server* server);
    const uint8_t* prs_von_server_packet(const prs_von_server* server, size_t index, size_t* size);
    void prs_von_server_remove_player(prs_von_server* server, uint32_t channel);
    prs_von_notes* prs_von_server_notes(prs_von_server* server);

#ifdef __cplusplus
}
#endif
