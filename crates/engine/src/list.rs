//! The articles that hold a word, and what the word is worth in each.
//!
//! A short list is one block. A long one is cut along windows of article numbers, and starts with
//! a head that gives, for each window, the size of its block and the best level inside: enough to
//! tell which blocks a query can do without. Windows are powers of two, so those of two words
//! always nest and their bounds add up without any alignment work.

use crate::coder::{Bit, Bits, Number};
use crate::score::LEVELS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Posting {
    pub doc: u32,
    pub level: u8,
}

/// The narrowest window: 128 articles.
pub const FINEST: u32 = 7;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Window {
    /// Best level of the block, 0 when it is empty.
    pub best: u8,
    pub bytes: u32,
}

/// Habits of a list. Articles are numbered in reading order, so the holders of a word come in
/// runs, and neighbours that hold it only through a shared heading have the same level.
#[derive(Clone)]
pub struct Shape {
    present: [Bit; 8],
    gap: Number,
    same: [Bit; 2],
    level: [Bit; 32],
}

impl Default for Shape {
    fn default() -> Self {
        Shape { present: [Bit::default(); 8], gap: Number::default(), same: [Bit::default(); 2], level: [Bit::default(); 32] }
    }
}

impl Shape {
    pub fn level(&mut self, bits: &mut impl Bits, level: u8, last: u8, near: bool) -> u8 {
        if last > 0 && self.same[near as usize].code(bits, level == last) {
            return last;
        }
        let mut node = 1;
        for i in (0..5).rev() {
            node = node << 1 | self.level[node].code(bits, level >> i & 1 == 1) as usize;
        }
        node as u8 & LEVELS as u8
    }

    /// Few holders: the distance from each to the next.
    pub fn sparse(&mut self, bits: &mut impl Bits, postings: &[Posting], from: u32, count: u32) -> Vec<Posting> {
        let mut read = Vec::with_capacity(count as usize);
        let (mut next, mut last) = (from, 0);
        for i in 0..count as usize {
            let posting = postings.get(i).copied().unwrap_or_default();
            let gap = self.gap.code(bits, posting.doc.wrapping_sub(next));
            let doc = next + gap;
            let level = self.level(bits, posting.level, last, gap == 0);
            read.push(Posting { doc, level });
            (next, last) = (doc + 1, level);
        }
        read
    }

    /// Many holders: one bit for each article, guessed from the three before it.
    pub fn dense(&mut self, bits: &mut impl Bits, postings: &[Posting], docs: std::ops::Range<u32>) -> Vec<Posting> {
        let mut read = Vec::new();
        let mut wanted = postings.iter().copied().peekable();
        let (mut before, mut last) = (0, 0);
        for doc in docs {
            let posting = wanted.next_if(|p| p.doc == doc);
            let present = self.present[before].code(bits, posting.is_some());
            if present {
                last = self.level(bits, posting.map_or(0, |p| p.level), last, before & 1 == 1);
                read.push(Posting { doc, level: last });
            }
            before = before << 1 & 7 | present as usize;
        }
        read
    }
}
