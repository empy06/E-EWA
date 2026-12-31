#pragma once

/* C interface of poseidon_net::message. Keep in step with engine/PoseidonRs/Ffi/src/net/message.rs.
 * Kinds, compressions and measures have the numbers of NetworkDataType, NetworkCompressionType and
 * NetworkMessageErrorType. */

#include <PoseidonRs/PoseidonRs.h>

#ifdef __cplusplus
extern "C"
{
#endif

    /* What a prs_message_value is, and which of its members say so. */
    enum prs_message_value_type
    {
        PRS_VALUE_BOOL,   /* number */
        PRS_VALUE_BYTE,   /* number */
        PRS_VALUE_INT,    /* number */
        PRS_VALUE_FLOAT,  /* real */
        PRS_VALUE_TIME,   /* number, in milliseconds */
        PRS_VALUE_TEXT,   /* data, up to a NUL */
        PRS_VALUE_VECTOR, /* data, 3 floats */
        PRS_VALUE_MATRIX, /* data, 9 floats: the axes x, y and z */
        PRS_VALUE_ID,     /* data, 2 ints */
        PRS_VALUE_BYTES,  /* data, and how many in size; so are the next three */
        PRS_VALUE_INTS,
        PRS_VALUE_FLOATS,
        PRS_VALUE_IDS,
        PRS_VALUE_COUNT, /* size: an array whose elements follow as values of their own */
        PRS_VALUE_DATA   /* size: kind, number: compression of the value that follows */
    };

    /* The values of a message in their order, with those of nested messages in between. */
    typedef struct prs_message_value
    {
        uint8_t type;
        uint8_t compression;
        uint32_t size;
        union
        {
            int32_t number;
            float real;
            const void* data;
        };
    } prs_message_value;

    enum prs_message_problem
    {
        PRS_PROBLEM_COMPRESSION, /* not supported for this value */
        PRS_PROBLEM_NOT_FINITE,  /* a number of a rotation */
        PRS_PROBLEM_TOO_SMALL,
        PRS_PROBLEM_TOO_LARGE
    };

    /* Called for all that is wrong, in its order, when the work is done. */
    typedef void (*prs_message_problem_fn)(int32_t problem, int32_t compression);

    /* The bytes are written at once at the end. */
    void prs_message_write(const prs_message_value* values, size_t count, prs_write_fn write, void* context,
                           prs_message_problem_fn problem);
    int32_t prs_message_size(const prs_message_value* values, size_t count, prs_message_problem_fn problem);

    typedef struct prs_message_item
    {
        uint8_t kind;
        uint8_t compression;
        uint16_t format; /* for nested messages, where in the list it is; UINT16_MAX if there is none */
    } prs_message_item;

    /* The size of all values of this item, or -1 if that depends on the value: then prs_message_size says it. */
    int32_t prs_message_item_size(prs_message_item item);

    /* Reads a message from *pos on. No string ends at or after *no_nul_from: SIZE_MAX if that is not known yet.
     * Keep it for the next call with the same data. The first format is its own, the others are those of nested ones;
     * ends[i] says where the items of format i end. read gets an array of uint32_t once. In it are for
     *   numbers:             their bits; vectors, matrices and ids have several (see above)
     *   text:                0 for none, or 1 and where it starts in data, or 2 or 3 and the number of a
     *                        name in table 0 or 1
     *   arrays of bytes:     how many, and where in data, or UINT32_MAX for zeros
     *   other arrays:        how many, and the elements; text and sentences end early after a text 0
     *   nested messages:     0 for none, or 1 and the values
     *   NDTData:             0 for none, or 1, kind, compression and the value. That is the number of the
     *                        format for nested messages */
    void prs_message_read(const uint8_t* data, size_t size, size_t* pos, size_t* no_nul_from,
                          const prs_message_item* items, const uint32_t* ends, size_t formats, prs_write_fn read,
                          void* context, prs_message_problem_fn problem);

    /* The kind of a single char, for prs_message_get. */
#define PRS_KIND_BYTE 17

    /* A single value that is not an array, like the words of prs_message_read. Those that cannot be read
     * do not change. */
    bool prs_message_get(const uint8_t* data, size_t size, size_t* pos, size_t* no_nul_from, uint8_t kind,
                         uint8_t compression, uint32_t* words, prs_message_problem_fn problem);

    typedef struct prs_message_field
    {
        uint8_t kind;
        uint8_t measure;
        uint16_t fields; /* how many of the next ones belong to this nested message */
        float coef;
    } prs_message_field;

    typedef struct prs_message_mistakes
    {
        uint32_t unexpected;      /* measures that do not exist for a kind */
        uint32_t not_implemented; /* kinds without any */
        uint32_t sizes;           /* arrays that should have the same size and do not */
    } prs_message_mistakes;

    /* The difference of two states of the first field, without its coef. The values are as for
     * prs_message_write, but there are none for sentences, NDTData and arrays of messages, except
     * magazines: a count and for each the ammunition, creator and id. The game does not use this: it still compares
     * single items, for which a call costs more than the comparison. */
    float prs_message_error(const prs_message_field* fields, size_t count, const prs_message_value* a, size_t size_a,
                            const prs_message_value* b, size_t size_b, float time, prs_message_mistakes* mistakes);

    /* Name number index of table 0 (NetStrings) or 1 (NetMoves), or null after the last one. */
    const char* prs_message_name(uint32_t table, size_t index);

    uint32_t prs_message_crc(const uint8_t* data, size_t size);

    /* EncodedMatrix3, which is rotation. A matrix is its three axes, up the second and direction the third. */
    void prs_rotation_encode(const float matrix[9], void* rotation, prs_message_problem_fn problem);
    void prs_rotation_decode(const void* rotation, float matrix[9]);

#ifdef __cplusplus
}
#endif
