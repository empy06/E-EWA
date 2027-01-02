#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef void (*prs_addon_found_fn)(
    void* context,
    const uint8_t* name,
    size_t name_len,
    const uint8_t* prefix,
    size_t prefix_len);

bool prs_lock_field_is_locked(uint8_t cell, bool soldier);
uint8_t prs_lock_field_lock(uint8_t cell, bool soldier, bool lock);

float prs_file_cache_priority(void);
bool prs_file_cache_should_evict(int32_t size, int32_t max_size, size_t count, size_t max_files);

void prs_addon_registry_register(
    const uint8_t* name,
    size_t name_len,
    const uint8_t* prefix,
    size_t prefix_len);
bool prs_addon_registry_find(
    const uint8_t* name,
    size_t name_len,
    prs_addon_found_fn on_found,
    void* context);
void prs_addon_registry_clear(void);

#ifdef __cplusplus
}
#endif
