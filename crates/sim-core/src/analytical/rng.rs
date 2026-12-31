//! Deterministic seeded pseudo-random numbers for simulated imperfections.
//!
//! The generator is a small SplitMix64 implementation with no dependency on
//! operating-system entropy, so a recorded seed produces the same stream on
//! every target. Transcendental operations used for Gaussian variates can
//! differ by small floating-point tolerances across math libraries; callers
//! record the seed and validate results within declared tolerances.

/// SplitMix64 pseudo-random number generator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeededRng {
    state: u64,
}

impl SeededRng {
    /// Create a generator from a 64-bit seed.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Return the next 64-bit unsigned integer.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Return a uniform variate in `[0, 1)` using the top 53 bits.
    pub fn uniform(&mut self) -> f64 {
        const SCALE: f64 = 1.0 / 9_007_199_254_740_992.0; // 2^-53
        ((self.next_u64() >> 11) as f64) * SCALE
    }

    /// Return a standard-normal variate via the Box–Muller transform.
    pub fn standard_normal(&mut self) -> f64 {
        // Avoid ln(0): 1 - uniform is in (0, 1] while preserving uniformity.
        let u1 = 1.0 - self.uniform();
        let u2 = self.uniform();
        (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    }

    /// Return a normal variate with the supplied mean and standard deviation.
    /// A non-positive or non-finite standard deviation means zero noise.
    pub fn normal(&mut self, mean: f64, standard_deviation: f64) -> f64 {
        if !standard_deviation.is_finite() || standard_deviation <= 0.0 {
            mean
        } else {
            mean + standard_deviation * self.standard_normal()
        }
    }
}

/// Derive a stable substream seed from a base seed and stream labels.
///
/// This uses FNV-1a 64-bit over the UTF-8 labels followed by a SplitMix64
/// finalizer. It is a seed-derivation function, not a cryptographic hash.
#[must_use]
pub fn derive_stream_seed(
    base_seed: u64,
    method: &str,
    step: u64,
    replicate: u64,
    channel: &str,
) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut mix = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
        }
    };
    mix(&base_seed.to_le_bytes());
    mix(&[0xff]);
    mix(method.as_bytes());
    mix(&[0xff]);
    mix(&step.to_le_bytes());
    mix(&[0xff]);
    mix(&replicate.to_le_bytes());
    mix(&[0xff]);
    mix(channel.as_bytes());
    let mut rng = SeededRng::new(hash);
    rng.next_u64()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn same_seed_reproduces_same_stream() {
        let mut first = SeededRng::new(42);
        let mut second = SeededRng::new(42);
        for _ in 0..32 {
            assert_eq!(first.next_u64(), second.next_u64());
        }
        assert_eq!(
            SeededRng::new(7).uniform().to_bits(),
            SeededRng::new(7).uniform().to_bits()
        );
        assert_eq!(
            SeededRng::new(7).standard_normal().to_bits(),
            SeededRng::new(7).standard_normal().to_bits()
        );
    }

    #[test]
    fn uniform_is_in_range_and_stream_seeds_differ() {
        let mut rng = SeededRng::new(123);
        for _ in 0..1_000 {
            let value = rng.uniform();
            assert!((0.0..1.0).contains(&value));
        }
        let a = derive_stream_seed(9, "ph", 1, 0, "electrode");
        let b = derive_stream_seed(9, "ph", 2, 0, "electrode");
        let c = derive_stream_seed(9, "ph", 1, 0, "burette");
        assert_ne!(a, b);
        assert_ne!(a, c);
        assert_eq!(a, derive_stream_seed(9, "ph", 1, 0, "electrode"));
    }
}
