//! Every random outcome follows from the game's seed and the index of the
//! log entry asking for it, so a replay deals the same cards.

pub(super) struct Rng(u64);

impl Rng {
    pub(super) fn new(seed: u64, index: usize) -> Self {
        let mut rng = Self(seed ^ (index as u64).wrapping_add(1).wrapping_mul(0xD1B5_4A32_D192_ED03));
        rng.next();
        rng
    }

    /// The stream that numbers `seat`'s deck ([`super::State`]): no log
    /// entry's index comes near it, so it is apart from every shuffle and
    /// roll the log asks for.
    pub(super) fn ids(seed: u64, seat: usize) -> Self {
        Self::new(seed, usize::MAX - seat)
    }

    // SplitMix64.
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `0..n`, without modulo bias.
    pub(super) fn below(&mut self, n: u64) -> u64 {
        debug_assert!(n > 0);
        let zone = u64::MAX - u64::MAX % n;
        loop {
            let x = self.next();
            if x < zone {
                return x % n;
            }
        }
    }

    pub(super) fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.below(i as u64 + 1) as usize);
        }
    }
}

/// What the roll at log index `index` showed, from 1 to `sides`.
pub fn roll(seed: u64, index: usize, sides: u32) -> u32 {
    Rng::new(seed, index).below(u64::from(sides.max(1))) as u32 + 1
}
