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

    /* Finds an included file. Passes its contents to reply and returns true, or returns false if it does not
       exist. */
    typedef bool (*prs_open_fn)(void* context, const uint8_t* name, size_t name_size, prs_write_fn reply,
                                void* reply_context);

    /* Preprocess the text of the file name. write gets the output, also what there was before an error.
       Returns 0, or a PreprocessError; -1 for the limits that C++ does not have, and -2 for a failure for which C++
       has no reason (prNoError). relative_includes: also look next to the including file. */
    int32_t prs_preprocess(const uint8_t* name, size_t name_size, const uint8_t* data, size_t size,
                           bool relative_includes, prs_open_fn open, void* open_context, prs_write_fn write,
                           void* write_context);

#ifdef __cplusplus
}
#endif
