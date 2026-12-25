//! The bytes of the index that have arrived so far.
//!
//! The engine never waits. It runs with what it has and, when something is missing, gives back
//! the ranges it needs; whoever called it fetches them and calls again. Each call starts over
//! from what was typed, so there is no half-done state to keep, and the same code runs against a
//! server, a file or a test.

use std::collections::BTreeMap;
use std::ops::Range;

pub type Ranges = Vec<Range<u32>>;
/// What was asked for, or the bytes missing to give it.
pub type Read<T> = Result<T, Ranges>;

/// Two ranges closer than this are fetched as one: the bytes between them cost less than the
/// headers of another request and its answer.
const NEAR: u32 = 1024;

#[derive(Default)]
pub struct Store {
    /// Pieces that neither touch nor overlap.
    pieces: BTreeMap<u32, Vec<u8>>,
}

impl Store {
    pub fn give(&mut self, at: u32, bytes: &[u8]) {
        let end = at + bytes.len() as u32;
        let before = self.pieces.range(..at).next_back().filter(|(from, p)| *from + p.len() as u32 >= at).map(|(&from, _)| from);
        let touched: Vec<u32> = before.into_iter().chain(self.pieces.range(at..=end).map(|(&from, _)| from)).collect();
        let first = touched.first().map_or(at, |&f| f.min(at));
        let mut merged = Vec::new();
        for from in touched {
            let piece = self.pieces.remove(&from).unwrap_or_default();
            merged.resize(merged.len().max((from - first) as usize + piece.len()), 0);
            merged[(from - first) as usize..][..piece.len()].copy_from_slice(&piece);
        }
        merged.resize(merged.len().max((end - first) as usize), 0);
        merged[(at - first) as usize..][..bytes.len()].copy_from_slice(bytes);
        self.pieces.insert(first, merged);
    }

    pub fn get(&self, range: Range<u32>) -> Read<&[u8]> {
        if range.is_empty() {
            return Ok(&[]);
        }
        let piece = self.pieces.range(..=range.start).next_back();
        let held = piece.and_then(|(from, p)| p.get((range.start - from) as usize..(range.end - from) as usize));
        held.ok_or_else(|| vec![range])
    }
}

/// All the results, or everything that is missing to have them.
pub fn all<T>(reads: impl IntoIterator<Item = Read<T>>) -> Read<Vec<T>> {
    let (mut found, mut missing) = (Vec::new(), Vec::new());
    for read in reads {
        match read {
            Ok(value) => found.push(value),
            Err(ranges) => missing.extend(ranges),
        }
    }
    if missing.is_empty() { Ok(found) } else { Err(missing) }
}

/// The requests to send for some ranges.
pub fn requests(mut ranges: Ranges) -> Ranges {
    ranges.sort_unstable_by_key(|r| r.start);
    let mut merged: Ranges = Vec::new();
    for range in ranges {
        match merged.last_mut() {
            Some(last) if range.start <= last.end + NEAR => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Random;

    /// Pieces given in any order, overlapping or not, against a plain array of bytes.
    #[test]
    fn holds_what_it_was_given() {
        let mut random = Random::from_env("store");
        let file: Vec<u8> = (0..500).map(|_| random.next() as u8).collect();
        for _ in 0..300 {
            let (mut store, mut held) = (Store::default(), [false; 500]);
            for _ in 0..random.below(20) {
                let from = random.below(480);
                let to = from + random.below(500 - from).min(60);
                store.give(from as u32, &file[from..to]);
                held[from..to].fill(true);
                for _ in 0..20 {
                    let from = random.below(499);
                    let to = from + 1 + random.below((499 - from).min(40) + 1).min(499 - from);
                    let read = store.get(from as u32..to as u32);
                    assert_eq!(read.is_ok(), held[from..to].iter().all(|&h| h));
                    assert!(read.is_err() || read == Ok(&file[from..to]));
                }
            }
        }
    }

    #[test]
    fn asks_once_for_neighbours() {
        assert_eq!(requests(vec![9000..9100, 10..20, 500..600, 0..15]), [0..600, 9000..9100]);
    }
}
