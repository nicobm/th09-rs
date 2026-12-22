//! Game RNG (`g_ReplayRng`, `RngRuntimeView`).

/// 16-bit state plus the generation counter reset by the replay hook.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rng {
    pub seed: u16,
    pub generation_count: u32,
}

impl Rng {
    pub const fn new(seed: u16) -> Self {
        Self {
            seed,
            generation_count: 0,
        }
    }

    pub fn set_seed(&mut self, seed: u16) {
        self.seed = seed;
    }

    pub const fn get_seed(&self) -> u16 {
        self.seed
    }

    pub fn reset_generation_count(&mut self) {
        self.generation_count = 0;
    }

    /// `RngRuntimeView::NextU16`: rotate-left-2 of `(seed ^ 0x9630) - 0x6553`.
    pub fn next_u16(&mut self) -> u16 {
        let value = (self.seed ^ 0x9630).wrapping_sub(0x6553);
        self.seed = (value >> 14).wrapping_add(value.wrapping_mul(4));
        self.generation_count = self.generation_count.wrapping_add(1);
        self.seed
    }

    pub fn u16_mod(&mut self, maximum: u16) -> u16 {
        if maximum == 0 {
            0
        } else {
            self.next_u16() % maximum
        }
    }

    /// `GetRandomU32`: the first `NextU16` is the high half.
    pub fn next_u32(&mut self) -> u32 {
        (u32::from(self.next_u16()) << 16) | u32::from(self.next_u16())
    }

    pub fn u32_mod(&mut self, maximum: u32) -> u32 {
        if maximum == 0 {
            0
        } else {
            self.next_u32() % maximum
        }
    }

    /// `GetRandomF32`: `GetRandomU32() / UINT_MAX` in the original's f32 arithmetic
    /// (`UINT_MAX` rounds to 2^32 as f32).
    pub fn next_f32(&mut self) -> f32 {
        self.next_u32() as f32 / u32::MAX as f32
    }

    /// `GetRandomF32Signed`: `GetRandomU32() / INT_MAX - 1.0f`.
    pub fn next_f32_signed(&mut self) -> f32 {
        self.next_u32() as f32 / i32::MAX as f32 - 1.0
    }

    pub fn f32_in_range(&mut self, maximum: f32) -> f32 {
        self.next_f32() * maximum
    }

    pub fn f32_signed_in_range(&mut self, maximum: f32) -> f32 {
        self.next_f32_signed() * maximum
    }
}

impl crate::formats::ScoreRng for Rng {
    fn u16_mod(&mut self, max: u16) -> u16 {
        Rng::u16_mod(self, max)
    }
    fn u32_mod(&mut self, max: u32) -> u32 {
        Rng::u32_mod(self, max)
    }
}

impl crate::formats::ByteSource for Rng {
    fn next_byte(&mut self) -> u8 {
        self.u16_mod(0x100) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_matches_known_values() {
        let mut r = Rng::new(0);
        assert_eq!(r.next_u16(), 0xC374);
        assert_eq!(r.generation_count, 1);
        let mut r = Rng::new(1234);
        let expected = ((1234u16 ^ 0x9630).wrapping_sub(0x6553)).rotate_left(2);
        assert_eq!(r.next_u16(), expected);
        let mut a = Rng::new(1234);
        let mut b = Rng::new(1234);
        let hi = u32::from(b.next_u16());
        let lo = u32::from(b.next_u16());
        assert_eq!(a.next_u32(), (hi << 16) | lo);
        assert_eq!(Rng::new(5).u16_mod(0), 0);
        assert_eq!(Rng::new(5).u32_mod(0), 0);
    }

    #[test]
    fn float_ranges() {
        let mut r = Rng::new(99);
        for _ in 0..1000 {
            let x = r.next_f32();
            assert!((0.0..=1.0).contains(&x));
            let s = r.next_f32_signed();
            assert!((-1.0..=1.0).contains(&s));
        }
    }
}
