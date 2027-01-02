#include <Random/randomGen.hpp>
#include <Poseidon/Foundation/Framework/AppFrame.hpp>

#if POSEIDON_USE_RUST
#include <PoseidonRs/PoseidonRs.h>
#else
#include <Random/isaac.hpp>
#endif

// `DWORD` for the `GlobalTickCount` extern below: on Linux it's
// typedef'd in `platform.hpp`'s Linux branch; on Windows it comes
// from `<windows.h>` via `win.h` (which also undefs GDI macros
// like `DrawText` / `GetObject` that would otherwise pollute
// engine method names).
#ifdef _WIN32
#include <Poseidon/Foundation/Common/Win.h>
#endif

float RandomGenerator::RandomValue(int seed) const
{
#if POSEIDON_USE_RUST
    return prs_random_value_seeded(_seedTable.RawTable(), _valueTable.RawTable(), seed);
#else
    return _valueTable(_seedTable(seed)) * (1.0 / static_cast<double>(RandomTable::Size));
#endif
}

float RandomGenerator::RandomValue() const
{
#if POSEIDON_USE_RUST
    return prs_random_value_next(_valueTable.RawTable(), &_seed);
#else
    return _valueTable(_seed++) * (1.0 / static_cast<double>(RandomTable::Size));
#endif
}

int RandomTable::Seed(int x, int z, int y) const
{
#if POSEIDON_USE_RUST
    return prs_random_table_seed3(_table, x, z, y);
#else
    // make x, z out of order
    const int mask = Size - 1;
    x = _table[x & mask];
    z = _table[z & mask];
    y = _table[y & mask];
    // bitwise interleave x, z, and y
    int xz = 0;
    // only 12 bits is significant
    xz <<= 1, xz |= x & 1, x >>= 1;
    xz <<= 1, xz |= z & 1, z >>= 1;
    xz <<= 1, xz |= y & 1, y >>= 1;

    xz <<= 1, xz |= x & 1, x >>= 1;
    xz <<= 1, xz |= z & 1, z >>= 1;
    xz <<= 1, xz |= y & 1, y >>= 1;

    xz <<= 1, xz |= x & 1, x >>= 1;
    xz <<= 1, xz |= z & 1, z >>= 1;
    xz <<= 1, xz |= y & 1, y >>= 1;

    xz <<= 1, xz |= x & 1, x >>= 1;
    xz <<= 1, xz |= z & 1, z >>= 1;
    xz <<= 1, xz |= y & 1, y >>= 1;
    return xz;
#endif
}

int RandomTable::Seed(int x, int z) const
{
#if POSEIDON_USE_RUST
    return prs_random_table_seed2(_table, x, z);
#else
    // make x, z out of order
    enum
    {
        mask = Size - 1
    };
    // bitwise interleave x and z
    int xz = 0;
    // only 12 bits is significant
    x = _table[x & mask];
    z = _table[z & mask];

    xz <<= 1, xz |= x & 1, x >>= 1;
    xz <<= 1, xz |= z & 1, z >>= 1;

    xz <<= 1, xz |= x & 1, x >>= 1;
    xz <<= 1, xz |= z & 1, z >>= 1;

    xz <<= 1, xz |= x & 1, x >>= 1;
    xz <<= 1, xz |= z & 1, z >>= 1;

    xz <<= 1, xz |= x & 1, x >>= 1;
    xz <<= 1, xz |= z & 1, z >>= 1;

    xz <<= 1, xz |= x & 1, x >>= 1;
    xz <<= 1, xz |= z & 1, z >>= 1;

    xz <<= 1, xz |= x & 1, x >>= 1;
    xz <<= 1, xz |= z & 1, z >>= 1;

    return xz;
#endif
}

int RandomTable::SeedRef(int x, int z) const
{
#if POSEIDON_USE_RUST
    return prs_random_table_seed2_ref(_table, x, z);
#else
    // slow reference implementation
    // make x, z out of order
    enum
    {
        mask = Size - 1
    };
    // bitwise interleave x and z
    int xz = 0;
    // only 12 bits is significant
    x = _table[x & mask];
    z = _table[z & mask];

    for (int i = 0; i < 6; i++)
    {
        xz <<= 1, xz |= x & 1, x >>= 1;
        xz <<= 1, xz |= z & 1, z >>= 1;
    }

    return xz;
#endif
}

const int A = 48271;
const int M = 0x7fffffff;
const int Q = M / A;
const int R = M % A;

[[maybe_unused]] static int RandomInt(int& seed)
{
    seed &= M; // make seed positive
    int seedDivQ = seed / Q;
    int seedModQ = seed - seedDivQ * Q;

    // seed = A * ( seed % Q ) - R * ( seed / Q );
    seed = A * seedDivQ - R * seedModQ;

    seed &= M; // make seed positive
    return seed;
}

struct RandomOrder
{
    int index;
    int value;
};

[[maybe_unused]] static int CmpRandomOrder(const void* o0, const void* o1)
{
    const RandomOrder* r0 = static_cast<const RandomOrder*>(o0);
    const RandomOrder* r1 = static_cast<const RandomOrder*>(o1);
    return r0->value - r1->value;
}

RandomTable::RandomTable(int seed)
{
#if POSEIDON_USE_RUST
    prs_random_table_fill(seed, _table, Size);
#else
    QTIsaac<> gen;
    gen.srand(seed);
    for (int i = 0; i < Size; i++)
    {
        _table[i] = gen.rand() & (Size - 1);
    }
#endif
}

// Seeded construction yields a reproducible generator, e.g. for landscape bumps.
RandomGenerator::RandomGenerator(int seed1, int seed2) : _seed(seed2), _seedTable(seed1), _valueTable(120) {}

RandomGenerator::RandomGenerator() : _seed(Poseidon::Foundation::GlobalTickCount() + 3256), _seedTable(Poseidon::Foundation::GlobalTickCount()), _valueTable(120) {}

float RandomGenerator::Gauss(float min, float mid, float max) const
{
#if POSEIDON_USE_RUST
    return prs_random_gauss(_valueTable.RawTable(), &_seed, min, mid, max);
#else
    float gauss = (RandomValue() + RandomValue() + RandomValue() + RandomValue()) * 0.25;
    float delay = 0;
    if (gauss < 0.5)
    {
        float coef = gauss * 2;
        delay = min + (mid - min) * coef;
    }
    else
    {
        float coef = gauss * 2 - 1;
        delay = mid + (max - mid) * coef;
    }
    return delay;
#endif
}

float RandomGenerator::PlusMinus(float a, float b) const
{
#if POSEIDON_USE_RUST
    return prs_random_plus_minus(_valueTable.RawTable(), &_seed, a, b);
#else
    return a - b + 2.0f * b * RandomValue();
#endif
}
