//! The dictionary, in pages: every form of every word, in alphabetical order without accents,
//! and where to find the articles that hold it.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::article::relative;
use crate::coder::{Bit, Bits, Number};
use crate::list::{Posting, Shape};
use crate::model::Model;
use crate::text::term;

/// Bytes of the index. The first ones may be a head that tells how to read the others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Span {
    pub at: u32,
    pub head: u32,
    pub size: u32,
}

/// Up to this many holders, a word needs no list: they are given on the spot.
pub const GIVEN: u32 = 4;

/// What the index knows about a word.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub holders: u32,
    pub given: Vec<Posting>,
    pub list: Span,
    pub places: Span,
    /// Articles whose number is this word.
    pub named: Vec<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Form {
    pub form: String,
    /// Which form of its word this is, the most frequent being 0.
    pub rank: u32,
    pub uses: u32,
}

/// A prefix that runs over the end of the page, and the most used forms that start with it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Completion {
    pub letters: u32,
    pub forms: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub forms: Vec<Form>,
    /// Entries by word: those of the forms above, and those of words whose key would sort here
    /// although none of their forms do.
    pub entries: BTreeMap<String, Arc<Entry>>,
    pub completions: Vec<Completion>,
}

#[derive(Default)]
struct Habits {
    more: [Bit; 3],
    kept: Number,
    rank: Number,
    uses: Number,
    holders: Number,
    back: Bit,
    step: [Number; 2],
    head: [Number; 2],
    size: [Number; 2],
    shape: Shape,
    named: Number,
    name: Number,
    letters: Number,
    count: Number,
}

impl Page {
    /// `model` has read the primer.
    pub fn code(&self, bits: &mut impl Bits, model: &Model) -> Page {
        let mut h = Habits::default();
        let mut model = model.clone();
        let mut read = Page::default();
        // Lists are stored in the order of the dictionary: each starts where the one before ends.
        let mut next = [0, 0];
        for (i, next) in next.iter_mut().enumerate() {
            let first = self.forms.first().map(|f| &self.entries[&term(&f.form)]);
            *next = bits.raw(first.map_or(0, |e| [e.list.at, e.places.at][i]), 32);
        }

        let mut last = String::new();
        let mut wanted = self.forms.iter();
        loop {
            let form = wanted.next();
            if !h.more[0].code(bits, form.is_some()) || bits.spent() {
                break;
            }
            let form = form.cloned().unwrap_or_default();
            last = spelling(bits, &mut model, &mut h.kept, &last, &form.form);
            read.forms.push(Form { form: last.clone(), rank: h.rank.code(bits, form.rank), uses: h.uses.code(bits, form.uses) });
            let key = term(&last);
            if !read.entries.contains_key(&key) {
                let entry = h.entry(bits, self.entries.get(&key), &mut next);
                read.entries.insert(key, Arc::new(entry));
            }
        }
        let mut others = self.entries.iter().filter(|(key, _)| !read.entries.contains_key(*key)).collect::<Vec<_>>().into_iter();
        last.clear();
        loop {
            let other = others.next();
            if !h.more[1].code(bits, other.is_some()) || bits.spent() {
                break;
            }
            last = spelling(bits, &mut model, &mut h.kept, &last, other.map_or("", |o| o.0));
            let entry = h.entry(bits, other.map(|o| o.1), &mut next);
            read.entries.insert(last.clone(), Arc::new(entry));
        }
        let mut completions = self.completions.iter();
        loop {
            let completion = completions.next();
            if !h.more[2].code(bits, completion.is_some()) || bits.spent() {
                break;
            }
            let letters = h.letters.code(bits, completion.map_or(0, |c| c.letters));
            let forms = completion.map_or(&[][..], |c| &c.forms);
            let count = h.count.code(bits, forms.len() as u32);
            let forms = (0..count as usize).map(|i| model.line(bits, forms.get(i).map_or("", |f| f))).collect();
            read.completions.push(Completion { letters, forms });
        }
        read
    }
}

/// A word that starts like the one before it.
pub fn spelling(bits: &mut impl Bits, model: &mut Model, kept: &mut Number, last: &str, word: &str) -> String {
    let shared = word.bytes().zip(last.bytes()).take_while(|(a, b)| a == b).count();
    let shared = (0..=shared).rev().find(|&n| last.is_char_boundary(n) && word.is_char_boundary(n)).unwrap_or(0);
    let shared = (kept.code(bits, shared as u32) as usize).min(last.len());
    let start = last.get(..shared).unwrap_or("");
    // The model has to see how the word starts to guess how it goes on.
    model.learn(start.as_bytes());
    let rest = model.line(bits, word.get(shared..).unwrap_or(""));
    [start, &rest].concat()
}

impl Habits {
    fn entry(&mut self, bits: &mut impl Bits, wanted: Option<&Arc<Entry>>, next: &mut [u32; 2]) -> Entry {
        let wanted = wanted.map(|e| (**e).clone()).unwrap_or_default();
        let mut read = Entry { holders: self.holders.code(bits, wanted.holders), ..Entry::default() };
        if read.holders <= GIVEN {
            read.given = self.shape.sparse(bits, &wanted.given, 0, read.holders);
        }
        for (i, (span, wanted)) in [(&mut read.list, wanted.list), (&mut read.places, wanted.places)].into_iter().enumerate() {
            if read.holders <= if i == 0 { GIVEN } else { 0 } {
                continue;
            }
            // Zero but for a word met on an earlier page.
            span.at = relative(&mut self.back, &mut self.step[i], bits, wanted.at, next[i]);
            span.head = self.head[i].code(bits, wanted.head);
            span.size = self.size[i].code(bits, wanted.size);
            next[i] = next[i].max(span.at.saturating_add(span.size));
        }
        let mut from = 0;
        for i in 0..self.named.code(bits, wanted.named.len() as u32) as usize {
            from += self.name.code(bits, wanted.named.get(i).copied().unwrap_or(0).wrapping_sub(from));
            read.named.push(from);
        }
        read
    }
}
