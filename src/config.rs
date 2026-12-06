//! Retry configuration.

use std::time::Duration;

/// Maximum fraction of the capped delay added as jitter (10%).
const JITTER_FRACTION: f64 = 0.1;

/// SplitMix64 golden-ratio constant driving [`JitterMode::deterministic_factor`].
const GOLDEN_RATIO: u64 = 0x9E37_79B9_7F4A_7C15;

/// How jitter is applied on top of the capped exponential backoff.
///
/// Contract for every mode: the base delay grows exponentially and is
/// capped at [`RetryConfig::max_delay`] first; jitter then adds
/// `[0, 10%)` of that capped delay, and the result is **clamped to
/// `max_delay` after jittering**. A jittered delay is therefore always in
/// `[capped, min(capped * 1.1, max_delay)]` where `capped` is the
/// uncapped-shape delay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JitterMode {
    /// No jitter: the delay is exactly the capped exponential backoff.
    None,
    /// Deterministic jitter: the random factor is derived from `seed` and
    /// the attempt number (SplitMix64 mixing, integer-exact on every
    /// platform), so the same seed with the same attempt sequence always
    /// produces the same delay sequence. Reproducible in tests, no runtime
    /// entropy, no extra dependency.
    Deterministic {
        /// Seed controlling the delay sequence.
        seed: u64,
    },
    /// Random jitter drawn at runtime from the crate's `rand` dependency.
    Full,
}

impl JitterMode {
    /// Deterministic jitter factor in `[0, 1)` from `seed` and `attempt`.
    ///
    /// Exposed so consumers with non-exponential schedules (fixed ladders,
    /// wrapping tables) can reuse the exact deterministic source the crate
    /// applies internally.
    #[must_use]
    pub fn deterministic_factor(seed: u64, attempt: u32) -> f64 {
        let mut z = seed ^ (u64::from(attempt).wrapping_mul(GOLDEN_RATIO));
        z = z.wrapping_add(GOLDEN_RATIO);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        // Top 53 bits over 2^53: an exact integer division, so the result
        // is bit-identical across platforms.
        (z >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Configuration for retry behavior.
#[derive(Debug, Clone)]
pub struct RetryConfig {
    /// Maximum number of retry attempts (0 = no retries, 1 = one retry).
    pub max_retries: u32,

    /// Initial delay before the first retry.
    pub initial_delay: Duration,

    /// Maximum delay between retries (caps exponential growth).
    pub max_delay: Duration,

    /// Multiplier for exponential backoff (e.g., 2.0 doubles each time).
    pub backoff_multiplier: f64,

    /// Legacy jitter toggle (0.1.x compatibility): `true` behaves as
    /// [`JitterMode::Full`]. Ignored whenever [`Self::jitter_mode`] selects
    /// a specific mode — `jitter_mode` takes precedence.
    pub jitter: bool,

    /// Jitter strategy applied on top of the capped backoff (see
    /// [`JitterMode`]). `None` (the default) defers to the legacy
    /// [`Self::jitter`] toggle.
    pub jitter_mode: JitterMode,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_retries: 3,
            initial_delay: Duration::from_millis(100),
            max_delay: Duration::from_secs(5),
            backoff_multiplier: 2.0,
            jitter: true,
            jitter_mode: JitterMode::None,
        }
    }
}

impl RetryConfig {
    /// Create a config with no retries (try once only).
    pub fn no_retries() -> Self {
        Self {
            max_retries: 0,
            ..Default::default()
        }
    }

    /// Create a config for aggressive retries (10 attempts, fast backoff).
    pub fn aggressive() -> Self {
        Self {
            max_retries: 10,
            initial_delay: Duration::from_millis(50),
            max_delay: Duration::from_secs(30),
            ..Default::default()
        }
    }

    /// Calculate the delay for a given attempt number (0-indexed).
    ///
    /// The base delay is `initial_delay * backoff_multiplier^attempt`,
    /// capped at `max_delay`. Jitter — selected by [`Self::jitter_mode`],
    /// falling back to the legacy [`Self::jitter`] toggle — adds
    /// `[0, 10%)` of the capped delay, and the result is clamped to
    /// `max_delay` after jittering, so it always stays within the backoff
    /// shape.
    pub fn delay_for_attempt(&self, attempt: u32) -> Duration {
        let max_ms = self.max_delay.as_millis() as f64;
        let base = self.initial_delay.as_millis() as f64;
        let delay_ms = base * self.backoff_multiplier.powi(attempt as i32);
        let capped_ms = delay_ms.min(max_ms);

        let factor = match self.jitter_mode {
            JitterMode::Deterministic { seed } => JitterMode::deterministic_factor(seed, attempt),
            JitterMode::Full => rand::random::<f64>(),
            // `None` defers to the legacy boolean toggle.
            JitterMode::None if self.jitter => rand::random::<f64>(),
            JitterMode::None => 0.0,
        };

        let jittered_ms = capped_ms + capped_ms * JITTER_FRACTION * factor;
        // Clamp AFTER jitter: the final delay never exceeds max_delay.
        let final_ms = jittered_ms.min(max_ms);
        Duration::from_millis(final_ms as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config() {
        let c = RetryConfig::default();
        assert_eq!(c.max_retries, 3);
        assert_eq!(c.initial_delay, Duration::from_millis(100));
        assert!(c.jitter);
        assert_eq!(c.jitter_mode, JitterMode::None);
    }

    #[test]
    fn delay_increases_exponentially() {
        let c = RetryConfig {
            jitter: false,
            ..Default::default()
        };
        let d0 = c.delay_for_attempt(0);
        let d1 = c.delay_for_attempt(1);
        let d2 = c.delay_for_attempt(2);
        assert!(d1 > d0);
        assert!(d2 > d1);
    }

    #[test]
    fn delay_respects_max() {
        let c = RetryConfig {
            max_delay: Duration::from_millis(200),
            jitter: false,
            ..Default::default()
        };
        let d = c.delay_for_attempt(100);
        assert!(d <= Duration::from_millis(200));
    }

    #[test]
    fn deterministic_factor_is_bounded_and_reproducible() {
        for seed in [0u64, 1, 42, u64::MAX] {
            for attempt in 0..64u32 {
                let f = JitterMode::deterministic_factor(seed, attempt);
                assert!((0.0..1.0).contains(&f), "factor {f} out of [0, 1)");
                assert_eq!(
                    f,
                    JitterMode::deterministic_factor(seed, attempt),
                    "factor must be a pure function of (seed, attempt)"
                );
            }
        }
    }

    #[test]
    fn deterministic_mode_reproduces_the_same_sequence() {
        let make = || RetryConfig {
            max_retries: 20,
            initial_delay: Duration::from_millis(100),
            max_delay: Duration::from_secs(30),
            backoff_multiplier: 2.0,
            jitter: false,
            jitter_mode: JitterMode::Deterministic { seed: 7 },
        };
        let (a, b) = (make(), make());
        for attempt in 0..10u32 {
            assert_eq!(
                a.delay_for_attempt(attempt),
                b.delay_for_attempt(attempt),
                "same seed + same attempt sequence must yield the same delays"
            );
        }
    }

    #[test]
    fn deterministic_mode_varies_with_seed_and_attempt() {
        let a = RetryConfig {
            jitter: false,
            jitter_mode: JitterMode::Deterministic { seed: 1 },
            ..Default::default()
        };
        let b = RetryConfig {
            jitter: false,
            jitter_mode: JitterMode::Deterministic { seed: 2 },
            ..Default::default()
        };
        let differs = (0..32u32).any(|i| a.delay_for_attempt(i) != b.delay_for_attempt(i));
        assert!(differs, "different seeds must produce different sequences");

        let mut saw_change = false;
        let first = a.delay_for_attempt(0);
        for attempt in 1..32u32 {
            if a.delay_for_attempt(attempt) != first {
                saw_change = true;
            }
        }
        assert!(saw_change, "sequence must vary across attempts");
    }

    #[test]
    fn deterministic_mode_respects_max_after_jitter() {
        let c = RetryConfig {
            max_retries: 20,
            initial_delay: Duration::from_millis(1_000),
            max_delay: Duration::from_millis(200),
            backoff_multiplier: 2.0,
            jitter: false,
            jitter_mode: JitterMode::Deterministic { seed: 9 },
        };
        for attempt in 0..20u32 {
            let d = c.delay_for_attempt(attempt);
            assert!(
                d <= Duration::from_millis(200),
                "jittered delay {d:?} exceeded max_delay (clamp after jitter)"
            );
        }
    }

    #[test]
    fn jitter_mode_takes_precedence_over_legacy_toggle() {
        // Deterministic wins even though the legacy toggle is `false`.
        let c = RetryConfig {
            jitter: false,
            jitter_mode: JitterMode::Deterministic { seed: 3 },
            initial_delay: Duration::from_millis(100),
            max_delay: Duration::from_secs(30),
            backoff_multiplier: 2.0,
            max_retries: 5,
        };
        let expected_factor = JitterMode::deterministic_factor(3, 0);
        let expected_ms = (100.0 + 100.0 * 0.1 * expected_factor) as u64;
        assert_eq!(c.delay_for_attempt(0), Duration::from_millis(expected_ms));
    }
}
