//! From a word that was typed to the words of the index it may stand for.

use std::cmp::Reverse;
use std::sync::Arc;

use crate::build::{PREFIX, most_used};
use crate::fuzzy::Near;
use crate::index::{Found, Index, found};
use crate::query::Word;
use crate::store::{Read, all};
use crate::text::{fold, term};
use crate::words::Entry;

/// What a word of the index is worth when it stands for the one typed, in eighths.
pub const SAME: u32 = 8;
pub const LONGER: u32 = 6;
pub const CORRECTED: u32 = 4;
/// Corrections tried for a word that the index does not know.
const CORRECTIONS: usize = 3;

#[derive(Clone, Debug)]
pub struct Choice {
    pub form: String,
    pub term: String,
    pub worth: u32,
    pub entry: Arc<Entry>,
}

#[derive(Clone, Debug, Default)]
pub struct Meaning {
    pub typed: String,
    pub choices: Vec<Choice>,
}

/// Every form spelt like `form`. Accents count when some were typed and such a form exists.
pub fn spelt(index: &Index, form: &str) -> Read<Vec<Found>> {
    let folded = fold(form);
    let mut same = index.spelt(&folded)?;
    if folded != form && same.iter().any(|f| f.form == form) {
        same.retain(|f| f.form == form);
    }
    Ok(same)
}

pub fn meaning(index: &Index, word: &Word) -> Read<Meaning> {
    let mut meaning = Meaning { typed: word.form.clone(), choices: Vec::new() };
    let mut add = |form: String, term: String, worth: u32, entry: Arc<Entry>| {
        if entry.holders > 0 && meaning.choices.iter().all(|c| c.term != term) {
            meaning.choices.push(Choice { form, term, worth, entry });
        }
    };
    let folded = fold(&word.form);
    let same = spelt(index, &word.form)?;
    let mut known = same.iter().any(|f| f.entry.holders > 0);
    for found in same {
        add(found.form, found.term, SAME, found.entry);
    }
    let letters = folded.bytes().all(|b| b.is_ascii_lowercase());
    if word.open && letters && folded.len() >= PREFIX {
        let longer = completions(index, &folded)?;
        known |= !longer.is_empty();
        for (found, form) in all(longer.iter().map(|form| spelt(index, form)))?.into_iter().zip(&longer) {
            for found in found.into_iter().filter(|f| f.form == *form) {
                add(found.form, found.term, LONGER, found.entry);
            }
        }
    }
    if !known && letters && folded.len() >= 4 {
        let corrections = corrections(index, &folded)?;
        known = !corrections.is_empty();
        for found in corrections {
            add(found.form, found.term, CORRECTED, found.entry);
        }
    }
    if !known {
        // An inflection that no text uses may still lead to its word.
        let key = term(&word.form);
        if let Some(entry) = index.filed(&key)? {
            add(word.form.clone(), key, SAME, entry);
        }
    }
    Ok(meaning)
}

/// The most used forms that start with `prefix`.
fn completions(index: &Index, prefix: &str) -> Read<Vec<String>> {
    if index.root.words.is_empty() {
        return Ok(Vec::new());
    }
    let at = index.root.words_page(prefix);
    let page = index.words(at)?;
    let runs_over = index.root.words.get(at + 1).is_some_and(|next| next.first.starts_with(prefix) && next.first != prefix);
    if runs_over {
        let known = page.completions.iter().find(|c| c.letters as usize == prefix.len());
        return Ok(known.map(|c| c.forms.clone()).unwrap_or_default());
    }
    let forms = page.forms.iter().filter(|f| fold(&f.form).starts_with(prefix));
    Ok(most_used(forms.map(|f| (f.form.as_str(), f.uses))))
}

/// The known words closest to `folded`: fewest errors first, then most used. The first letter is
/// taken as right. Without that, a word would be looked for on the pages of all twenty-six.
fn corrections(index: &Index, folded: &str) -> Read<Vec<Found>> {
    let words = &index.root.words;
    let initial = &folded[..1];
    let pages: Vec<usize> = (0..words.len())
        .filter(|&i| words[i].first.as_str() <= initial || words[i].first.starts_with(initial))
        .filter(|&i| words.get(i + 1).is_none_or(|next| next.first.as_str() > initial))
        .collect();
    for errors in 1..=if folded.len() < 8 { 1 } else { 2 } {
        let near = Near::new(folded, errors);
        let near_pages =
            pages.iter().filter(|&&i| near.meets(words[i].first.as_str().max(initial), words.get(i + 1).map(|w| w.first.as_str())));
        let mut close = Vec::new();
        for page in all(near_pages.map(|&i| index.words(i)))? {
            close.extend(found(&page, |form| form_near(&near, initial, form)).into_iter().filter(|f| f.uses > 0));
        }
        // The sort is stable, so equally used forms stay in the order of the dictionary.
        close.sort_by_key(|f| Reverse(f.uses));
        close.truncate(CORRECTIONS);
        if !close.is_empty() {
            return Ok(close);
        }
    }
    Ok(Vec::new())
}

fn form_near(near: &Near, initial: &str, form: &str) -> bool {
    let folded = fold(form);
    folded.starts_with(initial) && near.distance(&folded).is_some()
}
