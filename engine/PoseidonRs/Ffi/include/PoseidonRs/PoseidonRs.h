#pragma once

/* C interface to the Rust port. Keep in step with engine/PoseidonRs/Ffi/src/lib.rs. */

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C"
{
#endif

    /* Receives output; may be called several times. */
    typedef void (*prs_write_fn)(void* context, const uint8_t* data, size_t size);

    /* Where an input stream ended up after a call. */
    typedef struct prs_stream_state
    {
        size_t pos;
        bool fail;
        bool eof;
    } prs_stream_state;

    /* Decode exactly dst_size bytes. On failure dst is left alone. state is always set. */
    bool prs_lzss_decode(uint8_t* dst, size_t dst_size, const uint8_t* src, size_t src_size, prs_stream_state* state);
    void prs_lzss_encode(const uint8_t* src, size_t src_size, prs_write_fn write, void* context);

#ifdef __cplusplus
}
#endif
