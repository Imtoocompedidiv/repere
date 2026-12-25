//! What the page loads before the first query: which bytes hold what.

use crate::article::SLOT;
use crate::coder::{Bits, Number};
use crate::list::GLUES;
use crate::model::Model;
use crate::words::{Span, spelling};

/// The data is served as files of this many bytes: a host may refuse or not cache larger ones.
pub const SHARD: usize = 8 << 20;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Root {
    /// Names the files that go with this root.
    pub edition: String,
    /// The day the law is read on, and the archives it comes from.
    pub day: String,
    pub stock: String,
    pub last: String,
    /// Texts that teach the model what the corpus is like.
    pub primer: Vec<String>,
    pub docs: u32,
    pub codes: Vec<Code>,
    /// Pages of the dictionary.
    pub words: Vec<Words>,
    pub pages: Vec<Page>,
    /// The most frequent sequences of function words between two others.
    pub glues: Vec<String>,
    /// Picked so that the hashes of the other sequences all differ.
    pub salt: u32,
    /// Where the lists of articles start, then the occurrences.
    pub lists: u32,
    pub places: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Code {
    pub title: String,
    pub id: String,
    /// Its first article.
    pub first: u32,
    pub outline: Span,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Words {
    /// The shortest beginning of its first form, without accents, that sorts after the page before.
    pub first: String,
    pub at: u32,
    pub size: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub first: u32,
    pub count: u32,
    /// Slots of the file, the first one and how many.
    pub at: u32,
    pub slots: u32,
}

impl Root {
    /// Also gives the model as the primer left it: every page starts from there.
    pub fn code(&self, bits: &mut impl Bits) -> (Root, Model) {
        let mut model = Model::default();
        let mut number = Number::default();
        let mut read = Root::default();
        let count = number.code(bits, self.primer.len() as u32);
        read.primer = (0..count as usize).map(|i| model.block(bits, self.primer.get(i).map_or("", |t| t))).collect();
        let primed = model.clone();

        let mut line = |bits: &mut _, text: &str| model.line(bits, text);
        read.edition = line(bits, &self.edition);
        read.day = line(bits, &self.day);
        read.stock = line(bits, &self.stock);
        read.last = line(bits, &self.last);
        read.docs = number.code(bits, self.docs);

        let mut at = 0;
        let mut size = Number::default();
        for i in 0..number.code(bits, self.codes.len() as u32) as usize {
            let code = self.codes.get(i).cloned().unwrap_or_default();
            let mut kept = Number::default();
            let title = spelling(bits, &mut model, &mut kept, read.codes.last().map_or("", |c| &c.title), &code.title);
            let id = model.line(bits, &code.id);
            let first = number.code(bits, code.first);
            if i == 0 {
                at = bits.raw(code.outline.at, 32);
            }
            let outline = Span { at, head: 0, size: size.code(bits, code.outline.size) };
            at += outline.size;
            read.codes.push(Code { title, id, first, outline });
        }

        for i in 0..number.code(bits, self.glues.len() as u32).min(GLUES) as usize {
            read.glues.push(model.block(bits, self.glues.get(i).map_or("", |g| g)));
        }

        let (mut count, mut slots) = (Number::default(), Number::default());
        let (mut first, mut at) = (0, 0);
        for i in 0..number.code(bits, self.pages.len() as u32) as usize {
            let page = self.pages.get(i).copied().unwrap_or_default();
            let page = Page { first, at, count: count.code(bits, page.count), slots: slots.code(bits, page.slots) };
            (first, at) = (first + page.count, at + page.slots);
            read.pages.push(page);
        }

        let (mut size, mut kept) = (Number::default(), Number::default());
        let mut at = at * SLOT as u32;
        for i in 0..number.code(bits, self.words.len() as u32) as usize {
            let page = self.words.get(i).cloned().unwrap_or_default();
            let first = spelling(bits, &mut model, &mut kept, read.words.last().map_or("", |w| &w.first), &page.first);
            let page = Words { first, at, size: size.code(bits, page.size) };
            at += page.size;
            read.words.push(page);
        }
        read.salt = number.code(bits, self.salt);
        read.lists = bits.raw(self.lists, 32);
        read.places = bits.raw(self.places, 32);
        (read, primed)
    }

    /// The number of a sequence of function words.
    pub fn glue(&self, words: &str) -> u32 {
        let known = self.glues.iter().position(|g| g == words);
        known.map_or_else(|| hash(self.salt, words.as_bytes()).max(GLUES + 1), |i| i as u32)
    }

    /// The page of the dictionary where `folded` is, or would be.
    pub fn words_page(&self, folded: &str) -> usize {
        self.words.partition_point(|w| w.first.as_str() <= folded).saturating_sub(1)
    }

    pub fn page_of(&self, doc: u32) -> usize {
        self.pages.partition_point(|p| p.first <= doc).saturating_sub(1)
    }

    pub fn code_of(&self, doc: u32) -> usize {
        self.codes.partition_point(|c| c.first <= doc).saturating_sub(1)
    }

    /// Articles of a code.
    pub fn docs_of(&self, code: usize) -> std::ops::Range<u32> {
        self.codes[code].first..self.codes.get(code + 1).map_or(self.docs, |c| c.first)
    }
}

/// FNV-1a
pub fn hash(salt: u32, bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5 ^ salt, |h, &b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}
