//! A binary arithmetic coder. Every byte of the index goes through it.
//!
//! Writing and reading go through the same trait: `code` takes the bit to write and returns the
//! bit that was written or, when reading, ignores its argument and returns the bit that was read.
//! Each structure of the index is therefore described once, by one function that does both.

/// Probabilities are 16-bit: how likely the bit is to be 1, out of 65 536.
pub const ONE: u32 = 1 << 16;

pub trait Bits {
    fn code(&mut self, bit: bool, p: u32) -> bool;

    /// Is a reader past the end of its input? Then what it reads means nothing.
    fn spent(&self) -> bool {
        false
    }

    /// The lowest `count` bits of `value`, taken as unpredictable.
    fn raw(&mut self, value: u32, count: u32) -> u32 {
        (0..count).rev().fold(0, |v, i| v << 1 | self.code(value >> i & 1 == 1, ONE / 2) as u32)
    }
}

/// The part of `low..=high` that stands for a 1 ends here.
fn split(low: u64, high: u64, p: u32) -> u64 {
    debug_assert!(p > 0 && p < ONE);
    low + ((high - low) >> 16) * p as u64
}

/// The interval is 64 bits wide. It cannot get too narrow for a 16-bit probability in practice,
/// so carries need no special care.
#[derive(Clone)]
pub struct Encoder {
    low: u64,
    high: u64,
    out: Vec<u8>,
}

impl Default for Encoder {
    fn default() -> Self {
        Encoder { low: 0, high: u64::MAX, out: Vec::new() }
    }
}

impl Bits for Encoder {
    fn code(&mut self, bit: bool, p: u32) -> bool {
        let middle = split(self.low, self.high, p);
        if bit {
            self.high = middle;
        } else {
            self.low = middle + 1;
        }
        while (self.low ^ self.high) >> 56 == 0 {
            self.out.push((self.high >> 56) as u8);
            self.low <<= 8;
            self.high = self.high << 8 | 0xff;
        }
        bit
    }
}

impl Encoder {
    /// Bytes the stream would take if it stopped here.
    pub fn size(&self) -> usize {
        self.out.len() + self.tail().1
    }

    pub fn finish(mut self) -> Vec<u8> {
        let (value, bytes) = self.tail();
        self.out.extend_from_slice(&value.to_be_bytes()[..bytes]);
        self.out
    }

    /// The decoder reads zeros past the end, so a few bytes are enough: those of the roundest
    /// number inside the interval. Short blocks owe much of their size to this.
    fn tail(&self) -> (u64, usize) {
        for bytes in 0..8 {
            let value = (self.low as u128).next_multiple_of(1 << (64 - 8 * bytes));
            if value <= self.high as u128 {
                return (value as u64, bytes);
            }
        }
        (self.low, 8)
    }
}

pub struct Decoder<'a> {
    low: u64,
    high: u64,
    value: u64,
    input: std::slice::Iter<'a, u8>,
    /// Bytes asked for after the end, and how many of them mean nothing yet: a decoder looks
    /// eight bytes ahead, and the encoder leaves out the zeros at the end.
    missing: u32,
    spare: u32,
}

impl Bits for Decoder<'_> {
    fn code(&mut self, _: bool, p: u32) -> bool {
        let middle = split(self.low, self.high, p);
        let bit = self.value <= middle;
        if bit {
            self.high = middle;
        } else {
            self.low = middle + 1;
        }
        while (self.low ^ self.high) >> 56 == 0 {
            self.low <<= 8;
            self.high = self.high << 8 | 0xff;
            self.shift();
        }
        bit
    }

    fn spent(&self) -> bool {
        self.missing > self.spare
    }
}

impl<'a> Decoder<'a> {
    pub fn new(input: &'a [u8]) -> Self {
        let mut decoder = Decoder { low: 0, high: u64::MAX, value: 0, input: input.iter(), missing: 0, spare: 8 };
        for _ in 0..8 {
            decoder.shift();
        }
        decoder
    }

    /// The beginning of a longer stream: spent at the first byte it lacks.
    pub fn cut(input: &'a [u8]) -> Self {
        Decoder { spare: 0, ..Decoder::new(input) }
    }

    fn shift(&mut self) {
        let byte = self.input.next().copied().unwrap_or_else(|| {
            self.missing += 1;
            0
        });
        self.value = self.value << 8 | byte as u64;
    }
}

/// A probability that follows the bits it has seen, quickly at first.
#[derive(Clone, Copy)]
pub struct Bit {
    p: u16,
    seen: u16,
}

impl Default for Bit {
    fn default() -> Self {
        Bit { p: (ONE / 2) as u16, seen: 0 }
    }
}

impl Bit {
    pub fn code(&mut self, bits: &mut impl Bits, bit: bool) -> bool {
        let bit = bits.code(bit, self.p as u32);
        let goal = if bit { 65_535 } else { 0 };
        let step = (goal - self.p as i32) * 2 / (2 * self.seen as i32 + 3);
        // Stay a little away from certainty, which would leave no room for the other bit.
        self.p = (self.p as i32 + step).clamp(64, 65_472) as u16;
        self.seen = (self.seen + 1).min(30);
        bit
    }
}

/// Numbers of unknown scale: how many bits they need, then those bits, the first ones modelled.
#[derive(Clone, Default)]
pub struct Number {
    length: [Bit; 31],
    first: [[Bit; 4]; 32],
}

impl Number {
    pub fn code(&mut self, bits: &mut impl Bits, value: u32) -> u32 {
        let value = value.wrapping_add(1);
        let wanted = value.checked_ilog2().unwrap_or(0);
        let mut length = 0;
        while length < 31 && self.length[length as usize].code(bits, length < wanted) {
            length += 1;
        }
        let mut read = 1;
        for i in (0..length).rev() {
            let bit = value >> i & 1 == 1;
            let modelled = read < 4;
            let bit = if modelled { self.first[length as usize][read as usize].code(bits, bit) } else { bits.code(bit, ONE / 2) };
            read = read << 1 | bit as u32;
        }
        read - 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Random;

    #[test]
    fn reads_what_it_wrote() {
        let mut random = Random::from_env("coder");
        for _ in 0..200 {
            let values: Vec<u32> = (0..random.below(300)).map(|_| random.next() as u32 >> random.below(32) >> 1).collect();
            let odds: Vec<u32> = (0..values.len()).map(|_| 1 + random.below(ONE as usize - 1) as u32).collect();
            let write = |bits: &mut dyn FnMut(u32, u32) -> u32| -> Vec<u32> {
                values.iter().zip(&odds).map(|(&v, &p)| bits(v, p)).collect()
            };
            let mut encoder = Encoder::default();
            let mut number = Number::default();
            write(&mut |v, p| {
                encoder.code(v & 1 == 1, p);
                encoder.raw(v & 0xff, 8);
                number.code(&mut encoder, v)
            });
            let size = encoder.size();
            let bytes = encoder.finish();
            assert_eq!(bytes.len(), size);
            let mut decoder = Decoder::new(&bytes);
            let mut number = Number::default();
            write(&mut |v, p| {
                assert_eq!(decoder.code(false, p), v & 1 == 1);
                assert_eq!(decoder.raw(0, 8), v & 0xff);
                assert_eq!(number.code(&mut decoder, 0), v);
                v
            });
        }
    }

    #[test]
    fn certain_bits_cost_nothing() {
        let mut encoder = Encoder::default();
        for _ in 0..1000 {
            encoder.code(true, ONE - 1);
        }
        assert_eq!(encoder.finish().len(), 0);
    }
}
