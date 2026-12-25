//! From the words of each article to the articles of each word.

use std::collections::BTreeMap;

use crate::analysis::Analysis;
use crate::list::Posting;
use crate::score::Settings;
use crate::text::term;

/// One occurrence of a word in the text of an article.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub doc: u32,
    /// Position among the searchable words of the text.
    pub at: u32,
    /// Which form of the word it is, the most frequent being 0.
    pub rank: u32,
    pub glue: u32,
}

#[derive(Default)]
pub struct Inverted {
    /// Entry of the index that each form is filed under.
    pub term_of: Vec<u32>,
    pub rank_of: Vec<u32>,
    /// Occurrences of each form, headings included.
    pub uses: Vec<u32>,
    pub terms: Vec<Term>,
}

#[derive(Default)]
pub struct Term {
    pub key: String,
    pub postings: Vec<Posting>,
    pub places: Vec<Place>,
}

pub fn invert(analysis: &Analysis, settings: &Settings) -> Inverted {
    let mut keys: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, form) in analysis.forms.iter().enumerate() {
        keys.entry(term(form)).or_default().push(i);
    }
    let mut out = Inverted {
        term_of: vec![0; analysis.forms.len()],
        rank_of: vec![0; analysis.forms.len()],
        uses: vec![0; analysis.forms.len()],
        terms: Vec::with_capacity(keys.len()),
    };
    let mut totals = [0u64; 4];
    for article in &analysis.articles {
        for (total, words) in totals.iter_mut().zip(&article.headings) {
            *total += words.len() as u64;
            words.iter().for_each(|&f| out.uses[f as usize] += 1);
        }
        totals[3] += article.text.len() as u64;
        article.text.iter().for_each(|w| out.uses[w.form as usize] += 1);
    }
    let averages = totals.map(|t| t as f64 / analysis.articles.len().max(1) as f64);

    for (key, mut forms) in keys {
        forms.sort_by_key(|&f| (std::cmp::Reverse(out.uses[f]), f));
        for (rank, &form) in forms.iter().enumerate() {
            out.term_of[form] = out.terms.len() as u32;
            out.rank_of[form] = rank as u32;
        }
        out.terms.push(Term { key, ..Term::default() });
    }

    let mut held: Vec<(u32, usize)> = Vec::new();
    for (doc, article) in analysis.articles.iter().enumerate() {
        let doc = doc as u32;
        held.clear();
        for (field, words) in article.headings.iter().enumerate() {
            held.extend(words.iter().map(|&f| (out.term_of[f as usize], field)));
        }
        for (at, word) in article.text.iter().enumerate() {
            let term = out.term_of[word.form as usize];
            held.push((term, 3));
            let rank = out.rank_of[word.form as usize];
            out.terms[term as usize].places.push(Place { doc, at: at as u32, rank, glue: word.glue });
        }
        held.sort_unstable();
        let lengths = [0, 1, 2, 3].map(|f| article.headings.get(f).map_or(article.text.len(), Vec::len) as u32);
        for same in held.chunk_by(|a, b| a.0 == b.0) {
            let mut counts = [0; 4];
            same.iter().for_each(|&(_, field)| counts[field] += 1);
            let level = settings.level(counts, lengths, averages) as u8;
            out.terms[same[0].0 as usize].postings.push(Posting { doc, level });
        }
    }
    out
}
