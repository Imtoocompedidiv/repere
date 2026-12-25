//! Compression of texts by prediction, for pages of a kilobyte or two.
//!
//! Every bit is guessed from several contexts at once: the last one to five bytes, the current
//! word, the current and the previous word, the last long repeat. A small online network weighs
//! the guesses, after the PAQ family of Matt Mahoney. A page is too short to learn much from, so
//! the model starts from one that has already read a sample of the corpus.
//!
//! All arithmetic is on integers: the page has to decode what another machine encoded.

use crate::coder::Bits;

const CONTEXTS: usize = 7;
/// The contexts, the repeat, and a constant.
const INPUTS: usize = CONTEXTS + 2;
const SLOT_BITS: u32 = 18;
const REPEAT_MIN: usize = 6;
const REPEAT_SLOTS: usize = 1 << 16;

/// 65 536 / (1 + exp(-x / 256)) for x from -2048 to 2048 by steps of 64.
const LOGISTIC: [i32; 65] = [
    22, 28, 36, 47, 60, 77, 98, 126, 162, 208, 267, 342, 439, 562, 720, 922, 1179, 1506, 1921, 2446, 3108, 3938, 4971, 6249, 7812, 9702,
    11955, 14595, 17625, 21025, 24743, 28693, 32768, 36843, 40793, 44511, 47911, 50941, 53581, 55834, 57724, 59287, 60565, 61598, 62428,
    63090, 63615, 64030, 64357, 64614, 64816, 64974, 65097, 65194, 65269, 65328, 65374, 65410, 65438, 65459, 65476, 65489, 65500, 65508,
    65514,
];

/// From the logistic domain, with 8 fractional bits, to a 16-bit probability.
fn squash(x: i32) -> i32 {
    let x = x.clamp(-2047, 2047) + 2048;
    let (i, part) = ((x >> 6) as usize, x & 63);
    (LOGISTIC[i] * (64 - part) + LOGISTIC[i + 1] * part) >> 6
}

/// The inverse of `squash`, for 12-bit probabilities.
fn stretch() -> Vec<i16> {
    let mut table = Vec::with_capacity(4096);
    for x in -2047..=2047 {
        let upto = (squash(x) >> 4) as usize;
        table.resize(table.len().max(upto + 1), x as i16);
    }
    table.resize(4096, 2047);
    table
}

/// 65 536 / (n + 1.5): how much the nth bit seen in a context moves its probability.
const fn steps() -> [i32; 16] {
    let mut steps = [0; 16];
    let mut n = 0;
    while n < 16 {
        steps[n] = 131_072 / (2 * n as i32 + 3);
        n += 1;
    }
    steps
}

const STEPS: [i32; 16] = steps();
const MOST_SEEN: u16 = 14;

#[derive(Clone)]
pub struct Model {
    stretch: Vec<i16>,
    /// What followed each context: a 12-bit probability, then how many bits it was drawn from.
    slots: Vec<u16>,
    weights: Vec<i32>,
    /// Set of weights in use: by state of the repeat and bits of the current byte.
    set: usize,
    inputs: [i32; INPUTS],
    mixed: i32,
    hashes: [u32; CONTEXTS],
    /// Slots of the current half byte in each context, sixteen of them side by side: looking
    /// them up is most of the work, so it is done twice a byte and not at every bit.
    rows: [usize; CONTEXTS],
    at: [usize; CONTEXTS],
    history: Vec<u8>,
    /// Where the last six bytes were last seen.
    seen: Vec<u32>,
    repeat: usize,
    repeat_len: usize,
    word: u32,
    last_word: u32,
    /// Bits of the current byte, behind a leading 1.
    partial: usize,
}

impl Default for Model {
    fn default() -> Self {
        let mut model = Model {
            stretch: stretch(),
            slots: vec![2048 << 4; CONTEXTS << SLOT_BITS],
            weights: vec![(1 << 16) / 4; 3 * 256 * INPUTS],
            set: 0,
            inputs: [0; INPUTS],
            mixed: 0,
            hashes: [0; CONTEXTS],
            rows: [0; CONTEXTS],
            at: [0; CONTEXTS],
            history: Vec::new(),
            seen: vec![0; REPEAT_SLOTS],
            repeat: 0,
            repeat_len: 0,
            word: 0,
            last_word: 0,
            partial: 1,
        };
        model.hash_contexts();
        model
    }
}

impl Model {
    /// Read a text for what it teaches.
    pub fn learn(&mut self, text: &[u8]) {
        for &byte in text {
            for i in (0..8).rev() {
                self.guess();
                self.update(byte >> i & 1 == 1);
            }
        }
    }

    /// A text without line breaks.
    pub fn line(&mut self, bits: &mut impl Bits, text: &str) -> String {
        self.until(bits, text, b'\n')
    }

    /// A text that may have several lines.
    pub fn block(&mut self, bits: &mut impl Bits, text: &str) -> String {
        self.until(bits, text, 0)
    }

    fn until(&mut self, bits: &mut impl Bits, text: &str, end: u8) -> String {
        debug_assert!(!text.as_bytes().contains(&end));
        let mut read = Vec::with_capacity(text.len());
        for i in 0.. {
            let byte = self.byte(bits, text.as_bytes().get(i).copied().unwrap_or(end));
            if byte == end || bits.spent() {
                break;
            }
            read.push(byte);
        }
        // A stream that was cut may stop inside a letter.
        let whole = std::str::from_utf8(&read).map_or_else(|e| e.valid_up_to(), str::len);
        read.truncate(whole);
        String::from_utf8(read).unwrap_or_default()
    }

    fn byte(&mut self, bits: &mut impl Bits, byte: u8) -> u8 {
        (0..8).rev().fold(0, |read, i| {
            let odds = self.guess();
            let bit = bits.code(byte >> i & 1 == 1, odds);
            self.update(bit);
            read << 1 | bit as u8
        })
    }

    fn guess(&mut self) -> u32 {
        if self.partial == 1 || self.partial >> 4 == 1 {
            for i in 0..CONTEXTS {
                let hash = self.hashes[i].wrapping_add(self.partial as u32).wrapping_mul(0x9e37_79b1);
                self.rows[i] = i << SLOT_BITS | (hash >> (32 - SLOT_BITS)) as usize & !15;
            }
        }
        // The bits of the current half byte, behind a leading 1.
        let half = if self.partial < 16 { self.partial } else { leading_one(self.partial) };
        for i in 0..CONTEXTS {
            self.at[i] = self.rows[i] | half;
            self.inputs[i] = self.stretch[(self.slots[self.at[i]] >> 4) as usize] as i32;
        }
        let trust = 64 * self.repeat_len.min(24) as i32;
        self.inputs[CONTEXTS] = match self.announced() {
            Some(true) => trust,
            Some(false) => -trust,
            None => 0,
        };
        self.inputs[CONTEXTS + 1] = 256;
        let repeat = (self.repeat_len > 0) as usize + (self.repeat_len >= 16) as usize;
        self.set = (repeat * 256 + self.partial) * INPUTS;
        let weights = &self.weights[self.set..][..INPUTS];
        let sum: i64 = weights.iter().zip(&self.inputs).map(|(&w, &x)| w as i64 * x as i64).sum();
        self.mixed = ((sum >> 16) as i32).clamp(-2047, 2047);
        squash(self.mixed) as u32
    }

    /// The bit that the last repeat announces, if it was right about the bits before.
    fn announced(&self) -> Option<bool> {
        if self.repeat_len == 0 {
            return None;
        }
        let expected = self.history[self.repeat] as usize | 256;
        let known = self.partial.ilog2();
        (expected >> (8 - known) == self.partial).then(|| expected >> (7 - known) & 1 == 1)
    }

    fn update(&mut self, bit: bool) {
        let error = ((bit as i32) << 16) - squash(self.mixed);
        for (w, &x) in self.weights[self.set..][..INPUTS].iter_mut().zip(&self.inputs) {
            *w += (x * error + (1 << 13)) >> 14;
        }
        let goal = if bit { 4095 } else { 0 };
        for &at in &self.at {
            let slot = &mut self.slots[at];
            let (p, seen) = ((*slot >> 4) as i32, *slot & 15);
            let p = p + (((goal - p) * STEPS[seen as usize] + (1 << 15)) >> 16);
            *slot = (p as u16) << 4 | (seen + 1).min(MOST_SEEN);
        }
        self.partial = self.partial << 1 | bit as usize;
        if self.partial > 255 {
            self.remember(self.partial as u8);
            self.partial = 1;
            self.hash_contexts();
        }
    }

    fn remember(&mut self, byte: u8) {
        if self.repeat_len > 0 && self.history[self.repeat] == byte {
            self.repeat_len += 1;
            self.repeat += 1;
        } else {
            self.repeat_len = 0;
        }
        self.history.push(byte);
        let n = self.history.len();
        if n >= REPEAT_MIN {
            let slot = &mut self.seen[(hash(&self.history[n - REPEAT_MIN..]) >> 16) as usize % REPEAT_SLOTS];
            if self.repeat_len == 0 {
                self.repeat = *slot as usize;
                let before = self.history[..self.repeat].iter().rev();
                self.repeat_len = before.zip(self.history.iter().rev()).take(32).take_while(|(a, b)| a == b).count();
            }
            *slot = n as u32;
        }
        // Accented letters are two bytes above 127, so this holds words together.
        if byte.is_ascii_alphabetic() || byte > 127 {
            self.word = (self.word + byte.to_ascii_lowercase() as u32 + 1).wrapping_mul(0x2f0b_4c47);
        } else if self.word != 0 {
            self.last_word = self.word;
            self.word = 0;
        }
    }

    fn hash_contexts(&mut self) {
        let n = self.history.len();
        let last = |k: usize| hash(&self.history[n.saturating_sub(k)..]);
        self.hashes = [
            last(1),
            last(2),
            last(3),
            last(4),
            last(5),
            self.word.wrapping_mul(0x1656_67b1),
            (self.word ^ self.last_word.rotate_left(9)).wrapping_mul(0x27d4_eb2f),
        ];
    }
}

/// What follows the first half byte, behind a 1 of its own: 1abcdxy gives 1xy.
fn leading_one(partial: usize) -> usize {
    let bits = partial.ilog2() - 4;
    1 << bits | partial & ((1 << bits) - 1)
}

fn hash(bytes: &[u8]) -> u32 {
    let mixed = bytes.iter().fold(bytes.len() as u32, |h, &b| (h ^ b as u32).wrapping_mul(0x0100_0193).rotate_left(5));
    mixed.wrapping_mul(0x9e37_79b1)
}
