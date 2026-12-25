//! Articles as the index stores them, in pages that decode on their own.

use crate::coder::{Bit, Bits, Decoder, Encoder, Number};
use crate::day::Day;
use crate::model::Model;
use crate::text;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Article {
    pub num: String,
    /// The number at the end of its Légifrance identifier. It names this version of the article.
    pub id: u32,
    pub from: Day,
    /// The day it stops applying, when that day is already set.
    pub until: Option<Day>,
    /// Headings above it, outermost first.
    pub path: Vec<String>,
    pub text: String,
    pub note: String,
    pub links: Vec<Link>,
    /// Articles that link to this one, in order.
    pub cited_by: Vec<u32>,
}

/// A reference to another article of the index. In a text, only a word that starts with a digit
/// or looks like "l121-1" can open one: a link is worth one bit for each of those.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// Bytes of the text it covers.
    pub start: usize,
    pub end: usize,
    pub to: u32,
}

/// What one page has taught about its own articles.
struct Habits {
    model: Model,
    path_left: Number,
    path_new: Number,
    id_back: Bit,
    id_step: Number,
    same_day: Bit,
    has_end: Bit,
    has_note: Bit,
    is_link: Bit,
    link_words: Number,
    link_back: Bit,
    link_step: Number,
    citing: Number,
    citing_back: Bit,
    citing_step: Number,
    previous: Article,
}

impl Habits {
    fn new(model: &Model) -> Self {
        Habits {
            model: model.clone(),
            path_left: Number::default(),
            path_new: Number::default(),
            id_back: Bit::default(),
            id_step: Number::default(),
            same_day: Bit::default(),
            has_end: Bit::default(),
            has_note: Bit::default(),
            is_link: Bit::default(),
            link_words: Number::default(),
            link_back: Bit::default(),
            link_step: Number::default(),
            citing: Number::default(),
            citing_back: Bit::default(),
            citing_step: Number::default(),
            previous: Article::default(),
        }
    }

    /// Write the article number `at`, or read it when `bits` is a decoder.
    fn code(&mut self, bits: &mut impl Bits, article: &Article, at: u32) -> Article {
        let previous = std::mem::take(&mut self.previous);
        let mut read = Article::default();

        let shared = article.path.iter().zip(&previous.path).take_while(|(a, b)| a == b).count();
        let left = self.path_left.code(bits, (previous.path.len() - shared) as u32) as usize;
        read.path = previous.path[..previous.path.len().saturating_sub(left)].to_vec();
        let new = article.path.len().saturating_sub(read.path.len());
        for _ in 0..self.path_new.code(bits, new as u32) {
            if bits.spent() {
                return read;
            }
            let heading = article.path.get(read.path.len()).map_or("", |h| h);
            read.path.push(self.model.line(bits, heading));
        }

        read.num = self.model.line(bits, &article.num);
        read.id = relative(&mut self.id_back, &mut self.id_step, bits, article.id, previous.id);
        read.from = if self.same_day.code(bits, article.from == previous.from) {
            previous.from
        } else {
            article.from.code(bits)
        };
        if self.has_end.code(bits, article.until.is_some()) {
            read.until = Some(article.until.unwrap_or_default().code(bits));
        }
        read.text = self.model.block(bits, &article.text);
        if bits.spent() {
            return read;
        }
        if self.has_note.code(bits, !article.note.is_empty()) {
            read.note = self.model.block(bits, &article.note);
        }
        read.links = self.links(bits, article, &read.text, at);

        let mut from = at;
        for i in 0..self.citing.code(bits, article.cited_by.len() as u32) as usize {
            if bits.spent() {
                break;
            }
            let doc = article.cited_by.get(i).copied().unwrap_or(0);
            from = if i == 0 {
                relative(&mut self.citing_back, &mut self.citing_step, bits, doc, from)
            } else {
                from + self.citing_step.code(bits, doc.wrapping_sub(from))
            };
            read.cited_by.push(from);
        }
        self.previous = read.clone();
        read
    }

    fn links(&mut self, bits: &mut impl Bits, article: &Article, text: &str, at: u32) -> Vec<Link> {
        let words = text::tokens(text);
        let mut links = Vec::new();
        let mut wanted = article.links.iter().peekable();
        let mut i = 0;
        while i < words.len() {
            let word = &words[i];
            i += 1;
            if !word.form.contains(|c: char| c.is_ascii_digit()) {
                continue;
            }
            let link = wanted.next_if(|l| l.start == word.start);
            if self.is_link.code(bits, link.is_some()) {
                let more = link.map_or(0, |l| words[i..].iter().take_while(|w| w.end <= l.end).count());
                i += (self.link_words.code(bits, more as u32) as usize).min(words.len() - i);
                let to = link.map_or(0, |l| l.to);
                let to = relative(&mut self.link_back, &mut self.link_step, bits, to, at);
                links.push(Link { start: word.start, end: words[i - 1].end, to });
            }
        }
        links
    }
}

/// A number close to another, before or after.
pub fn relative(back: &mut Bit, step: &mut Number, bits: &mut impl Bits, value: u32, near: u32) -> u32 {
    if back.code(bits, value < near) {
        near.wrapping_sub(step.code(bits, near.wrapping_sub(value)))
    } else {
        near.wrapping_add(step.code(bits, value.wrapping_sub(near)))
    }
}

/// Pages are aligned on slots of this many bytes. Showing ten results reads ten pages or so.
pub const SLOT: usize = 1024;
/// Slots of a long article that are read to show an excerpt of it. One that needs more has a page
/// of its own, or showing the next article would mean reading it whole.
pub const GLIMPSE: u32 = 4;

pub struct Page {
    pub count: u32,
    pub bytes: Vec<u8>,
}

/// Fill pages with `articles`, the first of which is number `first`. A page takes one slot of the
/// file, or as many as its first article needs.
pub fn write(articles: &[Article], first: u32, model: &Model) -> Vec<Page> {
    let mut pages = Vec::new();
    let mut start = 0;
    while start < articles.len() {
        let mut habits = Habits::new(model);
        let mut bits = Encoder::default();
        let mut count = 0;
        let mut room = 0;
        for (i, article) in articles.iter().enumerate().skip(start) {
            let before = bits.clone();
            habits.code(&mut bits, article, first + i as u32);
            if count == 0 {
                room = bits.size().next_multiple_of(SLOT);
            } else if bits.size() > room || room > GLIMPSE as usize * SLOT {
                bits = before;
                break;
            }
            count += 1;
        }
        start += count;
        pages.push(Page { count: count as u32, bytes: bits.finish() });
    }
    pages
}

/// The articles of a page, the first of which is number `first`.
pub fn read(mut bits: Decoder, first: u32, count: u32, model: &Model) -> Vec<Article> {
    let mut habits = Habits::new(model);
    (0..count).map(|i| habits.code(&mut bits, &Article::default(), first + i)).collect()
}
