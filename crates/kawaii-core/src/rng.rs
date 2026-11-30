//! Small deterministic random number generator (SplitMix64).
//!
//! Deterministic seeds make behaviour reproducible in tests. Not for cryptography.

#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed ^ 0x9E37_79B9_7F4A_7C15)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `[0, 1)`.
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Uniform in `[lo, hi)`.
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }

    pub fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }

    /// Picks one item with probability proportional to its weight. `None` if all weights are ≤ 0.
    pub fn weighted<T: Copy>(&mut self, items: &[(T, f32)]) -> Option<T> {
        let total: f32 = items.iter().map(|(_, w)| w.max(0.0)).sum();
        if total <= 0.0 {
            return None;
        }
        let mut pick = self.unit() * total;
        for &(item, w) in items {
            let w = w.max(0.0);
            if pick < w {
                return Some(item);
            }
            pick -= w;
        }
        items
            .iter()
            .rev()
            .find(|(_, w)| *w > 0.0)
            .map(|(item, _)| *item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_sequence() {
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        for _ in 0..100 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn unit_stays_in_range_and_spreads_out() {
        let mut r = Rng::new(1);
        let samples: Vec<f32> = (0..10_000).map(|_| r.unit()).collect();
        assert!(samples.iter().all(|v| (0.0..1.0).contains(v)));
        let mean = samples.iter().sum::<f32>() / samples.len() as f32;
        assert!((mean - 0.5).abs() < 0.02);
    }

    #[test]
    fn weighted_respects_weights() {
        let mut r = Rng::new(3);
        let mut counts = [0; 3];
        for _ in 0..30_000 {
            counts[r.weighted(&[(0usize, 1.0), (1, 2.0), (2, 0.0)]).unwrap()] += 1;
        }
        assert_eq!(counts[2], 0);
        let ratio = counts[1] as f32 / counts[0] as f32;
        assert!((ratio - 2.0).abs() < 0.15, "ratio {ratio}");
        assert_eq!(r.weighted::<u8>(&[(1, 0.0)]), None);
    }
}
