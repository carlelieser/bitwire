//! The model's choices: SplitMix64, so the same seed picks the same order
//! on every machine.

pub struct Picks(pub u64);

impl Picks {
    pub fn below(&mut self, bound: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^= mixed >> 31;
        usize::try_from(mixed % bound as u64).expect("below a usize")
    }

    /// One of `items`.
    pub fn one<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }

    /// The kind `weights` picks, each as often as its weight.
    pub fn weighted<T: Copy>(&mut self, weights: &[(T, usize)]) -> T {
        let total = weights.iter().map(|(_, weight)| weight).sum();
        let mut roll = self.below(total);
        for (kind, weight) in weights {
            if roll < *weight {
                return *kind;
            }
            roll -= weight;
        }
        unreachable!("the roll is below the total")
    }
}
