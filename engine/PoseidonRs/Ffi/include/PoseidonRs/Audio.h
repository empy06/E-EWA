#pragma once

/* C interface of poseidon-audio. Keep in step with engine/PoseidonRs/Ffi/src/audio. */

#include <PoseidonRs/PoseidonRs.h>

#ifdef __cplusplus
extern "C"
{
#endif

    /* --- Which waves play, and how loud: VoiceBudget.cpp and SoundScene.cpp --- */

    /* A list of waves and what IWave can do. The list may change during the calls. */
    typedef struct prs_voice_calls
    {
        void* list;
        size_t (*count)(void* list);
        void* (*at)(void* list, size_t index);
        float (*volume)(void* voice);
        void (*position)(void* voice, float (*position)[3]);
        float (*distance_2d)(void* voice);
        bool (*is_sticky)(void* voice);
        bool (*is_waiting)(void* voice);
        bool (*is_terminated)(void* voice);
        bool (*is_stopped)(void* voice);
        bool (*accommodation_enabled)(void* voice);
        void (*set_accommodation)(void* voice, float accommodation);
        void (*play)(void* voice);
        void (*pause)(void* voice);
        void (*stop)(void* voice);
        void (*skip)(void* voice, float delta_t);
        void (*advance)(void* voice, float delta_t);
    } prs_voice_calls;

    /* listener and max_audible are for 3D waves only. */
    typedef struct prs_budget_input
    {
        float listener[3];
        float ear_accommodation;
        float sound_volume;
        float delta_t;
        int32_t max_audible;
        bool game_paused;
    } prs_budget_input;

    /* For 2D waves, audible is how many are active, and evicted and loud are 0. */
    typedef struct prs_budget_result
    {
        int32_t audible;
        int32_t evicted;
        int32_t paused;
        int32_t loud;
        float total_loudness;
    } prs_budget_result;

    prs_budget_result prs_voice_budget_3d(const prs_voice_calls* voices, const prs_budget_input* input);
    prs_budget_result prs_voice_budget_2d(const prs_voice_calls* voices, const prs_budget_input* input);

    /* One frame of a volume that moves to target. rest: seconds until it has to be there; not used if arrived. */
    float prs_volume_fade(float volume, float target, bool arrived, float rest, float delta_t);

    typedef struct prs_loudness_history prs_loudness_history;
    prs_loudness_history* prs_loudness_history_new(void);
    /* Returns the new accommodation. */
    float prs_ear_accommodate(prs_loudness_history* history, float accommodation, float loudness, float delta_t);

    float prs_device_preview_offset(uint32_t now_ms, uint32_t anchor_ms, float length);

    /* --- PcmCache.hpp. May be used from several threads. --- */

    typedef struct prs_pcm_cache prs_pcm_cache;
    typedef struct prs_pcm_cache_stats_t
    {
        size_t entries;
        size_t bytes;
        uint64_t hits;
        uint64_t misses;
        uint64_t inserts;
        uint64_t evictions;
    } prs_pcm_cache_stats_t;

    const prs_pcm_cache* prs_pcm_cache_new(void);
    void prs_pcm_cache_free(const prs_pcm_cache* cache);
    /* write gets the samples, in one piece. Returns false if there is no such sound. */
    bool prs_pcm_cache_find(const prs_pcm_cache* cache, const uint8_t* name, size_t size, prs_write_fn write,
                            void* context);
    bool prs_pcm_cache_contains(const prs_pcm_cache* cache, const uint8_t* name, size_t size);
    bool prs_pcm_cache_insert(const prs_pcm_cache* cache, const uint8_t* name, size_t size, const uint8_t* pcm,
                              size_t pcm_size);
    void prs_pcm_cache_clear(const prs_pcm_cache* cache);
    size_t prs_pcm_cache_evict(const prs_pcm_cache* cache, size_t size);
    prs_pcm_cache_stats_t prs_pcm_cache_stats(const prs_pcm_cache* cache);

    /* --- OpenAL, as OpenALRuntime.hpp has loaded it. Devices and contexts are void*. --- */

    typedef struct prs_openal
    {
        void (*effect_slot_i)(unsigned id, int what, int value);
        void (*buffer_data)(unsigned id, int format, const void* data, int size, int frequency);
        void (*delete_effect_slots)(int count, const unsigned* ids);
        void (*delete_buffers)(int count, const unsigned* ids);
        void (*delete_effects)(int count, const unsigned* ids);
        void (*delete_sources)(int count, const unsigned* ids);
        void (*distance_model)(int model);
        void (*doppler_factor)(float factor);
        void (*effect_f)(unsigned id, int what, float value);
        void (*effect_fv)(unsigned id, int what, const float* values);
        void (*effect_i)(unsigned id, int what, int value);
        void (*gen_effect_slots)(int count, unsigned* ids);
        void (*gen_buffers)(int count, unsigned* ids);
        void (*gen_effects)(int count, unsigned* ids);
        void (*gen_sources)(int count, unsigned* ids);
        int (*get_error)(void);
        void (*get_source_f)(unsigned id, int what, float* value);
        void (*get_source_3f)(unsigned id, int what, float* x, float* y, float* z);
        void (*get_source_i)(unsigned id, int what, int* value);
        void (*listener_3f)(int what, float x, float y, float z);
        void (*listener_f)(int what, float value);
        void (*listener_fv)(int what, const float* values);
        void (*source_3f)(unsigned id, int what, float x, float y, float z);
        void (*source_3i)(unsigned id, int what, int x, int y, int z);
        void (*source_pause)(unsigned id);
        void (*source_play)(unsigned id);
        void (*source_queue_buffers)(unsigned id, int count, const unsigned* buffers);
        void (*source_rewind)(unsigned id);
        void (*source_stop)(unsigned id);
        void (*source_unqueue_buffers)(unsigned id, int count, unsigned* buffers);
        void (*source_f)(unsigned id, int what, float value);
        void (*source_i)(unsigned id, int what, int value);
        char (*capture_close_device)(void* device);
        void* (*capture_open_device)(const char* name, unsigned frequency, int format, int samples);
        void (*capture_samples)(void* device, void* samples, int count);
        void (*capture_start)(void* device);
        void (*capture_stop)(void* device);
        char (*close_device)(void* device);
        void* (*create_context)(void* device, const int* attributes);
        void (*destroy_context)(void* context);
        void (*get_integers)(void* device, int what, int count, int* values);
        const char* (*get_string)(void* device, int what);
        char (*is_extension_present)(void* device, const char* name);
        char (*make_context_current)(void* context);
        void* (*open_device)(const char* name);
        void (*process_context)(void* context);
        void (*suspend_context)(void* context);
    } prs_openal;

    /* --- SoundSystemOAL.cpp: devices, listener, volume controls and reverb. Main thread only. --- */

    typedef struct prs_sound prs_sound;

    typedef struct prs_sound_info
    {
        float volumes[3]; /* by WaveKind, as is the next */
        float volume_adjusts[3];
        float listener_gain;
        float listener_position[3];
        float listener_velocity[3];
        float listener_direction[3];
        int32_t alloc_failures;
        bool suspended;
        bool has_reverb;
        bool reverb_on;
    } prs_sound_info;

    enum
    {
        PRS_OPENED,
        PRS_OPENED_ALREADY,
        PRS_NO_DEVICE,
        PRS_NO_CONTEXT
    };

    enum
    {
        PRS_REVERB_ON,
        PRS_REVERB_ALREADY,
        PRS_REVERB_NOT_AVAILABLE,
        PRS_REVERB_NO_SLOT,
        PRS_REVERB_NO_EFFECT,
        PRS_REVERB_NOT_SUPPORTED
    };

    prs_sound* prs_sound_new(void);
    void prs_sound_free(prs_sound* sound);
    prs_sound_info prs_sound_get_info(const prs_sound* sound);
    /* Opens the default device. Returns PRS_OPENED or why not. */
    uint8_t prs_sound_init(prs_sound* sound, const prs_openal* al);
    void prs_sound_close(prs_sound* sound, const prs_openal* al);
    /* Opens another device; an empty name is the default one. After PRS_OPENED, unload all waves and call
       prs_sound_use_next, which returns false if it does not work. */
    uint8_t prs_sound_open_next(prs_sound* sound, const prs_openal* al, const uint8_t* name, size_t size);
    bool prs_sound_use_next(prs_sound* sound, const prs_openal* al);
    /* write gets one name at a time. */
    void prs_sound_output_devices(const prs_openal* al, prs_write_fn write, void* context);
    void prs_sound_output_device(const prs_sound* sound, const prs_openal* al, prs_write_fn write, void* context);
    /* Empty for the default device. */
    void prs_sound_selected_device(const prs_sound* sound, prs_write_fn write, void* context);
    void prs_sound_activate(prs_sound* sound, const prs_openal* al, bool active);
    void prs_sound_set_simulation_running(prs_sound* sound, const prs_openal* al, bool running);
    void prs_sound_update_context(prs_sound* sound, const prs_openal* al);
    void prs_sound_set_listener(prs_sound* sound, const prs_openal* al, const float (*position)[3],
                                const float (*velocity)[3], const float (*direction)[3], const float (*up)[3]);
    /* Call prs_wave_update_volume_adjust for all waves then. */
    void prs_sound_set_volume(prs_sound* sound, const prs_openal* al, int32_t kind, float volume);
    /* Returns PRS_REVERB_ON or _ALREADY, or why not. */
    uint8_t prs_sound_enable_reverb(prs_sound* sound, const prs_openal* al);
    /* Call prs_wave_detach_reverb for all waves first. */
    void prs_sound_disable_reverb(prs_sound* sound, const prs_openal* al);
    void prs_sound_set_environment(prs_sound* sound, const prs_openal* al, int32_t type, float size, float density);
    bool prs_sound_apply_reverb(const prs_sound* sound, const prs_openal* al, const uint8_t* name, size_t name_size,
                                float size);

    /* --- WaveOAL.cpp --- */

    /* For the main thread only. */
    typedef struct prs_wave prs_wave;
    /* The part of a wave that may be used from any thread, while the wave exists. */
    typedef struct prs_wave_stream prs_wave_stream;

    typedef struct prs_sound_file
    {
        void* context;
        /* Returns how many bytes were read. May be called from any thread, but only by one at a time. */
        int32_t (*read)(void* context, uint8_t* to, int32_t offset, int32_t size);
        uint8_t format[18]; /* a WAVEFORMATEX */
        int32_t size;       /* of all samples */
    } prs_sound_file;

    typedef struct prs_wave_info
    {
        float position[3];
        float volume;
        float volume_adjust;
        float gain;
        float accommodation;
        float file_max_volume;
        float stop_threshold;
        float length;
        uint32_t size;
        int32_t frequency;
        int32_t channels;
        int32_t kind;
        int32_t error; /* from OpenAL, see PRS_STEP_BUFFER_FAILED */
        bool is_3d;
        bool accommodation_enabled;
        bool playing;
        bool loaded;
        bool looping;
    } prs_wave_info;

    /* The file may be null: a wave that cannot be played. */
    prs_wave* prs_wave_new(const uint8_t* name, size_t size, bool streamed, bool is_3d, const prs_sound_file* file,
                           const prs_pcm_cache* cache, const prs_sound* sound);
    prs_wave* prs_wave_from_memory(bool is_3d, const prs_sound_file* file, const prs_pcm_cache* cache,
                                   const prs_sound* sound);
    /* Silence of so many seconds. */
    prs_wave* prs_wave_pause(float delay, const prs_pcm_cache* cache, const prs_sound* sound);
    void prs_wave_free(prs_wave* wave);
    prs_wave_info prs_wave_get_info(const prs_wave* wave);

    const prs_wave_stream* prs_wave_shared(const prs_wave* wave);
    /* A WaveOAL::LoadState. */
    uint8_t prs_wave_load_state(const prs_wave_stream* wave);
    /* Returns 0 if there was nothing to do, 1 if the samples came from the cache, 2 if from the file. */
    uint8_t prs_wave_decode_pcm(const prs_wave_stream* wave);
    void prs_wave_decode_chunk(const prs_wave_stream* wave);
    /* After PRS_PUMP_DECODE. */
    void prs_wave_decode_queued_chunk(const prs_wave_stream* wave);
    enum
    {
        PRS_PUMP_NOTHING,
        PRS_PUMP_DECODE, /* call prs_wave_decode_queued_chunk without the lock; the wave has to wait for it */
        PRS_PUMP_UPLOAD_FAILED
    };
    /* Moves chunks to the source. Needs the lock. */
    uint8_t prs_wave_pump(const prs_wave_stream* wave, const prs_openal* al);
    /* Waits until no other thread decodes, and prevents that. Once without the lock, so
       that others need not wait, and once with it, because prs_wave_pump may have been at work. */
    void prs_wave_abort(const prs_wave_stream* wave);

    /* For tests. */
    typedef struct prs_wave_progress
    {
        int64_t decode_offset;
        int32_t chunk_bytes;
        int32_t in_flight;
        size_t queued;
        bool eof;
    } prs_wave_progress;
    prs_wave_progress prs_wave_stream_info(const prs_wave_stream* wave);
    bool prs_wave_next_chunk(const prs_wave_stream* wave, int64_t* offset, bool* is_last, prs_write_fn write,
                             void* context);
    float prs_wave_applied_pitch(const prs_wave* wave, const prs_openal* al);

    enum
    {
        PRS_STEP_NOTHING,
        PRS_STEP_STARTED,      /* call OnPlayOnce */
        PRS_STEP_ENDED,        /* call OnTerminateOnce */
        PRS_STEP_DECODE,       /* call prs_wave_decode_pcm on any thread, and prs_wave_start again */
        PRS_STEP_DECODE_CHUNK, /* call prs_wave_decode_chunk without the lock, and prs_wave_start_stream */
        /* OpenAL refused something. */
        PRS_STEP_BUFFER_FAILED,
        PRS_STEP_SOURCE_FAILED,
        PRS_STEP_STREAM_BUFFERS_FAILED,
        PRS_STEP_STREAM_SOURCE_FAILED,
        PRS_STEP_STREAM_UPLOAD_FAILED
    };
    /* DoPlay. The first three return a PRS_STEP. */
    uint8_t prs_wave_start(prs_wave* wave, const prs_openal* al, prs_sound* sound);
    uint8_t prs_wave_start_stream(prs_wave* wave, const prs_openal* al);
    uint8_t prs_wave_open_streaming(prs_wave* wave, const prs_openal* al);
    /* UpdateStreamingPlayback */
    void prs_wave_keep_streaming(prs_wave* wave, const prs_openal* al);
    /* DoStop */
    void prs_wave_stop(prs_wave* wave, const prs_openal* al);
    /* Whether prs_wave_abort is needed before prs_wave_unload. */
    bool prs_wave_unload_waits(const prs_wave* wave);
    void prs_wave_unload(prs_wave* wave, const prs_openal* al);
    /* Deletes everything in OpenAL, before prs_wave_free. */
    void prs_wave_release(prs_wave* wave, const prs_openal* al);
    /* Pause */
    void prs_wave_pause_playing(prs_wave* wave, const prs_openal* al);
    void prs_wave_play(prs_wave* wave);
    void prs_wave_resume(prs_wave* wave);
    bool prs_wave_wants_playing(const prs_wave* wave);
    void prs_wave_clear_want_playing(prs_wave* wave);
    /* The rest of Restart, after Stop. */
    void prs_wave_restart(prs_wave* wave);
    /* If this returns true, stop and start the wave. Then call prs_wave_apply_looping in any case. */
    bool prs_wave_repeat(prs_wave* wave, int32_t times);
    void prs_wave_apply_looping(const prs_wave* wave, const prs_openal* al);
    void prs_wave_last_loop(prs_wave* wave, const prs_openal* al);
    void prs_wave_play_until(prs_wave* wave, const prs_openal* al, float threshold);
    /* If this returns true, call Stop. */
    bool prs_wave_stop_value_reached(prs_wave* wave, float time);
    /* If these return true, call Stop and prs_wave_finish. */
    bool prs_wave_skip(prs_wave* wave, float delta_t);
    bool prs_wave_advance(prs_wave* wave, float delta_t);
    void prs_wave_finish(prs_wave* wave);
    /* If these return true, call OnTerminateOnce. Then playing in prs_wave_info, or prs_wave_is_terminated, is the
       answer. Not while prs_wave_wants_playing: it is neither stopped nor terminated. */
    bool prs_wave_poll_stopped(prs_wave* wave, const prs_openal* al);
    bool prs_wave_poll_terminated(prs_wave* wave, const prs_openal* al);
    bool prs_wave_is_terminated(prs_wave* wave);
    bool prs_wave_is_waiting(const prs_wave* wave);
    /* A WaveState. */
    uint8_t prs_wave_state(const prs_wave* wave);
    float prs_wave_offset_seconds(const prs_wave* wave, const prs_openal* al);
    void prs_wave_detach_reverb(const prs_wave* wave, const prs_openal* al);
    void prs_wave_set_volume(prs_wave* wave, const prs_openal* al, float volume, float frequency);
    void prs_wave_update_volume_adjust(prs_wave* wave, const prs_openal* al, const prs_sound* sound);
    void prs_wave_set_kind(prs_wave* wave, const prs_openal* al, const prs_sound* sound, int32_t kind);
    void prs_wave_set_position(prs_wave* wave, const prs_openal* al, const float (*position)[3],
                               const float (*velocity)[3]);
    void prs_wave_set_3d(prs_wave* wave, const prs_openal* al, bool is_3d);
    void prs_wave_set_accommodation(prs_wave* wave, const prs_openal* al, float accommodation);
    void prs_wave_enable_accommodation(prs_wave* wave, bool enable);
    void prs_wave_set_preview_mute(prs_wave* wave, const prs_openal* al, bool mute);
    void prs_wave_set_seek(prs_wave* wave, float seconds);
    /* What happened since the last call. 1: another volume, 2: a 3D wave is louder because it is played as 2D. */
    uint32_t prs_wave_take_volume_log(prs_wave* wave);

    /* --- Voice over net: VonBuffer.cpp and PoseidonOpenAL/Voice --- */

    typedef struct prs_jitter prs_jitter;
    prs_jitter* prs_jitter_new(int32_t capacity, int32_t frame_samples);
    void prs_jitter_free(prs_jitter* buffer);
    /* Returns a VoNJitterPush. */
    uint8_t prs_jitter_push(prs_jitter* buffer, uint64_t origin, const int16_t* pcm, int32_t samples);
    /* Returns the size of a frame, or 0. */
    int32_t prs_jitter_pull(prs_jitter* buffer, int16_t* out, int32_t max_samples);
    void prs_jitter_reset(prs_jitter* buffer);
    typedef struct prs_jitter_info
    {
        uint64_t next_origin;
        int32_t buffered;
        int32_t gaps;
        bool started;
    } prs_jitter_info;
    prs_jitter_info prs_jitter_get_info(const prs_jitter* buffer);

    /* VoNSpeakerOpenAL */
    typedef struct prs_speaker prs_speaker;
    prs_speaker* prs_speaker_new(void);
    void prs_speaker_free(prs_speaker* speaker);
    /* Returns 0, 1 if there is no source or 2 if there are no buffers. */
    uint8_t prs_speaker_init(prs_speaker* speaker, const prs_openal* al);
    /* Without a source, neither this one nor the others use OpenAL. */
    void prs_speaker_destroy(prs_speaker* speaker, const prs_openal* al);
    void prs_speaker_set_direct(prs_speaker* speaker, const prs_openal* al, bool direct);
    void prs_speaker_set_position(prs_speaker* speaker, const prs_openal* al, const float (*position)[3]);
    void prs_speaker_stop(prs_speaker* speaker, const prs_openal* al);
    /* Returns how many frames to queue at most. Then comes prs_speaker_end_feed. */
    size_t prs_speaker_begin_feed(prs_speaker* speaker, const prs_openal* al);
    void prs_speaker_queue(prs_speaker* speaker, const prs_openal* al, const int16_t (*frame)[320]);
    /* What to log, and the result. */
    typedef struct prs_speaker_events
    {
        int32_t recycle_error;
        int32_t queue_error;
        int32_t play_error;
        int32_t queued;
        uint32_t resumes; /* how many so far, or 0 if there was none now */
        bool started;
        bool drained;
        bool plays;
    } prs_speaker_events;
    prs_speaker_events prs_speaker_end_feed(prs_speaker* speaker, const prs_openal* al, bool fed);
    bool prs_speaker_is_active(const prs_speaker* speaker);
    float prs_speaker_level(const prs_speaker* speaker);
    uint32_t prs_speaker_source(const prs_speaker* speaker);

    /* VoNCaptureOpenAL */
    typedef struct prs_capture prs_capture;
    prs_capture* prs_capture_new(void);
    void prs_capture_free(prs_capture* capture);
    /* The name may be null. */
    bool prs_capture_open(prs_capture* capture, const prs_openal* al, const char* name, int32_t sample_rate,
                          int32_t buffer_samples);
    void prs_capture_close(prs_capture* capture, const prs_openal* al);
    void prs_capture_start(prs_capture* capture, const prs_openal* al);
    void prs_capture_stop(prs_capture* capture, const prs_openal* al);
    int32_t prs_capture_available(const prs_capture* capture, const prs_openal* al);
    int32_t prs_capture_read(prs_capture* capture, const prs_openal* al, int16_t* to, int32_t max_samples);
    typedef struct prs_capture_info
    {
        int32_t sample_rate;
        float peak;
        bool open;
        bool capturing;
    } prs_capture_info;
    prs_capture_info prs_capture_get_info(const prs_capture* capture);
    void prs_capture_devices(const prs_openal* al, prs_write_fn write, void* context);

    /* MicLoopbackOpenAL */
    typedef struct prs_loopback prs_loopback;
    prs_loopback* prs_loopback_new(void);
    void prs_loopback_free(prs_loopback* loopback);
    /* Returns 0, 1 if there is no source or 2 if there are no buffers. */
    uint8_t prs_loopback_open(prs_loopback* loopback, const prs_openal* al, int32_t rate);
    void prs_loopback_close(prs_loopback* loopback, const prs_openal* al);
    bool prs_loopback_is_open(const prs_loopback* loopback);
    /* Returns how many blocks to queue at most. Then comes prs_loopback_end_tick. */
    size_t prs_loopback_begin_tick(prs_loopback* loopback, const prs_openal* al);
    void prs_loopback_queue(prs_loopback* loopback, const prs_openal* al, const int16_t* samples, size_t count);
    void prs_loopback_end_tick(prs_loopback* loopback, const prs_openal* al);

#ifdef __cplusplus
}
#endif
