//! An index as seen from the page: whatever has arrived, decoded once.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use crate::article::{self, Article, GLIMPSE, SLOT};
use crate::coder::Decoder;
use crate::list::{Head, Place, Posting, SHORT, Shape, Trail};
use crate::model::Model;
use crate::outline::{self, Heading};
use crate::root::Root;
use crate::store::{Read, Store};
use crate::text::{fold, term};
use crate::words::{Entry, GIVEN, Page, Span};

pub struct Index {
    pub root: Root,
    /// Lists up to this many bytes are fetched whole, not their head first. The default saves the
    /// median query a round trip at the same median of bytes.
    pub whole: u32,
    model: Model,
    store: Store,
    pages: Cache<Page>,
    heads: Cache<Head>,
    blocks: Cache<Vec<Posting>>,
    places: Cache<Vec<Place>>,
    articles: Cache<Article>,
}

/// Decoded things, by where they start.
struct Cache<T>(RefCell<HashMap<u32, Rc<T>>>);

impl<T> Cache<T> {
    fn get(&self, key: u32, make: impl FnOnce() -> Read<T>) -> Read<Rc<T>> {
        if let Some(known) = self.0.borrow().get(&key) {
            return Ok(known.clone());
        }
        let made = Rc::new(make()?);
        self.0.borrow_mut().insert(key, made.clone());
        Ok(made)
    }
}

impl<T> Default for Cache<T> {
    fn default() -> Self {
        Cache(RefCell::default())
    }
}

/// A form as the dictionary has it.
#[derive(Clone, Debug)]
pub struct Found {
    pub form: String,
    pub term: String,
    pub rank: u32,
    pub uses: u32,
    pub entry: Arc<Entry>,
}

impl Index {
    pub fn open(root: &[u8]) -> Index {
        let (root, model) = Root::default().code(&mut Decoder::new(root));
        Index {
            root,
            whole: 16 << 10,
            model,
            store: Store::default(),
            pages: Cache::default(),
            heads: Cache::default(),
            blocks: Cache::default(),
            places: Cache::default(),
            articles: Cache::default(),
        }
    }

    /// Bytes of the data, `at` bytes from its start.
    pub fn give(&mut self, at: u32, bytes: &[u8]) {
        self.store.give(at, bytes);
    }

    /// Forget everything but the root, as if the page had just been opened.
    pub fn forget(&mut self) {
        self.store = Store::default();
        self.pages = Cache::default();
        self.heads = Cache::default();
        self.blocks = Cache::default();
        self.places = Cache::default();
        self.articles = Cache::default();
    }

    pub fn words(&self, page: usize) -> Read<Rc<Page>> {
        let words = &self.root.words[page];
        self.pages.get(words.at, || {
            let bytes = self.store.get(words.at..words.at + words.size)?;
            Ok(Page::default().code(&mut Decoder::new(bytes), &self.model))
        })
    }

    /// Forms spelt like `folded` when accents are left out.
    pub fn spelt(&self, folded: &str) -> Read<Vec<Found>> {
        if self.root.words.is_empty() {
            return Ok(Vec::new());
        }
        let page = self.words(self.root.words_page(folded))?;
        Ok(found(&page, |form| fold(form) == folded))
    }

    /// The word filed under `key`.
    pub fn filed(&self, key: &str) -> Read<Option<Arc<Entry>>> {
        if self.root.words.is_empty() {
            return Ok(None);
        }
        Ok(self.words(self.root.words_page(key))?.entries.get(key).cloned())
    }

    /// How the blocks of a list are laid out. A short list has only one.
    pub fn head(&self, entry: &Entry) -> Read<Rc<Head>> {
        if entry.holders <= GIVEN {
            let best = entry.given.iter().map(|p| p.level).max().unwrap_or(0);
            return Ok(Rc::new(Head::single(best, 0)));
        }
        let at = self.root.lists + entry.list.at;
        if entry.holders <= SHORT {
            let best = self.block(entry, &Head::single(0, entry.list.size), 0)?.iter().map(|p| p.level).max();
            return Ok(Rc::new(Head::single(best.unwrap_or(0), entry.list.size)));
        }
        self.read_head(at, entry.list)
    }

    /// The same for its occurrences.
    pub fn trail_head(&self, entry: &Entry) -> Read<Rc<Head>> {
        if entry.holders <= SHORT {
            return Ok(Rc::new(Head::single(0, entry.places.size)));
        }
        self.read_head(self.root.places + entry.places.at, entry.places)
    }

    fn read_head(&self, at: u32, span: Span) -> Read<Rc<Head>> {
        self.heads.get(at, || {
            let bytes = self.store.get(at..at + span.head);
            let bytes = bytes.map_err(|_| vec![at..at + if span.size <= self.whole { span.size } else { span.head }])?;
            Ok(Head::default().code(&mut Decoder::new(bytes), self.root.docs))
        })
    }

    pub fn block(&self, entry: &Entry, head: &Head, window: usize) -> Read<Rc<Vec<Posting>>> {
        if entry.holders <= GIVEN {
            return Ok(Rc::new(entry.given.clone()));
        }
        let range = block_range(self.root.lists, entry.list, head, window);
        self.blocks.get(range.start, || {
            let mut bits = Decoder::new(self.store.get(range.clone())?);
            Ok(if entry.holders <= SHORT {
                Shape::default().sparse(&mut bits, &[], 0, entry.holders)
            } else {
                Shape::default().block(&mut bits, &[], head.docs(window, self.root.docs))
            })
        })
    }

    /// Bytes that `block` would need.
    pub fn block_size(&self, head: &Head, window: usize) -> u32 {
        head.windows[window].size
    }

    /// Occurrences of a word in the articles of a block.
    pub fn places(&self, entry: &Entry, head: &Head, window: usize) -> Read<Rc<Vec<Place>>> {
        let holders = self.block(entry, head, window)?;
        let trail = self.trail_head(entry)?;
        let range = block_range(self.root.places, entry.places, &trail, window);
        self.places.get(range.start, || {
            Ok(Trail::default().block(&mut Decoder::new(self.store.get(range.clone())?), &[], &holders))
        })
    }

    pub fn article(&self, doc: u32) -> Read<Rc<Article>> {
        let page = self.root.pages[self.root.page_of(doc)];
        self.articles.get(doc, || self.read_article(doc, page.slots))
    }

    /// An article, or what the first pages of a very long one let see.
    pub fn glimpse(&self, doc: u32) -> Read<Rc<Article>> {
        let page = self.root.pages[self.root.page_of(doc)];
        if page.slots <= GLIMPSE {
            return self.article(doc);
        }
        if let Some(known) = self.articles.0.borrow().get(&doc) {
            return Ok(known.clone());
        }
        Ok(Rc::new(self.read_article(doc, GLIMPSE)?))
    }

    fn read_article(&self, doc: u32, slots: u32) -> Read<Article> {
        let page = self.root.pages[self.root.page_of(doc)];
        let at = page.at * SLOT as u32;
        let bytes = self.store.get(at..at + slots * SLOT as u32)?;
        let bits = if slots < page.slots { Decoder::cut(bytes) } else { Decoder::new(bytes) };
        Ok(article::read(bits, page.first, doc - page.first + 1, &self.model).pop().unwrap_or_default())
    }

    pub fn outline(&self, code: usize) -> Read<Vec<Heading>> {
        let outline = self.root.codes[code].outline;
        let bytes = self.store.get(outline.at..outline.at + outline.size)?;
        Ok(outline::code(&mut Decoder::new(bytes), &[], self.root.codes[code].first, &self.model))
    }
}

pub fn found(page: &Page, wanted: impl Fn(&str) -> bool) -> Vec<Found> {
    let forms = page.forms.iter().filter(|f| wanted(&f.form));
    let found = forms.map(|f| {
        let term = term(&f.form);
        Found { form: f.form.clone(), rank: f.rank, uses: f.uses, entry: page.entries[&term].clone(), term }
    });
    found.collect()
}

fn block_range(area: u32, span: Span, head: &Head, window: usize) -> Range<u32> {
    let window = head.windows[window];
    let at = area + span.at + span.head + window.at;
    at..at + window.size
}
