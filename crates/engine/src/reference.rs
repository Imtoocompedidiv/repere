//! Articles asked for by their number: "1240 code civil", "art. L761-1 CJA".

use crate::index::Index;
use crate::query::Reference;
use crate::store::Read;
use crate::text::{fold, is_function_word, number_key, term, tokens};

/// How lawyers shorten the names of the codes. "CPCE" is in use for two of them.
const SHORT_NAMES: &[(&str, &str)] = &[
    ("cc", "LEGITEXT000006070721"),
    ("cciv", "LEGITEXT000006070721"),
    ("ccom", "LEGITEXT000005634379"),
    ("cja", "LEGITEXT000006070933"),
    ("casf", "LEGITEXT000006074069"),
    ("ceseda", "LEGITEXT000006070158"),
    ("coj", "LEGITEXT000006071164"),
    ("ccp", "LEGITEXT000037701019"),
    ("cch", "LEGITEXT000006074096"),
    ("cjpm", "LEGITEXT000039086952"),
    ("cpi", "LEGITEXT000006069414"),
    ("csp", "LEGITEXT000006072665"),
    ("csi", "LEGITEXT000025503132"),
    ("css", "LEGITEXT000006073189"),
    ("cpc", "LEGITEXT000006070716"),
    ("cpp", "LEGITEXT000006071154"),
    ("cibs", "LEGITEXT000044595989"),
    ("cjf", "LEGITEXT000006070249"),
    ("cpcmr", "LEGITEXT000006070302"),
    ("cpmivg", "LEGITEXT000031712069"),
    ("cpce", "LEGITEXT000025024948"),
    ("cpce", "LEGITEXT000006070987"),
    ("crpa", "LEGITEXT000031366350"),
    ("cgct", "LEGITEXT000006070633"),
    ("cgppp", "LEGITEXT000006070299"),
    ("cg3p", "LEGITEXT000006070299"),
    ("cgfp", "LEGITEXT000044416551"),
    ("cgi", "LEGITEXT000006069577"),
    ("lpf", "LEGITEXT000006069583"),
    ("cmf", "LEGITEXT000006072026"),
    ("cp", "LEGITEXT000006070719"),
    ("crpm", "LEGITEXT000022197698"),
    ("ct", "LEGITEXT000006072050"),
    ("ctrav", "LEGITEXT000006072050"),
];

/// The articles that a query names, those of the code that fits best first.
pub fn named(index: &Index, typed: &str) -> Read<Vec<u32>> {
    let Some(reference) = Reference::parse(typed) else { return Ok(Vec::new()) };
    for (key, left) in &reference.readings {
        let codes = codes(index, left);
        if codes.is_empty() {
            continue;
        }
        let Some(entry) = index.filed(key)? else { continue };
        let rank = |doc: u32| codes.iter().position(|&c| c == index.root.code_of(doc));
        let mut found: Vec<(usize, u32)> = entry.named.iter().filter_map(|&doc| Some((rank(doc)?, doc))).collect();
        found.sort_unstable();
        if !found.is_empty() {
            return Ok(found.into_iter().map(|f| f.1).collect());
        }
    }
    Ok(Vec::new())
}

/// The article of a code that has this number.
pub fn numbered(index: &Index, code: usize, num: &str) -> Read<Option<u32>> {
    let Some(key) = number_key(num) else { return Ok(None) };
    let entry = index.filed(&key)?;
    let docs = index.root.docs_of(code);
    Ok(entry.and_then(|e| e.named.iter().copied().find(|d| docs.contains(d))))
}

/// Codes whose title holds all these words, the shortest title first. No word fits every code.
pub fn codes(index: &Index, words: &[String]) -> Vec<usize> {
    let codes = index.root.codes.iter().enumerate();
    let short = |id: &str| SHORT_NAMES.iter().any(|&(name, code)| code == id && [name] == *words);
    let known: Vec<usize> = codes.clone().filter(|(_, c)| short(&c.id)).map(|(i, _)| i).collect();
    if !known.is_empty() {
        return known;
    }
    let mut fit: Vec<(usize, usize)> = codes
        .filter_map(|(i, code)| {
            let title: Vec<String> =
                tokens(&code.title).into_iter().filter(|t| !is_function_word(&fold(&t.form))).map(|t| t.form).collect();
            let same = |word: &str, other: &str| fold(word) == fold(other) || term(word) == term(other);
            words.iter().all(|w| title.iter().any(|t| same(w, t))).then_some((title.len(), i))
        })
        .collect();
    // Without a name, the codes keep their own order. With the whole name of one, no doubt is left.
    if !words.is_empty() {
        fit.sort_unstable();
        if fit.first().is_some_and(|f| f.0 == words.len() + 1) {
            fit.truncate(1);
        }
    }
    fit.into_iter().map(|f| f.1).collect()
}
