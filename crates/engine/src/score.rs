//! How much an article is worth for a word: BM25F, computed when the index is built.
//!
//! The frequencies of a word in the number, the headings and the text are weighted, normalised by
//! the length of each field, added, then saturated (Robertson, Zaragoza and Taylor, 2004). An
//! article that many others cite keeps all of it, one that none cites loses a fifth. The result
//! depends only on the word and the article, so the index stores it, rounded to 31 levels, in
//! place of what it comes from. A query is then a sum of products of integers, which every
//! machine computes alike.

pub const LEVELS: u32 = 31;

#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub weight: f64,
    /// How far a long field dilutes its words, from 0 to 1.
    pub dilution: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// Number of the article, nearest heading, headings above and title of the code, text.
    pub fields: [Field; 4],
    /// Weighted frequency at which a word earns half of what it can.
    pub half: f64,
    /// Share of the worth that depends on being cited, and the number of articles that must cite
    /// one for it to get half of that share.
    pub cited: f64,
    pub cited_half: f64,
}

impl Default for Settings {
    fn default() -> Self {
        let field = |weight, dilution| Field { weight, dilution };
        Settings { fields: [field(3.0, 0.0), field(3.0, 0.75), field(1.5, 0.75), field(1.0, 0.5)], half: 1.4, cited: 0.2, cited_half: 4.0 }
    }
}

impl Settings {
    /// `counts` and `lengths` are those of one article, which `cited` others cite; `averages` are
    /// the mean lengths over all of them.
    pub fn level(&self, counts: [u32; 4], lengths: [u32; 4], averages: [f64; 4], cited: u32) -> u32 {
        let mut frequency = 0.0;
        for f in 0..4 {
            if counts[f] > 0 {
                let Field { weight, dilution } = self.fields[f];
                frequency += weight * counts[f] as f64 / (1.0 - dilution + dilution * (lengths[f] as f64 / averages[f]));
            }
        }
        let standing = 1.0 - self.cited + self.cited * (cited as f64 / (cited as f64 + self.cited_half));
        let share = frequency / (self.half + frequency) * standing;
        ((share * LEVELS as f64 + 0.5) as u32).clamp(1, LEVELS)
    }
}

/// What one level is worth: 64 times the base-2 logarithm of (articles + 1) / (holders + 1/2).
/// Computed by repeated squaring, since the logarithms of two machines may differ.
pub fn rarity(articles: u32, holders: u32) -> u32 {
    let mut ratio = ((2 * articles as u128 + 2) << 32) / (2 * holders as u128 + 1);
    let whole = ratio.ilog2() - 32;
    ratio >>= whole;
    let mut log = whole;
    for _ in 0..6 {
        ratio = (ratio * ratio) >> 32;
        let carry = (ratio >> 33) as u32;
        log = log << 1 | carry;
        ratio >>= carry;
    }
    log.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rarity_is_a_logarithm() {
        for articles in [1u32, 2, 10, 1234, 150_000, 4_000_000_000] {
            for holders in [1u32, 2, 3, 7, 100, 149_999, 3_999_999_999].into_iter().filter(|&h| h <= articles) {
                let exact = ((2.0 * articles as f64 + 2.0) / (2.0 * holders as f64 + 1.0)).log2() * 64.0;
                let ours = rarity(articles, holders) as f64;
                assert!(
                    ours == 1.0 && exact < 2.0 || (exact - 1.001..=exact + 0.001).contains(&ours),
                    "{articles} {holders}: {ours} for {exact}"
                );
            }
        }
    }

    #[test]
    fn levels_grow_with_frequency_and_shrink_with_length() {
        let settings = Settings::default();
        let level = |count, length| settings.level([0, 0, 0, count], [1, 4, 20, length], [1.0, 5.0, 25.0, 100.0], 3);
        assert!((1..20).all(|n| level(n, 100) <= level(n + 1, 100)));
        assert!((1..20).all(|n| level(3, 50 * n) >= level(3, 50 * (n + 1))));
        assert!(level(1, 100) < level(20, 100) && level(1, 10) > level(1, 1000));
    }
}
