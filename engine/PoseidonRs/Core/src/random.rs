//! Deterministic RNG matching `engine/Random/{isaac.hpp, randomGen.hpp, randomGen.cpp}`.
//!
//! Includes [`Isaac32`] (`QTIsaac<8, u32>`), [`RandomTable`] (32,768-entry lookup table and
//! bit-interleaving seed combiners), [`RandomGenerator`], and free helpers operating on raw
//! `&[i16; TABLE_SIZE]` tables so C++ can retain its exact object layout across FFI.

/// Size of `RandomTable::_table` (always a power of two).
pub const TABLE_SIZE: usize = 32768;
const TABLE_MASK: i32 = (TABLE_SIZE - 1) as i32;

const ISAAC_ALPHA: usize = 8;
const ISAAC_N: usize = 1 << ISAAC_ALPHA;
const GOLDEN_RATIO: u32 = 0x9e37_79b9;

/// Exact port of `QTIsaac<8, UINT32>` from `engine/Random/isaac.hpp`.
pub struct Isaac32 {
    randcnt: u32,
    randrsl: [u32; ISAAC_N],
    randmem: [u32; ISAAC_N],
    randa: u32,
    randb: u32,
    randc: u32,
}

impl Isaac32 {
    /// Construct and seed with `(seed, 0, 0, nullptr)`, matching `RandomTable::RandomTable`.
    pub fn new(seed: u32) -> Self {
        let mut gen = Self {
            randcnt: 0,
            randrsl: [0; ISAAC_N],
            randmem: [0; ISAAC_N],
            randa: 0,
            randb: 0,
            randc: 0,
        };
        gen.srand(seed, 0, 0, None);
        gen
    }

    pub fn srand(&mut self, a: u32, b: u32, c: u32, s: Option<&[u32; ISAAC_N]>) {
        if let Some(src) = s {
            self.randrsl = *src;
        } else {
            self.randrsl = [0; ISAAC_N];
        }
        self.randa = a;
        self.randb = b;
        self.randc = c;
        self.randinit(true);
    }

    /// Return the next 32-bit pseudo-random word.
    #[inline]
    pub fn rand(&mut self) -> u32 {
        let prev = self.randcnt;
        self.randcnt = self.randcnt.wrapping_sub(1);
        if prev == 0 {
            self.isaac();
            self.randcnt = (ISAAC_N - 1) as u32;
        }
        self.randrsl[self.randcnt as usize]
    }

    #[inline]
    fn ind(mm: &[u32; ISAAC_N], x: u32) -> u32 {
        // C++: *(UINT32*)((byte*)mm + (x & ((N - 1) << 2)))
        mm[((x >> 2) as usize) & (ISAAC_N - 1)]
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn rngstep(
        mix: u32,
        a: &mut u32,
        b: &mut u32,
        mm: &mut [u32; ISAAC_N],
        m_idx: usize,
        m2_idx: usize,
        r: &mut [u32; ISAAC_N],
        r_idx: usize,
    ) {
        let x = mm[m_idx];
        *a = (*a ^ mix).wrapping_add(mm[m2_idx]);
        let y = Self::ind(mm, x).wrapping_add(*a).wrapping_add(*b);
        mm[m_idx] = y;
        let new_b = Self::ind(mm, y >> ISAAC_ALPHA).wrapping_add(x);
        *b = new_b;
        r[r_idx] = new_b;
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn shuffle(
        a: &mut u32,
        b: &mut u32,
        c: &mut u32,
        d: &mut u32,
        e: &mut u32,
        f: &mut u32,
        g: &mut u32,
        h: &mut u32,
    ) {
        *a ^= *b << 11;
        *d = d.wrapping_add(*a);
        *b = b.wrapping_add(*c);
        *b ^= *c >> 2;
        *e = e.wrapping_add(*b);
        *c = c.wrapping_add(*d);
        *c ^= *d << 8;
        *f = f.wrapping_add(*c);
        *d = d.wrapping_add(*e);
        *d ^= *e >> 16;
        *g = g.wrapping_add(*d);
        *e = e.wrapping_add(*f);
        *e ^= *f << 10;
        *h = h.wrapping_add(*e);
        *f = f.wrapping_add(*g);
        *f ^= *g >> 4;
        *a = a.wrapping_add(*f);
        *g = g.wrapping_add(*h);
        *g ^= *h << 8;
        *b = b.wrapping_add(*g);
        *h = h.wrapping_add(*a);
        *h ^= *a >> 9;
        *c = c.wrapping_add(*h);
        *a = a.wrapping_add(*b);
    }

    fn randinit(&mut self, use_seed: bool) {
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h) = (
            GOLDEN_RATIO,
            GOLDEN_RATIO,
            GOLDEN_RATIO,
            GOLDEN_RATIO,
            GOLDEN_RATIO,
            GOLDEN_RATIO,
            GOLDEN_RATIO,
            GOLDEN_RATIO,
        );

        if !use_seed {
            self.randa = 0;
            self.randb = 0;
            self.randc = 0;
        }

        for _ in 0..4 {
            Self::shuffle(&mut a, &mut b, &mut c, &mut d, &mut e, &mut f, &mut g, &mut h);
        }

        if use_seed {
            for i in (0..ISAAC_N).step_by(8) {
                a = a.wrapping_add(self.randrsl[i]);
                b = b.wrapping_add(self.randrsl[i + 1]);
                c = c.wrapping_add(self.randrsl[i + 2]);
                d = d.wrapping_add(self.randrsl[i + 3]);
                e = e.wrapping_add(self.randrsl[i + 4]);
                f = f.wrapping_add(self.randrsl[i + 5]);
                g = g.wrapping_add(self.randrsl[i + 6]);
                h = h.wrapping_add(self.randrsl[i + 7]);

                Self::shuffle(&mut a, &mut b, &mut c, &mut d, &mut e, &mut f, &mut g, &mut h);

                self.randmem[i] = a;
                self.randmem[i + 1] = b;
                self.randmem[i + 2] = c;
                self.randmem[i + 3] = d;
                self.randmem[i + 4] = e;
                self.randmem[i + 5] = f;
                self.randmem[i + 6] = g;
                self.randmem[i + 7] = h;
            }

            for i in (0..ISAAC_N).step_by(8) {
                a = a.wrapping_add(self.randmem[i]);
                b = b.wrapping_add(self.randmem[i + 1]);
                c = c.wrapping_add(self.randmem[i + 2]);
                d = d.wrapping_add(self.randmem[i + 3]);
                e = e.wrapping_add(self.randmem[i + 4]);
                f = f.wrapping_add(self.randmem[i + 5]);
                g = g.wrapping_add(self.randmem[i + 6]);
                h = h.wrapping_add(self.randmem[i + 7]);

                Self::shuffle(&mut a, &mut b, &mut c, &mut d, &mut e, &mut f, &mut g, &mut h);

                self.randmem[i] = a;
                self.randmem[i + 1] = b;
                self.randmem[i + 2] = c;
                self.randmem[i + 3] = d;
                self.randmem[i + 4] = e;
                self.randmem[i + 5] = f;
                self.randmem[i + 6] = g;
                self.randmem[i + 7] = h;
            }
        } else {
            Self::shuffle(&mut a, &mut b, &mut c, &mut d, &mut e, &mut f, &mut g, &mut h);
            // DIVERGENCE: C++ uses uninitialised loop index `i` in the unused `bUseSeed == false` branch.
            // We always call with `use_seed == true`; index 0 keeps this branch safe if ever used.
            self.randmem[0] = a;
            self.randmem[1] = b;
            self.randmem[2] = c;
            self.randmem[3] = d;
            self.randmem[4] = e;
            self.randmem[5] = f;
            self.randmem[6] = g;
            self.randmem[7] = h;
        }

        self.isaac();
        self.randcnt = ISAAC_N as u32;
    }

    fn isaac(&mut self) {
        let mut a = self.randa;
        self.randc = self.randc.wrapping_add(1);
        let mut b = self.randb.wrapping_add(self.randc);

        let half = ISAAC_N / 2;
        let mut m_idx = 0usize;
        let mut m2_idx = half;
        let mut r_idx = 0usize;

        while m_idx < half {
            Self::rngstep(
                a << 13,
                &mut a,
                &mut b,
                &mut self.randmem,
                m_idx,
                m2_idx,
                &mut self.randrsl,
                r_idx,
            );
            m_idx += 1;
            m2_idx += 1;
            r_idx += 1;
            Self::rngstep(
                a >> 6,
                &mut a,
                &mut b,
                &mut self.randmem,
                m_idx,
                m2_idx,
                &mut self.randrsl,
                r_idx,
            );
            m_idx += 1;
            m2_idx += 1;
            r_idx += 1;
            Self::rngstep(
                a << 2,
                &mut a,
                &mut b,
                &mut self.randmem,
                m_idx,
                m2_idx,
                &mut self.randrsl,
                r_idx,
            );
            m_idx += 1;
            m2_idx += 1;
            r_idx += 1;
            Self::rngstep(
                a >> 16,
                &mut a,
                &mut b,
                &mut self.randmem,
                m_idx,
                m2_idx,
                &mut self.randrsl,
                r_idx,
            );
            m_idx += 1;
            m2_idx += 1;
            r_idx += 1;
        }

        m2_idx = 0;
        while m2_idx < half {
            Self::rngstep(
                a << 13,
                &mut a,
                &mut b,
                &mut self.randmem,
                m_idx,
                m2_idx,
                &mut self.randrsl,
                r_idx,
            );
            m_idx += 1;
            m2_idx += 1;
            r_idx += 1;
            Self::rngstep(
                a >> 6,
                &mut a,
                &mut b,
                &mut self.randmem,
                m_idx,
                m2_idx,
                &mut self.randrsl,
                r_idx,
            );
            m_idx += 1;
            m2_idx += 1;
            r_idx += 1;
            Self::rngstep(
                a << 2,
                &mut a,
                &mut b,
                &mut self.randmem,
                m_idx,
                m2_idx,
                &mut self.randrsl,
                r_idx,
            );
            m_idx += 1;
            m2_idx += 1;
            r_idx += 1;
            Self::rngstep(
                a >> 16,
                &mut a,
                &mut b,
                &mut self.randmem,
                m_idx,
                m2_idx,
                &mut self.randrsl,
                r_idx,
            );
            m_idx += 1;
            m2_idx += 1;
            r_idx += 1;
        }

        self.randb = b;
        self.randa = a;
    }
}

/// Fill a `RandomTable` backing slice using `QTIsaac<8, UINT32>` seeded with `seed`.
pub fn fill_table(seed: i32, out: &mut [i16]) {
    let mut gen = Isaac32::new(seed as u32);
    for slot in out.iter_mut() {
        *slot = (gen.rand() & (TABLE_MASK as u32)) as i16;
    }
}

/// `RandomTable::operator()(int i)` on a raw table slice.
#[inline]
pub fn table_get(table: &[i16; TABLE_SIZE], i: i32) -> i32 {
    i32::from(table[(i & TABLE_MASK) as usize])
}

/// `RandomTable::Seed(int x, int z, int y)` — 4 bits interleaved per coordinate (12 bits total).
#[inline]
pub fn table_seed3(table: &[i16; TABLE_SIZE], x: i32, z: i32, y: i32) -> i32 {
    let mut x = table_get(table, x);
    let mut z = table_get(table, z);
    let mut y = table_get(table, y);
    let mut xz = 0i32;

    for _ in 0..4 {
        xz = (xz << 1) | (x & 1);
        x >>= 1;
        xz = (xz << 1) | (z & 1);
        z >>= 1;
        xz = (xz << 1) | (y & 1);
        y >>= 1;
    }
    xz
}

/// `RandomTable::Seed(int x, int z)` — 6 bits interleaved per coordinate (12 bits total).
#[inline]
pub fn table_seed2(table: &[i16; TABLE_SIZE], x: i32, z: i32) -> i32 {
    let mut x = table_get(table, x);
    let mut z = table_get(table, z);
    let mut xz = 0i32;

    for _ in 0..6 {
        xz = (xz << 1) | (x & 1);
        x >>= 1;
        xz = (xz << 1) | (z & 1);
        z >>= 1;
    }
    xz
}

/// `RandomTable::SeedRef(int x, int z)` — identical algorithm to [`table_seed2`].
#[inline]
pub fn table_seed2_ref(table: &[i16; TABLE_SIZE], x: i32, z: i32) -> i32 {
    table_seed2(table, x, z)
}

/// `RandomGenerator::RandomValue(int seed)` on raw tables.
#[inline]
pub fn value_seeded(
    seed_table: &[i16; TABLE_SIZE],
    value_table: &[i16; TABLE_SIZE],
    seed: i32,
) -> f32 {
    let idx = table_get(seed_table, seed);
    let raw = table_get(value_table, idx);
    (f64::from(raw) * (1.0_f64 / TABLE_SIZE as f64)) as f32
}

/// `RandomGenerator::RandomValue()` on a raw value table and mutable seed cursor.
#[inline]
pub fn value_next(value_table: &[i16; TABLE_SIZE], seed: &mut i32) -> f32 {
    let cur = *seed;
    // DIVERGENCE: C++ signed post-increment `_seed++` is UB on INT_MAX; wrap in two's complement.
    *seed = cur.wrapping_add(1);
    let raw = table_get(value_table, cur);
    (f64::from(raw) * (1.0_f64 / TABLE_SIZE as f64)) as f32
}

/// `RandomGenerator::Gauss(float min, float mid, float max)` on a raw value table.
#[inline]
pub fn gauss(value_table: &[i16; TABLE_SIZE], seed: &mut i32, min: f32, mid: f32, max: f32) -> f32 {
    let r0 = value_next(value_table, seed);
    let r1 = value_next(value_table, seed);
    let r2 = value_next(value_table, seed);
    let r3 = value_next(value_table, seed);
    // Match C++: sum in float, multiply by double 0.25, narrow back to float.
    let sum = ((r0 + r1) + r2) + r3;
    let g = (f64::from(sum) * 0.25_f64) as f32;
    if f64::from(g) < 0.5_f64 {
        let coef = g * 2.0_f32;
        min + (mid - min) * coef
    } else {
        let coef = g * 2.0_f32 - 1.0_f32;
        mid + (max - mid) * coef
    }
}

/// `RandomGenerator::PlusMinus(float a, float b)` on a raw value table.
#[inline]
pub fn plus_minus(value_table: &[i16; TABLE_SIZE], seed: &mut i32, a: f32, b: f32) -> f32 {
    let r = value_next(value_table, seed);
    (a - b) + (2.0_f32 * b) * r
}

/// Port of `RandomTable` from `engine/Random/randomGen.hpp`.
pub struct RandomTable {
    table: Box<[i16; TABLE_SIZE]>,
}

impl RandomTable {
    pub fn new(seed: i32) -> Self {
        let mut table = Box::new([0i16; TABLE_SIZE]);
        fill_table(seed, table.as_mut());
        Self { table }
    }

    #[inline]
    pub fn as_array(&self) -> &[i16; TABLE_SIZE] {
        &self.table
    }

    #[inline]
    pub fn get(&self, i: i32) -> i32 {
        table_get(&self.table, i)
    }

    #[inline]
    pub fn seed2(&self, x: i32, z: i32) -> i32 {
        table_seed2(&self.table, x, z)
    }

    #[inline]
    pub fn seed2_ref(&self, x: i32, z: i32) -> i32 {
        table_seed2_ref(&self.table, x, z)
    }

    #[inline]
    pub fn seed3(&self, x: i32, z: i32, y: i32) -> i32 {
        table_seed3(&self.table, x, z, y)
    }
}

/// Port of `RandomGenerator` from `engine/Random/randomGen.hpp`.
pub struct RandomGenerator {
    seed: i32,
    seed_table: RandomTable,
    value_table: RandomTable,
}

impl RandomGenerator {
    pub fn new(seed1: i32, seed2: i32) -> Self {
        Self {
            seed: seed2,
            seed_table: RandomTable::new(seed1),
            value_table: RandomTable::new(120),
        }
    }

    #[inline]
    pub fn set_seed(&mut self, seed: i32) {
        self.seed = seed;
    }

    #[inline]
    pub fn get_seed2(&self, x: i32, z: i32) -> i32 {
        self.seed_table.seed2(x, z)
    }

    #[inline]
    pub fn get_seed2_ref(&self, x: i32, z: i32) -> i32 {
        self.seed_table.seed2_ref(x, z)
    }

    #[inline]
    pub fn get_seed3(&self, x: i32, z: i32, y: i32) -> i32 {
        self.seed_table.seed3(x, z, y)
    }

    #[inline]
    pub fn random_value_seeded(&self, seed: i32) -> f32 {
        value_seeded(self.seed_table.as_array(), self.value_table.as_array(), seed)
    }

    #[inline]
    pub fn random_value(&mut self) -> f32 {
        value_next(self.value_table.as_array(), &mut self.seed)
    }

    #[inline]
    pub fn gauss(&mut self, min: f32, mid: f32, max: f32) -> f32 {
        gauss(self.value_table.as_array(), &mut self.seed, min, mid, max)
    }

    #[inline]
    pub fn plus_minus(&mut self, a: f32, b: f32) -> f32 {
        plus_minus(self.value_table.as_array(), &mut self.seed, a, b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isaac_deterministic_and_seeded() {
        let mut a = Isaac32::new(1);
        let mut b = Isaac32::new(1);
        let mut c = Isaac32::new(2);
        let seq_a: Vec<u32> = (0..300).map(|_| a.rand()).collect();
        let seq_b: Vec<u32> = (0..300).map(|_| b.rand()).collect();
        let seq_c: Vec<u32> = (0..300).map(|_| c.rand()).collect();
        assert_eq!(seq_a, seq_b);
        assert_ne!(seq_a, seq_c);
    }

    #[test]
    fn table_range_wrapping_and_seeds() {
        let t = RandomTable::new(42);
        let t_same = RandomTable::new(42);
        for i in
            [0, 1, 100, TABLE_SIZE as i32, TABLE_SIZE as i32 * 2, -1, -12345, i32::MIN, i32::MAX]
        {
            let v = t.get(i);
            assert!((0..TABLE_SIZE as i32).contains(&v));
            assert_eq!(v, t_same.get(i));
            assert_eq!(v, t.get(i & TABLE_MASK));
        }

        for &(x, z) in &[(0, 0), (1, 2), (-5, 17), (1000, -999), (i32::MIN, i32::MAX)] {
            let s2 = t.seed2(x, z);
            assert_eq!(s2, t.seed2_ref(x, z));
            assert!((0..4096).contains(&s2));
        }
        for &(x, z, y) in &[(0, 0, 0), (1, 2, 3), (-1, -2, -3), (i32::MIN, 0, i32::MAX)] {
            let s3 = t.seed3(x, z, y);
            assert!((0..4096).contains(&s3));
        }
    }

    #[test]
    fn generator_values_ranges_and_seed_wrap() {
        let mut g = RandomGenerator::new(10, 20);
        for s in [0, 1, -1, 12345, i32::MAX, i32::MIN] {
            let v = g.random_value_seeded(s);
            assert!((0.0..1.0).contains(&v));
        }
        g.set_seed(i32::MAX);
        let v1 = g.random_value();
        let v2 = g.random_value();
        assert!((0.0..1.0).contains(&v1));
        assert!((0.0..1.0).contains(&v2));

        let gv = g.gauss(2.0, 5.0, 10.0);
        assert!((2.0..=10.0).contains(&gv));

        let pm = g.plus_minus(10.0, 3.0);
        assert!((7.0..=13.0).contains(&pm));
    }
}
