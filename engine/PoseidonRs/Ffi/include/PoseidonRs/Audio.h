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

#ifdef __cplusplus
}
#endif
