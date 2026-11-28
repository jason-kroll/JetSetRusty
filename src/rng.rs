//! Safe-Rust vendoring of glibc's `rand()`/`srand()` (the TYPE_3
//! additive-feedback generator from glibc's stdlib/random_r.c), so the crate
//! needs no libc FFI at all. Replay determinism depends on producing exactly
//! libc's sequence for a given seed; the test below pins reference vectors
//! captured from the real libc rand() (glibc 2.36, x86-64).

// glibc random_r.c: TYPE_3 has degree 31, separation 3.
const DEG: usize = 31;
const SEP: usize = 3;

pub(crate) struct GlibcRand {
    state: [i32; DEG],
    f: usize, // fptr
    r: usize, // rptr
}

impl GlibcRand {
    // glibc treats rand() before srand() as srand(1).
    pub(crate) fn new() -> Self {
        let mut r = GlibcRand {
            state: [0; DEG],
            f: SEP,
            r: 0,
        };
        r.srand(1);
        r
    }

    pub(crate) fn srand(&mut self, seed: u32) {
        // state[0] = seed == 0 ? 1 : seed, reinterpreted as int32 with C's
        // wrapping unsigned->signed semantics (from_ne_bytes is bit-exact).
        let mut word: i32 = if seed == 0 {
            1
        } else {
            i32::from_ne_bytes(seed.to_ne_bytes())
        };
        self.state[0] = word;
        for slot in self.state[1..].iter_mut() {
            // Schrage's trick for (16807 * word) mod 2147483647, computed in
            // i64 and truncated back to i32 exactly like glibc's int32_t word
            // (C's / and % truncate toward zero, as does Rust's).
            let w = i64::from(word);
            let hi = w / 127_773;
            let lo = w % 127_773;
            let mut next = 16807 * lo - 2836 * hi;
            if next < 0 {
                next += 2_147_483_647;
            }
            // Truncate to the low 32 bits exactly like glibc's int32_t word.
            word = i32::from_ne_bytes(
                u32::try_from(next & 0xffff_ffff)
                    .expect("masked to 32 bits")
                    .to_ne_bytes(),
            );
            *slot = word;
        }
        self.f = SEP;
        self.r = 0;
        // glibc discards rand_deg * 10 = 310 outputs after seeding.
        for _ in 0..DEG * 10 {
            self.rand();
        }
    }

    pub(crate) fn rand(&mut self) -> i32 {
        self.state[self.f] = self.state[self.f].wrapping_add(self.state[self.r]);
        let result = (self.state[self.f] >> 1) & 0x7fff_ffff;
        self.f += 1;
        if self.f == DEG {
            self.f = 0;
        }
        self.r += 1;
        if self.r == DEG {
            self.r = 0;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    // First 12 outputs after srand(seed), captured from real glibc rand().
    // Includes seed 0 (glibc maps it to 1) and seeds >= 2^31 (negative int32
    // seed path).

    // On glibc, here's how to (re)generate the expected values:
    // (you'll want to use rustfmt to replace the tabs etc)
    // #include <stdio.h>
    // #include <stdlib.h>
    //
    // int main(void)
    // {
    //   static const unsigned int seeds[] = {
    //     0,
    //     1,
    //     42,
    //     12345,
    //     1700000000,
    //     2147483647,
    //     4000000000
    //   };
    //
    //   printf("const VECTORS: &[(u32, [i32; 12])] = &[\n");
    //   for (unsigned int s = 0; s < sizeof(seeds) / sizeof(seeds[0]); s++) {
    //     printf("\t(\n");
    //     printf("\t\t%u,\n", seeds[s]);
    //     srand(seeds[s]);
    //
    //     printf("\t\t[\n\t\t\t");
    //     for (int i = 0; i < 12; i++) {
    //       printf("%d%s", rand(), i == 11 ? "\n\t\t],\n" : ", ");
    //     }
    //     printf("\t),\n");
    //   }
    //   printf("];\n");
    //
    //   return 0;
    // }

    const VECTORS: &[(u32, [i32; 12])] = &[
        (
            0,
            [
                1_804_289_383,
                846_930_886,
                1_681_692_777,
                1_714_636_915,
                1_957_747_793,
                424_238_335,
                719_885_386,
                1_649_760_492,
                596_516_649,
                1_189_641_421,
                1_025_202_362,
                1_350_490_027,
            ],
        ),
        (
            1,
            [
                1_804_289_383,
                846_930_886,
                1_681_692_777,
                1_714_636_915,
                1_957_747_793,
                424_238_335,
                719_885_386,
                1_649_760_492,
                596_516_649,
                1_189_641_421,
                1_025_202_362,
                1_350_490_027,
            ],
        ),
        (
            42,
            [
                71_876_166,
                708_592_740,
                1_483_128_881,
                907_283_241,
                442_951_012,
                537_146_758,
                1_366_999_021,
                1_854_614_940,
                647_800_535,
                53_523_743,
                783_815_874,
                1_643_643_143,
            ],
        ),
        (
            12345,
            [
                383_100_999,
                858_300_821,
                357_768_173,
                455_528_251,
                133_005_921,
                116_285_904,
                591_987_137,
                102_557_902,
                689_413_528,
                585_691_128,
                789_708_827,
                477_528_897,
            ],
        ),
        (
            1_700_000_000,
            [
                280_491_303,
                626_398_474,
                65_378_190,
                821_524_244,
                1_465_218_044,
                821_971_775,
                895_036_163,
                1_845_157_644,
                705_984_302,
                785_305_673,
                2_115_933_942,
                1_626_383_116,
            ],
        ),
        (
            2_147_483_647,
            [
                1_065_668_062,
                2_142_264_300,
                1_066_566_375,
                1_064_012_770,
                2_141_034_222,
                1_065_509_725,
                2_135_810_236,
                2_139_491_828,
                2_138_030_783,
                2_133_535_487,
                1_063_823_214,
                1_062_867_731,
            ],
        ),
        (
            4_000_000_000,
            [
                1_111_130_805,
                1_380_198_982,
                1_306_113_867,
                1_557_021_840,
                1_956_528_986,
                1_880_734_592,
                1_640_346_462,
                817_433_120,
                1_333_394_793,
                322_755_644,
                1_760_664_040,
                104_305_595,
            ],
        ),
    ];

    #[test]
    fn matches_libc_rand() {
        // The generator lives in Game now (game.rs); the vectors are
        // unchanged, only the call site moved off the free fns.
        let mut rng = super::GlibcRand::new();
        for (seed, expected) in VECTORS {
            rng.srand(*seed);
            for want in expected {
                assert_eq!(rng.rand(), *want, "seed {seed}");
            }
        }
    }
}
