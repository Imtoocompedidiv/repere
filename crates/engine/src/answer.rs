//! Everything the page shows for a query.

use std::ops::Range;
use std::rc::Rc;

use crate::article::Article;
use crate::index::Index;
use crate::meaning::{Meaning, meaning};
use crate::query::Query;
use crate::reference;
use crate::search::{Results, search};
use crate::store::{Read, all};
use crate::text::{fold, term};

#[derive(Default)]
pub struct Answer {
    /// Articles that the query names by their number: how many, and the first ones.
    pub named: usize,
    pub first: Vec<Shown>,
    pub results: Results,
    pub shown: Vec<Shown>,
    /// See `terms`.
    pub terms: Vec<Vec<String>>,
}

pub struct Shown {
    pub doc: u32,
    pub article: Rc<Article>,
}

/// Named articles shown above the results.
const NAMED: usize = 5;

pub fn answer(index: &Index, typed: &str, count: usize, within: Range<u32>) -> Read<Answer> {
    let query = Query::parse(typed);
    let named = reference::named(index, typed).map(|named| named.into_iter().filter(|d| within.contains(d)).collect::<Vec<_>>());
    let results = if query.is_empty() { Ok(Results::default()) } else { search(index, &query, count, within.clone()) };
    let (named, results) = match (named, results) {
        (Ok(named), Ok(results)) => (named, results),
        (named, results) => return Err([named.err(), results.err()].into_iter().flatten().flatten().collect()),
    };
    let show = |doc: u32| Ok(Shown { doc, article: index.glimpse(doc)? });
    let docs = named.iter().take(NAMED).copied().chain(results.hits.iter().map(|h| h.doc));
    let mut first = all(docs.map(show))?;
    let shown = first.split_off(named.len().min(NAMED));

    let terms = gather(&query, &results.meanings);
    Ok(Answer { named: named.len(), first, results, shown, terms })
}

/// What each word searched may stand for, to mark them in a text.
pub fn terms(index: &Index, typed: &str) -> Read<Vec<Vec<String>>> {
    let query = Query::parse(typed);
    let meanings = all(query.words.iter().map(|w| meaning(index, w)))?;
    Ok(gather(&query, &meanings))
}

fn gather(query: &Query, meanings: &[Meaning]) -> Vec<Vec<String>> {
    let words = meanings.iter().map(|m| m.choices.iter().map(|c| c.term.clone()).collect());
    // A phrase may use a form that shares its spelling, not its entry, with the one typed.
    let quoted = query.phrases.iter().flat_map(|p| &p.words).map(|w| vec![term(&w.1), term(&fold(&w.1))]);
    words.chain(quoted).collect()
}
