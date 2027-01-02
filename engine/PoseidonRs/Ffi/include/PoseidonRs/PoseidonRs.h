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

    /* A QIStream: its whole buffer and its state, which the call updates. See Poseidon::Rust::Stream. */
    typedef struct prs_stream
    {
        const uint8_t* data;
        size_t size;
        size_t pos;
        bool fail;
        bool eof;
    } prs_stream;

    /* Functions whose write gets a "reply" send it in one piece, for Poseidon::Rust::Reply. */

    /* Decode exactly dst_size bytes. On failure dst is left alone. */
    bool prs_lzss_decode(uint8_t* dst, size_t dst_size, prs_stream* stream);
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

    /* Code pages are numbers of the Codepage enum. */
    int32_t prs_codepage_of_unlisted_language(const uint8_t* name, size_t size);
    int32_t prs_codepage_select(const uint8_t* text, size_t size, int32_t preferred);
    void prs_codepage_transcode(const uint8_t* text, size_t size, int32_t from, prs_write_fn write, void* context);
    void prs_codepage_decode(const uint8_t* text, size_t size, int32_t preferred, prs_write_fn write, void* context);

    void prs_csv_cell(prs_stream* stream, prs_write_fn write, void* context);
    /* Reply: the cells. Returns false at the end of the stream. */
    bool prs_csv_row(prs_stream* stream, prs_write_fn write, void* context);

    /* Reply: see ParseFXY. */
    void prs_font_parse(prs_stream* stream, const uint8_t* name, size_t name_size, prs_write_fn write, void* context);
    int32_t prs_font_bucket_pixel_size(float ideal);

    typedef struct prs_paa_info_t
    {
        uint16_t magic;
        uint16_t width;
        uint16_t height;
        uint16_t palette_colors;
        int32_t mipmap_count;
        bool has_transparent_blocks;
    } prs_paa_info_t;

    prs_paa_info_t prs_paa_info(const uint8_t* data, size_t size);
    /* write gets RGBA pixels, or nothing if they are unusable. The size can be known even then; otherwise it is 0. */
    void prs_paa_decode(const uint8_t* data, size_t size, bool is_paa, size_t level, int32_t* width, int32_t* height,
                        prs_write_fn write, void* context);
    /* write gets a PAA file. magic is its first two bytes and selects the format. */
    bool prs_paa_encode(const uint8_t* rgba, size_t size, size_t width, size_t height, uint16_t magic,
                        prs_write_fn write, void* context);
    /* dxt is 1, 3 or 5. */
    void prs_dxt_compress(const uint8_t* rgba, size_t width, size_t height, int32_t dxt, prs_write_fn write,
                          void* context);

    /* kind is one of AlphaStats::Kind; clear, opaque and partial are percentages. */
    typedef struct prs_alpha_stats
    {
        int32_t kind;
        int32_t min;
        int32_t max;
        int32_t mean;
        double clear;
        double opaque;
        double partial;
    } prs_alpha_stats;

    prs_alpha_stats prs_alpha_classify(const uint8_t* rgba, size_t size, double partial_threshold,
                                       double clear_threshold);

    /* Reply: also what was read before a failure. standard: treat a short read like std::istream. */
    bool prs_rtm_header(prs_stream* stream, bool standard, prs_write_fn write, void* context);
    bool prs_rtm_phases(prs_stream* stream, bool standard, size_t bones, size_t phases, prs_write_fn write,
                        void* context);

    /* Where the samples are in a file. delta_pack is 0, 4 or 8, or anything else that a WSS file says. */
    typedef struct prs_wave_data
    {
        uint32_t offset;
        uint32_t size;
        uint32_t samples; /* from the 'fact' chunk of a WAV file */
        int32_t delta_pack;
    } prs_wave_data;

    /* format is a WAVEFORMATEX. */
    bool prs_wav_format(const uint8_t* data, size_t size, void* format);
    bool prs_wav_data(const uint8_t* data, size_t size, prs_wave_data* found);
    bool prs_wss_open(const uint8_t* data, size_t size, void* format, prs_wave_data* found);
    /* Unpack size bytes with 8 or 4 bits for each sample, continuing from the running total total. Returns the new
       total. dst may be null. */
    int32_t prs_delta_unpack(int32_t bits, const uint8_t* src, size_t size, int16_t* dst, int32_t total);

    /* Reply: see WrpReader::Load; only sent if there is no error. Returns the error, a constant, or null. */
    const char* prs_wrp_read(prs_stream* stream, prs_write_fn write, void* context);

    /* Looks at the first 8 bytes. Returns 0 if the format is supported, otherwise: 2 shorter than 4 bytes,
       3 shorter than 8 bytes, 4 unsupported MLOD version, 5 unsupported ODOL version, 6 unknown signature,
       7 unknown signature without a printable character. */
    int32_t prs_p3d_detect(const uint8_t* data, size_t size);
    /* Reply: see LoadModel in RustModel.cpp. On failure write gets a message. */
    bool prs_p3d_load(bool is_odol, const uint8_t* data, size_t size, prs_write_fn write, void* context);

    /* Paths are null-terminated; null counts as an empty path. mode: 'r' read, 'w' write to an empty file,
       '+' write over what is there, 'a' append. Returns a HANDLE, or on Linux a file descriptor; -1 on failure. */
    intptr_t prs_fs_open(const char* path, char mode);
    int32_t prs_fs_open_file_size(intptr_t handle);
    bool prs_fs_exists(const char* path);
    bool prs_fs_resolve(const char* path, prs_write_fn write, void* context);
    /* Reply: see DirScanner::First. */
    void prs_fs_scan(const char* dir, const char* extension, prs_write_fn write, void* context);
    /* Reply: see ListDirectoryEntriesUtf8. */
    void prs_fs_list(const char* dir, prs_write_fn write, void* context);
    bool prs_fs_is_file(const char* path);
    void prs_fs_read(const char* path, prs_write_fn write, void* context);
    bool prs_fs_write(const char* path, const uint8_t* data, size_t size);
    bool prs_fs_create_dir(const char* path);
    bool prs_fs_copy(const char* from, const char* to, bool fail_if_exists);
    bool prs_fs_repair_permissions(const char* path);
    void prs_fs_delete_tree(const char* path, bool delete_self);

    /* Decodes data with a cipher that C++ has registered. */
    typedef bool (*prs_decode_fn)(void* context, const uint8_t* cipher, size_t cipher_size, const uint8_t* data,
                                  size_t size, uint8_t* plain, size_t plain_size);

    /* Reads the start of an open file; 0 counts as an empty one. Returns false if the bank cannot be used.
       Reply: see QFBank::Load. */
    bool prs_pbo_headers(intptr_t handle, prs_decode_fn decode, void* decode_context, prs_write_fn write,
                         void* write_context);
    bool prs_xor1024_decode(const uint8_t* data, size_t size, size_t plain_size, prs_write_fn write, void* context);
    void prs_xor1024_encode(const uint8_t* data, size_t size, prs_write_fn write, void* context);

    typedef struct prs_strings prs_strings;

    typedef struct prs_language
    {
        const char* name;
        int32_t codepage;
    } prs_language;

    /* What string tables need: files, the language to read, and all languages with their code pages. */
    typedef struct prs_strings_host
    {
        bool (*exists)(const uint8_t* path, size_t size);
        void (*read)(const uint8_t* path, size_t size, prs_write_fn reply, void* reply_context);
        /* The names in a folder, each with a null at its end. */
        void (*list)(const uint8_t* dir, size_t size, prs_write_fn reply, void* reply_context);
        const char* language;
        const prs_language* languages;
        size_t language_count;
    } prs_strings_host;

    prs_strings* prs_strings_new(void);
    void prs_strings_free(prs_strings* strings);
    void prs_strings_clear(const prs_strings* strings);
    /* layer: 0 global, 1 campaign, 2 mission. */
    void prs_strings_load(const prs_strings* strings, const prs_strings_host* host, int32_t layer, const char* path,
                          bool init);
    /* Reads everything again if this is not the language of host, which stays the caller's to change. */
    void prs_strings_set_language(const prs_strings* strings, const prs_strings_host* host, const char* language);
    /* Returns -1 if there is no such key. */
    int32_t prs_strings_register(const prs_strings* strings, const char* key);
    bool prs_strings_get(const prs_strings* strings, const char* key, prs_write_fn write, void* context);
    bool prs_strings_registered(const prs_strings* strings, int32_t id, prs_write_fn write, void* context);
    bool prs_strings_get_from_file(const prs_strings_host* host, const char* path, const char* key,
                                   prs_write_fn write, void* context);

    typedef struct prs_evaluator
    {
        float (*evaluate_float)(const uint8_t* expression, size_t size);
        void (*evaluate_string)(const uint8_t* expression, size_t size, prs_write_fn reply, void* reply_context);
        void (*execute)(const uint8_t* statement, size_t size);
        void (*set_constant)(const uint8_t* name, size_t size, float value);
    } prs_evaluator;

    /* access: the ParamAccessMode of the file. Reply: see RustConfig in ParamFileParse.cpp. */
    void prs_config_parse(prs_stream* stream, const char* name, int32_t access, const prs_evaluator* evaluator,
                          prs_write_fn write, void* context);
    void prs_config_parse_plain(prs_stream* stream, prs_write_fn write, void* context);
    /* Returns a SerializeBinStream::ErrorCode. The reply has what could be read, and
       keeps the name if the file has none. */
    int32_t prs_config_load(prs_stream* stream, const char* name, int32_t access, prs_write_fn write, void* context);

    /* Deterministic RNG matching engine/Random/{isaac.hpp, randomGen.*}. Tables hold 32768 int16_t entries. */
    void prs_random_table_fill(int32_t seed, int16_t* out, size_t len);
    int32_t prs_random_table_seed2(const int16_t* table, int32_t x, int32_t z);
    int32_t prs_random_table_seed2_ref(const int16_t* table, int32_t x, int32_t z);
    int32_t prs_random_table_seed3(const int16_t* table, int32_t x, int32_t z, int32_t y);
    float prs_random_value_seeded(const int16_t* seed_table, const int16_t* value_table, int32_t seed);
    float prs_random_value_next(const int16_t* value_table, int32_t* seed);
    float prs_random_gauss(const int16_t* value_table, int32_t* seed, float min, float mid, float max);
    float prs_random_plus_minus(const int16_t* value_table, int32_t* seed, float a, float b);

#ifdef __cplusplus
}
#endif
