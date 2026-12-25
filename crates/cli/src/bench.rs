//! Answers to a list of queries, to compare with another implementation, and what they cost.

use std::collections::HashSet;
use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::Instant;

use repere::answer::answer;
use repere::passage::excerpt;

use crate::index::{Cost, Library};

/// Results on a page.
pub const COUNT: usize = 10;

/// One query, for people.
pub fn show(folder: &Path, typed: &str) -> Result<(), Box<dyn Error>> {
    let mut library = Library::open(folder)?;
    let all = 0..library.index.root.docs;
    let start = Instant::now();
    let answer = library.read(|index| answer(index, typed, COUNT, all.clone()));
    let time = start.elapsed();
    for meaning in &answer.results.meanings {
        let choices = meaning.choices.iter().map(|c| format!("{} ({} articles, {}/8)", c.form, c.entry.holders, c.worth));
        println!("{}: {}", meaning.typed, choices.collect::<Vec<_>>().join(", "));
    }
    println!("{} named", answer.named);
    let scores = answer.first.iter().map(|_| 0).chain(answer.results.hits.iter().map(|h| h.score));
    for (shown, score) in answer.first.iter().chain(&answer.shown).zip(scores) {
        let root = &library.index.root;
        println!("\n{score:>6} {} {}", shown.article.num, root.codes[root.code_of(shown.doc)].title);
        let runs = excerpt(&shown.article.text, &answer.terms);
        println!("       {}", runs.iter().map(|r| if r.marked { format!("[{}]", r.text) } else { r.text.clone() }).collect::<String>());
    }
    let Cost { rounds, requests, bytes } = library.cost;
    println!(
        "\n{bytes} bytes in {requests} requests and {rounds} rounds, {} entries read of {}, {time:?}",
        answer.results.read, answer.results.held
    );
    Ok(())
}

/// Every list of the index as its reader decodes it, a JSON line for each term: the term, then
/// 32 times the place of the article, plus its level, for each holder.
pub fn lists(folder: &Path, to: &Path) -> Result<(), Box<dyn Error>> {
    let mut library = Library::open(folder)?;
    library.give_all();
    let mut out = std::io::BufWriter::new(fs::File::create(to)?);
    let (mut seen, mut postings) = (HashSet::new(), 0);
    for page in 0..library.index.root.words.len() {
        let page = library.read(|index| index.words(page));
        for (key, entry) in &page.entries {
            // Words that share a stem may be spelt on several pages, and each has the entry.
            if entry.holders == 0 || !seen.insert(key.clone()) {
                continue;
            }
            let head = library.read(|index| index.head(entry));
            let mut list = Vec::with_capacity(entry.holders as usize);
            // A window that no holder falls in takes no bytes, and has nothing to decode.
            for window in (0..head.windows.len()).filter(|&w| head.windows[w].best > 0) {
                let block = library.read(|index| index.block(entry, &head, window));
                list.extend(block.iter().map(|p| p.doc * 32 + p.level as u32));
            }
            postings += list.len();
            serde_json::to_writer(&mut out, &(key, list))?;
            out.write_all(b"\n")?;
        }
    }
    println!("{} terms, {postings} entries", seen.len());
    Ok(())
}

/// The answers to every line of a file, as JSON lines, and the cost of all of them: alone on a
/// page just opened, then one after the other.
pub fn answers(folder: &Path, queries: &Path, to: &Path) -> Result<(), Box<dyn Error>> {
    let mut library = Library::open(folder)?;
    let all = 0..library.index.root.docs;
    let queries = fs::read_to_string(queries)?;
    let mut out = std::io::BufWriter::new(fs::File::create(to)?);
    let (mut cold, mut warm) = (Vec::new(), Vec::new());
    for typed in queries.lines() {
        library.index.forget();
        let found = library.read(|index| answer(index, typed, COUNT, all.clone()));
        cold.push((library.cost, found.results.read, found.results.held));
        let hits: Vec<_> = found.results.hits.iter().map(|h| (h.doc, h.score)).collect();
        let named: Vec<_> = found.first.iter().map(|s| s.doc).collect();
        serde_json::to_writer(&mut out, &serde_json::json!({ "query": typed, "hits": hits, "named": named }))?;
        out.write_all(b"\n")?;
    }
    library.index.forget();
    for typed in queries.lines() {
        let found = library.read(|index| answer(index, typed, COUNT, all.clone()));
        warm.push((library.cost, found.results.read, found.results.held));
    }
    println!("{} queries       median      95%     most", cold.len());
    for (name, costs) in [("cold", cold), ("warm", warm)] {
        let line = |what: &str, value: &dyn Fn(&(Cost, u32, u32)) -> u32| {
            let mut values: Vec<u32> = costs.iter().map(value).collect();
            values.sort_unstable();
            let at = |share: usize| values.get((values.len() * share / 100).min(values.len().saturating_sub(1))).copied().unwrap_or(0);
            println!("{name} {what:<10} {:>8} {:>8} {:>8}", at(50), at(95), at(100));
        };
        line("bytes", &|c| c.0.bytes);
        line("requests", &|c| c.0.requests);
        line("rounds", &|c| c.0.rounds);
        line("entries", &|c| c.1);
        line("out of", &|c| c.2);
    }
    Ok(())
}
