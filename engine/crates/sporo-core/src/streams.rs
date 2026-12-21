//! Seed derivation and independent choice streams (R-DET-02, R-DET-03, D-58, D-63).

use crate::hash::{Field, InputSetHash, SettingsHash, Sha256, TupleError, hash_tuple};

mod chacha20;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SeasonSeed(pub Sha256);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StreamKey(pub Sha256);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Purpose {
    Fresh,
    Parents,
    Mix,
    Mutate,
    Recheck,
}

impl Purpose {
    pub fn name(self) -> &'static str {
        match self {
            Self::Fresh => "fresh",
            Self::Parents => "parents",
            Self::Mix => "mix",
            Self::Mutate => "mutate",
            Self::Recheck => "recheck",
        }
    }
}

pub fn season_seed(project_seed: u64, season_no: u32) -> SeasonSeed {
    let fields = [Field::U64(project_seed), Field::U32(season_no)];
    SeasonSeed(hash_tuple("sporo/season/v1", &fields).expect("fixed season schema"))
}

pub fn stream_key(
    season: SeasonSeed,
    purpose: Purpose,
    niche: &str,
    child: u32,
) -> Result<StreamKey, TupleError> {
    let fields = [
        Field::Hash(season.0),
        Field::Name(purpose.name()),
        Field::Name(niche),
        Field::U32(child),
    ];
    hash_tuple("sporo/stream/v1", &fields).map(StreamKey)
}

pub fn precheck_key(project_seed: u64) -> StreamKey {
    let fields = [Field::U64(project_seed)];
    StreamKey(hash_tuple("sporo/precheck/v1", &fields).expect("fixed precheck schema"))
}

/// D-69. The SDK's Rng(seed) starts from this key.
pub fn case_rng_key(seed: u64) -> StreamKey {
    let fields = [Field::U64(seed)];
    StreamKey(hash_tuple("sporo/case-rng/v1", &fields).expect("fixed case RNG schema"))
}

pub fn bootstrap_key(
    project_seed: u64,
    promotion_set: InputSetHash,
    test_settings: SettingsHash,
) -> StreamKey {
    let fields = [
        Field::U64(project_seed),
        Field::Hash(promotion_set.0),
        Field::Hash(test_settings.0),
    ];
    StreamKey(hash_tuple("sporo/bootstrap/v1", &fields).expect("fixed bootstrap schema"))
}

/// One logical stream. Drawing past the last RFC 8439 block panics to avoid repeating words.
pub struct Stream {
    key: [u8; 32],
    next_block: Option<u32>,
    words: [u32; 16],
    offset: usize,
}

impl Stream {
    pub fn new(StreamKey(Sha256(key)): StreamKey) -> Self {
        Self {
            key,
            next_block: Some(0),
            words: [0; 16],
            offset: 16,
        }
    }

    pub fn word(&mut self) -> u32 {
        if self.offset == self.words.len() {
            let counter = self.next_block.expect("ChaCha20 stream exhausted");
            self.words = chacha20::block(&self.key, counter, [0; 3]);
            self.next_block = counter.checked_add(1);
            self.offset = 0;
        }
        let word = self.words[self.offset];
        self.offset += 1;
        word
    }

    /// Draw uniformly from 0..n. Panics if n is zero.
    pub fn below(&mut self, n: u32) -> u32 {
        assert!(n > 0, "below requires a positive bound");
        const RANGE: u64 = 1 << 32;
        let limit = RANGE - RANGE % u64::from(n);
        loop {
            let word = self.word();
            if u64::from(word) < limit {
                return word % n;
            }
        }
    }

    /// Shuffle in place. Panics for more than u32::MAX elements.
    pub fn shuffle<T>(&mut self, values: &mut [T]) {
        let len = u32::try_from(values.len()).expect("shuffle length exceeds u32");
        for n in (2..=len).rev() {
            values.swap((n - 1) as usize, self.below(n) as usize);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    /// AC-M1-02. Hit the exact rejection boundary without waiting for a rare draw.
    #[test]
    fn below_rejects_the_limit_and_consumes_one_word_per_attempt() {
        let run = || {
            let mut stream = Stream::new(precheck_key(7));
            stream.words[..5].copy_from_slice(&[u32::MAX, u32::MAX, u32::MAX - 1, 17, 42]);
            stream.offset = 0;
            [
                stream.below(1),
                stream.below(u32::MAX),
                stream.below(7),
                stream.word(),
            ]
        };
        assert_eq!(run(), run());
        assert_eq!(run(), [0, u32::MAX - 1, 3, 42]);
    }

    /// AC-M1-02. A zero bound fails before the first word.
    #[test]
    fn below_rejects_zero() {
        let run = || {
            let mut stream = Stream::new(precheck_key(7));
            let result = catch_unwind(AssertUnwindSafe(|| stream.below(0)));
            (result.is_err(), stream.next_block)
        };
        assert_eq!(run(), run());
        assert_eq!(run(), (true, Some(0)));
    }

    /// AC-M1-02. The last counter supplies a whole block and cannot wrap to zero.
    #[test]
    fn stream_stops_after_last_block() {
        let run = || {
            let mut stream = Stream::new(precheck_key(7));
            stream.next_block = Some(u32::MAX);
            let words: [u32; 16] = std::array::from_fn(|_| stream.word());
            let exhausted = catch_unwind(AssertUnwindSafe(|| stream.word())).is_err();
            (words, exhausted)
        };
        let result = run();
        assert_eq!(result, run());
        assert!(result.1);
    }

    /// AC-M1-02. Use zero-sized elements to exercise the length limit without allocating.
    #[cfg(target_pointer_width = "64")]
    #[test]
    fn shuffle_rejects_unrepresentable_bounds() {
        let run = || {
            let mut stream = Stream::new(precheck_key(7));
            let mut values = [(); u32::MAX as usize + 1];
            let result = catch_unwind(AssertUnwindSafe(|| stream.shuffle(&mut values)));
            (result.is_err(), stream.next_block)
        };
        assert_eq!(run(), run());
        assert_eq!(run(), (true, Some(0)));
    }
}
