//! The articles that hold a word, and what the word is worth in each.
//!
//! A short list is one block. A long one is cut along windows of article numbers, and starts with
//! a head that gives, for each window, the size of its block and the best level inside: enough to
//! tell which blocks a query can do without. Windows are powers of two, so those of two words
//! always nest and their bounds add up without any alignment work.

use std::ops::Range;

use crate::coder::{Bit, Bits, Encoder, Number};
use crate::score::LEVELS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Posting {
    pub doc: u32,
    pub level: u8,
}

/// One occurrence of a word in the text of an article.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub doc: u32,
    /// Position among the searchable words of the text.
    pub at: u32,
    /// Which form of the word it is, the most frequent being 0.
    pub rank: u32,
    /// What stands before it, as `Root::glue` numbers it.
    pub glue: u32,
}

/// How the blocks of a list are laid out: one for each window of `1 << width` articles.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Head {
    pub width: u32,
    pub windows: Vec<Window>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Window {
    /// Best level of the block, 0 when it is empty.
    pub best: u8,
    /// Bytes after the head.
    pub at: u32,
    pub size: u32,
}

/// The narrowest window: 128 articles.
pub const FINEST: u32 = 7;
/// Up to this many holders, a list is one block.
pub const SHORT: u32 = 1024;
/// Holders aimed at for each block of a longer list.
const HOLDERS: u64 = 64;
/// Windows wider than this are mostly empty: distances cost less than a bit for each article.
const WIDEST_DENSE: u32 = FINEST + 3;
/// Glues with a number of their own. The others are known by a 32-bit hash.
pub const GLUES: u32 = 255;

/// Habits of a list. Articles are numbered in reading order, so the holders of a word come in
/// runs, and neighbours that hold it only through a shared heading have the same level.
#[derive(Clone)]
pub struct Shape {
    count: Number,
    present: [Bit; 8],
    gap: Number,
    same: [Bit; 2],
    level: [Bit; 32],
}

impl Default for Shape {
    fn default() -> Self {
        Shape { count: Number::default(), present: [Bit::default(); 8], gap: Number::default(), same: [Bit::default(); 2], level: [Bit::default(); 32] }
    }
}

impl Shape {
    fn level(&mut self, bits: &mut impl Bits, level: u8, last: u8, near: bool) -> u8 {
        if last > 0 && self.same[near as usize].code(bits, level == last) {
            return last;
        }
        let mut node = 1;
        for i in (0..5).rev() {
            node = node << 1 | self.level[node].code(bits, level >> i & 1 == 1) as usize;
        }
        node as u8 & LEVELS as u8
    }

    /// A block, whose holders are looked for in `docs`.
    pub fn block(&mut self, bits: &mut impl Bits, postings: &[Posting], docs: Range<u32>) -> Vec<Posting> {
        if docs.len() <= 1 << WIDEST_DENSE {
            return self.dense(bits, postings, docs);
        }
        let count = self.count.code(bits, postings.len() as u32);
        self.sparse(bits, postings, docs.start, count)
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
    fn dense(&mut self, bits: &mut impl Bits, postings: &[Posting], docs: Range<u32>) -> Vec<Posting> {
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

/// Occurrences of a word in the articles of one block, which the reader already knows.
#[derive(Default)]
pub struct Trail {
    count: Number,
    first: Number,
    step: Number,
    rank: Number,
    glue: Number,
}

impl Trail {
    pub fn block(&mut self, bits: &mut impl Bits, places: &[Place], holders: &[Posting]) -> Vec<Place> {
        let mut read = Vec::with_capacity(places.len());
        let mut rest = places;
        for &Posting { doc, .. } in holders {
            let (here, after) = rest.split_at(rest.partition_point(|p| p.doc <= doc));
            rest = after;
            let mut next = 0;
            for i in 0..self.count.code(bits, here.len() as u32) as usize {
                let place = here.get(i).copied().unwrap_or_default();
                let step = if i == 0 { &mut self.first } else { &mut self.step };
                let at = next + step.code(bits, place.at.wrapping_sub(next));
                next = at + 1;
                let rank = self.rank.code(bits, place.rank);
                let mut glue = self.glue.code(bits, place.glue.min(GLUES));
                if glue == GLUES {
                    glue = bits.raw(place.glue, 32);
                }
                read.push(Place { doc, at, rank, glue });
            }
        }
        read
    }
}

impl Head {
    /// The head of a list over `docs` articles. Occurrences have one too, with no level.
    pub fn code(&self, bits: &mut impl Bits, docs: u32) -> Head {
        let (mut best, mut size) = ([Bit::default(); 64], [Number::default(), Number::default()]);
        let width = bits.raw(self.width, 5);
        let mut at = 0;
        let windows = (0..docs.div_ceil(1 << width) as usize).map(|i| {
            let wanted = self.windows.get(i).copied().unwrap_or_default();
            let mut node = 1;
            for i in (0..5).rev() {
                node = node << 1 | best[node].code(bits, wanted.best >> i & 1 == 1) as usize;
            }
            let window = Window { best: node as u8 & LEVELS as u8, at, size: size[(node > 32) as usize].code(bits, wanted.size) };
            at += window.size;
            window
        });
        Head { width, windows: windows.collect() }
    }

    /// The only window of a short list.
    pub fn single(best: u8, size: u32) -> Head {
        Head { width: u32::BITS - 1, windows: vec![Window { best, at: 0, size }] }
    }

    pub fn window_of(&self, doc: u32) -> usize {
        (doc >> self.width) as usize
    }

    /// Articles of a window.
    pub fn docs(&self, window: usize, docs: u32) -> Range<u32> {
        let from = (window as u32) << self.width;
        from..docs.min(from + (1 << self.width))
    }
}

/// A list ready for the file: its head, then its blocks.
#[derive(Default)]
pub struct Written {
    pub head: u32,
    pub bytes: Vec<u8>,
}

/// The list and the occurrences of a word.
pub fn write(postings: &[Posting], places: &[Place], docs: u32) -> (Written, Written) {
    if postings.len() <= SHORT as usize {
        let (mut list, mut trail) = (Encoder::default(), Encoder::default());
        Shape::default().sparse(&mut list, postings, 0, postings.len() as u32);
        Trail::default().block(&mut trail, places, postings);
        return (Written { head: 0, bytes: list.finish() }, Written { head: 0, bytes: trail.finish() });
    }
    let holders = |width: u32| ((postings.len() as u64) << width) / docs as u64;
    let width = (FINEST..u32::BITS - 1).find(|&w| holders(w) >= HOLDERS).unwrap_or(FINEST);
    let mut head = Head { width, windows: Vec::new() };
    let mut trails = head.clone();
    let (mut blocks, mut trail_blocks) = (Vec::new(), Vec::new());
    let (mut postings, mut places) = (postings, places);
    for window in 0..docs.div_ceil(1 << width) as usize {
        let range = head.docs(window, docs);
        let (here, after) = postings.split_at(postings.partition_point(|p| p.doc < range.end));
        let (places_here, places_after) = places.split_at(places.partition_point(|p| p.doc < range.end));
        (postings, places) = (after, places_after);
        let (mut list, mut trail) = (Encoder::default(), Encoder::default());
        if !here.is_empty() {
            Shape::default().block(&mut list, here, range);
            Trail::default().block(&mut trail, places_here, here);
        }
        let (list, trail) = (list.finish(), trail.finish());
        let best = here.iter().map(|p| p.level).max().unwrap_or(0);
        head.windows.push(Window { best, at: blocks.len() as u32, size: list.len() as u32 });
        trails.windows.push(Window { best: 0, at: trail_blocks.len() as u32, size: trail.len() as u32 });
        blocks.extend(list);
        trail_blocks.extend(trail);
    }
    let join = |head: Head, blocks: Vec<u8>| {
        let mut bits = Encoder::default();
        head.code(&mut bits, docs);
        let mut bytes = bits.finish();
        let head = bytes.len() as u32;
        bytes.extend(blocks);
        Written { head, bytes }
    };
    (join(head, blocks), join(trails, trail_blocks))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coder::Decoder;
    use crate::random::Random;

    /// Lists of every density, read back block by block as the page does.
    #[test]
    fn reads_what_it_wrote() {
        let mut random = Random::from_env("list");
        for round in 0..60 {
            let docs = 1 + random.below(40_000) as u32;
            let one_in = 1 + random.below([2, 10, 400][round % 3]);
            let mut postings = Vec::new();
            let mut places = Vec::new();
            for doc in 0..docs {
                if random.below(one_in) > 0 {
                    continue;
                }
                postings.push(Posting { doc, level: 1 + random.below(LEVELS as usize) as u8 });
                let mut at = 0;
                for _ in 0..random.below(4) {
                    at += random.below(50) as u32;
                    let glue = if random.below(5) == 0 { 256 + random.next() as u32 / 2 } else { random.below(255) as u32 };
                    places.push(Place { doc, at, rank: random.below(3) as u32, glue });
                    at += 1;
                }
            }
            let (list, trail) = write(&postings, &places, docs);
            let (mut read, mut read_places) = (Vec::new(), Vec::new());
            if postings.len() <= SHORT as usize {
                read = Shape::default().sparse(&mut Decoder::new(&list.bytes), &[], 0, postings.len() as u32);
                read_places = Trail::default().block(&mut Decoder::new(&trail.bytes), &[], &read);
            } else {
                let head = Head::default().code(&mut Decoder::new(&list.bytes[..list.head as usize]), docs);
                let trails = Head::default().code(&mut Decoder::new(&trail.bytes[..trail.head as usize]), docs);
                for (i, (w, t)) in head.windows.iter().zip(&trails.windows).enumerate() {
                    let block = |list: &Written, w: &Window| list.bytes[(list.head + w.at) as usize..][..w.size as usize].to_vec();
                    if w.best == 0 {
                        continue;
                    }
                    let part = Shape::default().block(&mut Decoder::new(&block(&list, w)), &[], head.docs(i, docs));
                    assert_eq!(part.iter().map(|p| p.level).max(), Some(w.best));
                    read_places.extend(Trail::default().block(&mut Decoder::new(&block(&trail, t)), &[], &part));
                    read.extend(part);
                }
            }
            assert_eq!(read, postings);
            assert_eq!(read_places, places);
        }
    }
}
