//! The best articles for a query, reading as little of the lists as possible.
//!
//! The head of each list bounds what the word can be worth in every window of 128 articles or
//! more. Adding these bounds up tells which windows may hold one of the best articles; only the
//! blocks of those are fetched, the most promising first, in rounds that double in size. An
//! article is settled when nothing that could change its rank is missing, and the search ends
//! when all that remain in the running are settled: the answer is that of a full reading.
//!
//! The bounds are those of block-max indexes (Ding and Suel, 2011). They are used window by
//! window, as in block-max pruning (Mallia, Suel and Tonellotto, 2024), and not to move a cursor
//! through the lists: a cursor would need the answer to one request to know the next.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use crate::index::Index;
use crate::list::{FINEST, Head, Place, Posting};
use crate::meaning::{self, Meaning, SAME};
use crate::query::{Phrase, Query};
use crate::score::rarity;
use crate::store::{Ranges, Read, all};
use crate::words::Entry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub doc: u32,
    pub score: u32,
}

#[derive(Debug, Default)]
pub struct Results {
    /// Best first; equal scores in the order of the codes.
    pub hits: Vec<Hit>,
    pub meanings: Vec<Meaning>,
    /// Entries of the lists that were read, out of all those of the words searched.
    pub read: u32,
    pub held: u32,
    /// For each window of 128 articles: the best score it may hold, and whether it was read.
    pub windows: Vec<(u32, bool)>,
}

/// Bytes of blocks asked for in the first round.
const FIRST_ROUND: u32 = 8 << 10;

struct List {
    entry: Arc<Entry>,
    head: Rc<Head>,
    /// The blocks that have arrived. Empty ones always have.
    blocks: Vec<Option<Rc<Vec<Posting>>>>,
}

/// A word that adds to the score: the best of the lists it may stand for.
struct Clause {
    lists: Vec<(usize, u32)>,
}

/// Words that an article must hold in a row, or must not.
struct Filter {
    wanted: bool,
    words: Vec<FilterWord>,
    /// Any occurrence will do, in the headings too.
    anywhere: bool,
}

struct FilterWord {
    glue: u32,
    /// Lists and which of their forms count.
    lists: Vec<(usize, Vec<u32>)>,
}

struct Search<'a> {
    index: &'a Index,
    lists: Vec<List>,
    clauses: Vec<Clause>,
    filters: Vec<Filter>,
    within: Range<u32>,
}

/// The `count` best articles among those of `within`.
pub fn search(index: &Index, query: &Query, count: usize, within: Range<u32>) -> Read<Results> {
    let meanings = all(query.words.iter().map(|w| meaning::meaning(index, w)))?;
    let phrases = |list: &[Phrase]| all(list.iter().flat_map(|p| &p.words).map(|w| meaning::spelt(index, &w.1)));
    let (wanted, unwanted) = (phrases(&query.phrases)?, phrases(&query.without)?);

    let mut entries: Vec<(String, Arc<Entry>)> = Vec::new();
    let mut number = |term: &str, entry: &Arc<Entry>| {
        entries.iter().position(|e| e.0 == term).unwrap_or_else(|| {
            entries.push((term.into(), entry.clone()));
            entries.len() - 1
        })
    };
    let docs = index.root.docs;
    let mut clauses = Vec::new();
    let mut clause = |choices: Vec<(usize, u32, u32)>| {
        // Every reading of a word weighs the same, or a rare misreading would win over it.
        let holders = choices.iter().map(|c| c.2).max().unwrap_or(docs);
        let weight = rarity(docs, holders.min(docs));
        clauses.push(Clause { lists: choices.into_iter().map(|(list, worth, _)| (list, (weight * worth / SAME).max(1))).collect() });
    };
    for meaning in meanings.iter().filter(|m| !m.choices.is_empty()) {
        clause(meaning.choices.iter().map(|c| (number(&c.term, &c.entry), c.worth, c.entry.holders)).collect());
    }
    let mut filters = Vec::new();
    for (phrases, found, wanted) in [(&query.phrases, wanted, true), (&query.without, unwanted, false)] {
        let mut found = found.into_iter();
        for phrase in phrases {
            let mut words = Vec::new();
            for ((glue, _), found) in phrase.words.iter().zip(&mut found) {
                let mut lists: BTreeMap<usize, (u32, Vec<u32>)> = BTreeMap::new();
                for form in found.iter().filter(|f| f.uses > 0) {
                    let list = lists.entry(number(&form.term, &form.entry)).or_default();
                    list.0 = form.entry.holders;
                    list.1.push(form.rank);
                }
                if wanted && !lists.is_empty() {
                    clause(lists.iter().map(|(&list, &(holders, _))| (list, SAME, holders)).collect());
                }
                words.push(FilterWord {
                    glue: index.root.glue(glue),
                    lists: lists.into_iter().map(|(list, (_, ranks))| (list, ranks)).collect(),
                });
            }
            filters.push(Filter { wanted, anywhere: !wanted && words.len() == 1, words });
        }
    }

    // Heads of occurrences are only read for phrases, but then at once.
    let mut trailed: Vec<usize> =
        filters.iter().filter(|f| !f.anywhere).flat_map(|f| f.words.iter().flat_map(|w| w.lists.iter().map(|l| l.0))).collect();
    trailed.sort_unstable();
    trailed.dedup();
    let heads = all(entries.iter().map(|e| index.head(&e.1)));
    let trails = all(trailed.iter().map(|&l| index.trail_head(&entries[l].1)));
    let heads = match (heads, trails) {
        (Ok(heads), Ok(_)) => heads,
        (heads, trails) => return Err([heads.err(), trails.err()].into_iter().flatten().flatten().collect()),
    };
    let lists = entries.into_iter().zip(heads).map(|((_, entry), head)| {
        let block = |w: usize| if head.windows[w].best == 0 { Some(Rc::default()) } else { index.block(&entry, &head, w).ok() };
        List { blocks: (0..head.windows.len()).map(block).collect(), entry, head }
    });
    let search = Search { index, lists: lists.collect(), clauses, filters, within };
    let (hits, windows) = search.run(count)?;
    let held = search.lists.iter().map(|l| l.entry.holders).sum();
    let read = search.lists.iter().flat_map(|l| &l.blocks).flatten().map(|b| b.len() as u32).sum();
    Ok(Results { hits, meanings, read, held, windows })
}

/// What is known of the articles of one window.
struct Window {
    docs: Range<u32>,
    /// Best contribution seen for each clause and article.
    known: Vec<Vec<u32>>,
    /// Best contribution that each clause may still get from missing blocks.
    hidden: Vec<u32>,
}

const WINDOW: u32 = 1 << FINEST;

enum Passes {
    Yes,
    No,
    /// These bytes would tell.
    Unknown(Ranges),
}

impl Search<'_> {
    fn run(&self, count: usize) -> Read<(Vec<Hit>, Vec<(u32, bool)>)> {
        let docs = self.index.root.docs;
        let bounds: Vec<u32> = (0..docs.div_ceil(WINDOW)).map(|w| self.bound(w)).collect();
        let mut order: Vec<u32> = (0..bounds.len() as u32).filter(|&w| bounds[w as usize] > 0).collect();
        order.sort_by_key(|&w| Reverse(bounds[w as usize]));

        // First pass: the best articles as far as we know, which sets the score to beat.
        let mut best: BinaryHeap<Reverse<(u32, Reverse<u32>)>> = BinaryHeap::new();
        let beats = |best: &BinaryHeap<Reverse<(u32, Reverse<u32>)>>, score: u32, doc: u32| {
            score > 0 && (best.len() < count || best.peek().is_some_and(|worst| (score, Reverse(doc)) > worst.0))
        };
        let mut seen = 0;
        for &w in &order {
            if !beats(&best, bounds[w as usize], w * WINDOW) {
                break;
            }
            seen += 1;
            let window = self.window(w);
            for doc in window.docs.clone() {
                let score = window.score(doc);
                if beats(&best, score, doc) && matches!(self.passes(doc), Passes::Yes) {
                    best.push(Reverse((score, Reverse(doc))));
                    if best.len() > count {
                        best.pop();
                    }
                }
            }
        }

        // Second pass: what is missing to settle the articles that may still do better.
        let loaded: u32 = self
            .lists
            .iter()
            .map(|l| (0..l.blocks.len()).filter(|&b| l.blocks[b].is_some()).map(|b| self.index.block_size(&l.head, b)).sum::<u32>())
            .sum();
        let round = FIRST_ROUND.max(2 * loaded);
        let mut needed: Ranges = Vec::new();
        for &w in &order[..seen] {
            if needed.iter().map(|r| r.len() as u32).sum::<u32>() >= round {
                break;
            }
            if beats(&best, bounds[w as usize], w * WINDOW) {
                let window = self.window(w);
                for doc in window.docs.clone() {
                    if beats(&best, window.most(doc), doc) {
                        needed.extend(self.missing(&window, doc));
                    }
                }
                needed.sort_unstable_by_key(|r| (r.start, r.end));
                needed.dedup();
            }
        }
        if !needed.is_empty() {
            return Err(needed);
        }
        let mut hits: Vec<Hit> = best.into_iter().map(|Reverse((score, Reverse(doc)))| Hit { doc, score }).collect();
        hits.sort_by_key(|h| (Reverse(h.score), h.doc));
        let windows = (0..).zip(bounds).map(|(w, _)| self.summary(w)).collect();
        Ok((hits, windows))
    }

    /// No article of the window can score more.
    fn bound(&self, w: u32) -> u32 {
        let from = w * WINDOW;
        if from >= self.within.end || from + WINDOW <= self.within.start {
            return 0;
        }
        let best = |&(list, weight): &(usize, u32)| {
            let head = &self.lists[list].head;
            weight * head.windows[head.window_of(from)].best as u32
        };
        self.clauses.iter().map(|c| c.lists.iter().map(best).max().unwrap_or(0)).sum()
    }

    fn window(&self, w: u32) -> Window {
        let docs = (w * WINDOW).max(self.within.start)..((w + 1) * WINDOW).min(self.within.end);
        let mut window = Window { known: vec![vec![0; docs.len()]; self.clauses.len()], hidden: vec![0; self.clauses.len()], docs };
        for (c, clause) in self.clauses.iter().enumerate() {
            for &(list, weight) in &clause.lists {
                let List { head, blocks, .. } = &self.lists[list];
                let b = head.window_of(w * WINDOW);
                match &blocks[b] {
                    Some(postings) => {
                        for posting in within(postings, &window.docs) {
                            let known = &mut window.known[c][(posting.doc - window.docs.start) as usize];
                            *known = (*known).max(weight * posting.level as u32);
                        }
                    }
                    None => window.hidden[c] = window.hidden[c].max(weight * head.windows[b].best as u32),
                }
            }
        }
        window
    }

    /// What it takes to know the score of an article for sure.
    fn missing(&self, window: &Window, doc: u32) -> Ranges {
        let mut ranges = match self.passes(doc) {
            Passes::No => return Vec::new(),
            Passes::Yes => Vec::new(),
            Passes::Unknown(ranges) => ranges,
        };
        for (c, clause) in self.clauses.iter().enumerate() {
            let known = window.known[c][(doc - window.docs.start) as usize];
            for &(list, weight) in &clause.lists {
                let List { entry, head, blocks } = &self.lists[list];
                let b = head.window_of(doc);
                if blocks[b].is_none() && weight * head.windows[b].best as u32 > known {
                    ranges.extend(self.index.block(entry, head, b).err().into_iter().flatten());
                }
            }
        }
        ranges
    }

    /// Does the article hold the phrases asked for, and none of what is excluded?
    fn passes(&self, doc: u32) -> Passes {
        let mut unknown = Vec::new();
        for filter in &self.filters {
            match self.holds(filter, doc) {
                Err(ranges) => unknown.extend(ranges),
                Ok(holds) if holds != filter.wanted => return Passes::No,
                Ok(_) => {}
            }
        }
        if unknown.is_empty() { Passes::Yes } else { Passes::Unknown(unknown) }
    }

    fn holds(&self, filter: &Filter, doc: u32) -> Read<bool> {
        // An article that lacks one of the words is settled, whatever is missing for the others.
        let mut unknown = Vec::new();
        for word in &filter.words {
            let mut missing = Vec::new();
            let mut present = false;
            for (list, _) in &word.lists {
                let List { entry, head, blocks } = &self.lists[*list];
                let b = head.window_of(doc);
                match &blocks[b] {
                    Some(postings) => present |= postings.binary_search_by_key(&doc, |p| p.doc).is_ok(),
                    None => missing.extend(self.index.block(entry, head, b).err().into_iter().flatten()),
                }
            }
            if !present && missing.is_empty() {
                return Ok(false);
            }
            unknown.extend(missing);
        }
        if !unknown.is_empty() {
            return Err(unknown);
        }
        if filter.anywhere {
            return Ok(true);
        }
        let mut places = Vec::new();
        for word in &filter.words {
            let lists = word.lists.iter().map(|(list, ranks)| {
                let List { entry, head, .. } = &self.lists[*list];
                if head.windows[head.window_of(doc)].best == 0 {
                    return Ok((Rc::default(), ranks));
                }
                Ok((self.index.places(entry, head, head.window_of(doc))?, ranks))
            });
            places.push(all(lists));
        }
        Ok(in_a_row(filter, &all(places)?, doc))
    }

    fn summary(&self, w: u32) -> (u32, bool) {
        let from = w * WINDOW;
        if self.bound(w) == 0 {
            return (0, false);
        }
        let window = self.window(w);
        let most = window.docs.clone().map(|doc| window.most(doc)).max().unwrap_or(0);
        let lists = self.clauses.iter().flat_map(|c| &c.lists).map(|l| &self.lists[l.0]);
        (most, lists.into_iter().all(|l| l.blocks[l.head.window_of(from)].is_some()))
    }
}

type Found<'a> = Vec<(Rc<Vec<Place>>, &'a Vec<u32>)>;

/// Is there a place where the words of the phrase follow one another?
fn in_a_row(filter: &Filter, places: &[Found], doc: u32) -> bool {
    let mut ends: Vec<u32> = Vec::new();
    for (i, (word, lists)) in filter.words.iter().zip(places).enumerate() {
        let mut next = Vec::new();
        for (places, ranks) in lists {
            let start = places.partition_point(|p| p.doc < doc);
            for place in places[start..].iter().take_while(|p| p.doc == doc).filter(|p| ranks.contains(&p.rank)) {
                if i == 0 || place.glue == word.glue && place.at > 0 && ends.contains(&(place.at - 1)) {
                    next.push(place.at);
                }
            }
        }
        ends = next;
    }
    !ends.is_empty()
}

impl Window {
    fn score(&self, doc: u32) -> u32 {
        self.known.iter().map(|k| k[(doc - self.docs.start) as usize]).sum()
    }

    /// The most it may score, given what is missing.
    fn most(&self, doc: u32) -> u32 {
        self.known.iter().zip(&self.hidden).map(|(k, &h)| k[(doc - self.docs.start) as usize].max(h)).sum()
    }
}

fn within<'a>(postings: &'a [Posting], docs: &Range<u32>) -> &'a [Posting] {
    let from = postings.partition_point(|p| p.doc < docs.start);
    let to = postings.partition_point(|p| p.doc < docs.end);
    &postings[from..to]
}
