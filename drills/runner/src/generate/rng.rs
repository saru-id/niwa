//! The generator's own random numbers.
//!
//! A generated case is only worth running if the seed that made it
//! reproduces it exactly, on any machine, for as long as the file
//! stands. A crate's generator is free to change its value stream
//! between versions, and one that did would silently retire every
//! seed written down anywhere. `SplitMix64` is a screen of arithmetic,
//! so this owns the guarantee instead.

use sha2::{Digest as _, Sha256};

/// `SplitMix64`, as Steele, Lea and Flood published it.
pub struct Rng(u64);

/// The golden-ratio step `SplitMix64` walks its state by.
const STEP: u64 = 0x9E37_79B9_7F4A_7C15;

impl Rng {
    /// One case's stream, from the run's seed, this generator's
    /// version and the case's own number.
    ///
    /// The number goes in, rather than each case taking the next
    /// numbers of one long stream, so adding a case to a batch never
    /// moves the cases before it. The version goes in so a grammar
    /// change is a different batch under the same seed, which is what
    /// makes a bump deliberate.
    pub fn of(seed: &str, version: u32, case: usize) -> Self {
        let mut hash = Sha256::new();
        hash.update(seed.as_bytes());
        hash.update([0]);
        hash.update(version.to_string().as_bytes());
        hash.update([0]);
        hash.update(case.to_string().as_bytes());
        let digest = hash.finalize();
        let mut first = [0u8; 8];
        first.copy_from_slice(&digest[..8]);
        Self(u64::from_le_bytes(first))
    }

    const fn word(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(STEP);
        let mut held = self.0;
        held = (held ^ (held >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        held = (held ^ (held >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        held ^ (held >> 31)
    }

    /// A number under the bound.
    ///
    /// The remainder is taken as it falls. Every bound here is a
    /// handful of pool entries against a whole 64-bit word, so the
    /// bias is smaller than any batch could show.
    pub fn below(&mut self, bound: usize) -> usize {
        if bound == 0 {
            return 0;
        }
        usize::try_from(self.word() % bound as u64).unwrap_or(0)
    }

    /// A number from `low` to `high`, both ends included.
    pub fn between(&mut self, low: usize, high: usize) -> usize {
        low + self.below(high - low + 1)
    }

    /// The list, reordered.
    pub fn shuffle<T>(&mut self, held: &mut [T]) {
        for at in (1..held.len()).rev() {
            held.swap(at, self.below(at + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value stream is the guarantee. These are what `SplitMix64`
    /// answers for a state of zero, and a change to any of them
    /// retires every seed ever written down.
    #[test]
    fn the_stream_is_the_one_splitmix64_publishes() {
        let mut rng = Rng(0);
        assert_eq!(rng.word(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(rng.word(), 0x6E78_9E6A_A1B9_65F4);
        assert_eq!(rng.word(), 0x06C4_5D18_8009_454F);
    }

    /// One seed, one version, one case number, one stream. The three
    /// are joined by a byte no seed can hold, so no two of them run
    /// together into a third.
    #[test]
    fn a_case_stream_is_its_seed_its_version_and_its_number() {
        let first = Rng::of("niwa", 1, 0).word();
        assert_eq!(first, Rng::of("niwa", 1, 0).word());
        assert_ne!(first, Rng::of("niwa", 1, 1).word());
        assert_ne!(first, Rng::of("niwa", 2, 0).word());
        assert_ne!(first, Rng::of("niw", 1, 0).word());
    }

    #[test]
    fn a_number_under_a_bound_stays_under_it() {
        let mut rng = Rng::of("niwa", 1, 0);
        for _ in 0..1000 {
            assert!(rng.below(7) < 7);
            let held = rng.between(2, 6);
            assert!((2..=6).contains(&held));
        }
    }

    /// A shuffle reorders and never loses or repeats a word.
    #[test]
    fn a_shuffle_keeps_every_word_it_was_given() {
        let mut rng = Rng::of("niwa", 1, 0);
        let mut held: Vec<usize> = (0..12).collect();
        rng.shuffle(&mut held);
        assert_ne!(held, (0..12).collect::<Vec<usize>>());
        held.sort_unstable();
        assert_eq!(held, (0..12).collect::<Vec<usize>>());
    }
}
