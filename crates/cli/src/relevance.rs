//! Does the right article come first? Judged on questions that others have asked and answered.
//!
//! Service-Public.fr explains the law to the public. The title of each sheet is a question put
//! in everyday words, and the sheet ends with the articles that answer it, some of them with a
//! few words that say what they are about. Both make queries whose answers nobody here chose.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};
use std::error::Error;
use std::fs;
use std::path::Path;

use repere::analysis::analyse;
use repere::answer::answer;
use repere::invert::invert;
use repere::list::Posting;
use repere::query::Query;
use repere::root::hash;
use repere::score::{Settings, rarity};
use repere::text::{fold, number_key, term};
use serde::Deserialize;

use crate::index::Library;
use crate::library::articles;
use crate::snapshot::Snapshot;

#[derive(Deserialize)]
struct Sheet {
    id: String,
    question: String,
    references: Vec<Reference>,
}

#[derive(Deserialize)]
struct Reference {
    code: String,
    /// First and last articles.
    articles: Vec<(String, String)>,
    /// What these articles are about, when the sheet says so.
    subject: String,
}

/// A longer range cites a whole chapter: it is no answer to a question.
const LONGEST: usize = 50;

/// A query and the articles that answer it.
struct Task {
    query: String,
    right: BTreeSet<u32>,
}

/// The sheets are cut in two halves by a hash of their number. Settings are tuned on one, and
/// the figures given are those of the other.
struct Tasks {
    questions: Vec<Task>,
    subjects: Vec<Task>,
}

fn tasks(sheets: &Path, snapshot: &Snapshot, held_out: bool) -> Result<Tasks, Box<dyn Error>> {
    let titles: Vec<String> = snapshot.header.codes.iter().map(|c| simplified(&c.title)).collect();
    let first: Vec<usize> = (0..titles.len()).map(|code| snapshot.articles.partition_point(|a| a.code < code)).collect();
    let numbers: Vec<Option<String>> = snapshot.articles.iter().map(|a| number_key(&a.num)).collect();
    let mut tasks = Tasks { questions: Vec::new(), subjects: Vec::new() };
    for line in fs::read_to_string(sheets)?.lines() {
        let sheet: Sheet = serde_json::from_str(line)?;
        if (hash(0, sheet.id.as_bytes()) >> 16 & 1 == 1) != held_out {
            continue;
        }
        let mut right = BTreeSet::new();
        for reference in &sheet.references {
            let Some(code) = titles.iter().position(|title| *title == simplified(&reference.code)) else { continue };
            let articles = first[code]..first.get(code + 1).copied().unwrap_or(numbers.len());
            let find = |num: &str| articles.clone().find(|&i| numbers[i].is_some() && numbers[i] == number_key(num));
            let mut cited = BTreeSet::new();
            for (from, to) in &reference.articles {
                if let (Some(from), Some(to)) = (find(from), find(to))
                    && (from..from + LONGEST).contains(&to)
                {
                    cited.extend(from as u32..=to as u32);
                }
            }
            if !reference.subject.is_empty() && !cited.is_empty() {
                tasks.subjects.push(Task { query: reference.subject.clone(), right: cited.clone() });
            }
            right.extend(cited);
        }
        if !right.is_empty() {
            tasks.questions.push(Task { query: sheet.question, right });
        }
    }
    tasks.subjects.sort_by(|a, b| a.query.cmp(&b.query));
    // The same words may be used for several places: any of them is then right.
    tasks.subjects.dedup_by(|b, a| {
        a.query == b.query && {
            a.right.append(&mut b.right);
            true
        }
    });
    Ok(tasks)
}

/// The sheets do not always spell the names of the codes alike.
fn simplified(title: &str) -> String {
    let words = fold(&title.to_lowercase()).replace(['\u{a0}', ',', '(', ')', '\u{2019}', '\''], " ");
    let words =
        words.split_whitespace().filter(|w| !matches!(*w, "de" | "du" | "des" | "la" | "le" | "les" | "l" | "d" | "et" | "nouveau"));
    let roman = |w: &str| {
        match w {
            "1" => "i",
            "2" => "ii",
            "3" => "iii",
            "4" => "iv",
            w => w,
        }
        .to_string()
    };
    words.map(roman).collect::<Vec<_>>().join(" ")
}

/// Share of the tasks whose first, five first and ten first results hold a right one, and mean
/// of the inverse of the rank of the first right one.
fn score(tasks: &[Task], mut search: impl FnMut(&str) -> Vec<u32>) -> [f64; 4] {
    let mut sums = [0.0; 4];
    for task in tasks {
        if let Some(rank) = search(&task.query).iter().take(10).position(|doc| task.right.contains(doc)) {
            for (sum, within) in sums.iter_mut().zip([1, 5, 10]) {
                *sum += (rank < within) as u32 as f64;
            }
            sums[3] += 1.0 / (rank + 1) as f64;
        }
    }
    sums.map(|s| s / tasks.len().max(1) as f64)
}

fn print(name: &str, count: usize, [first, five, ten, mrr]: [f64; 4]) {
    println!("{name:<34}{count:>8}{:>7.1}%{:>7.1}%{:>7.1}%{mrr:>8.3}", first * 100.0, five * 100.0, ten * 100.0);
}

const HEADER: &str = "                                   queries   first    in 5   in 10     MRR";

/// The figures of the index itself, through the same reader as the page.
pub fn report(snapshot: &Path, folder: &Path, sheets: &Path) -> Result<(), Box<dyn Error>> {
    let mut library = Library::open(folder)?;
    let all = 0..library.index.root.docs;
    let tasks = tasks(sheets, &Snapshot::load(snapshot)?, true)?;
    println!("{HEADER}");
    for (name, tasks) in [("titles of the sheets", &tasks.questions), ("subjects of articles", &tasks.subjects)] {
        let score = score(tasks, |query| {
            let found = library.read(|index| answer(index, query, 10, all.clone()));
            found.results.hits.iter().map(|h| h.doc).collect()
        });
        print(name, tasks.len(), score);
    }
    Ok(())
}

/// What each part of the score brings: the same tasks with parts taken away. This reads whole
/// lists in memory, so that nothing has to be packed for each variant.
pub fn parts(snapshot: &Path, sheets: &Path) -> Result<(), Box<dyn Error>> {
    let snapshot = Snapshot::load(snapshot)?;
    let halves = [("tuning half", tasks(sheets, &snapshot, false)?), ("held out", tasks(sheets, &snapshot, true)?)];
    let analysis = {
        let articles = articles(&snapshot)?;
        analyse(&articles, |i| snapshot.header.codes[snapshot.articles[i].code].title.as_str())
    };
    let full = Settings::default();
    let uncited = Settings { cited: 0.0, ..full };
    let mut text_only = uncited;
    text_only.fields[..3].iter_mut().for_each(|f| f.weight = 0.0);
    let by_spelling: fn(&str) -> String = fold;
    for (name, settings, file) in [
        ("everything", full, term as fn(&str) -> String),
        ("citations left out", uncited, term),
        ("headings left out too", text_only, term),
        ("stems left out", full, by_spelling),
    ] {
        let inverted = invert(&analysis, &settings, file);
        let lists: HashMap<&str, &Vec<Posting>> = inverted.terms.iter().map(|t| (t.key.as_str(), &t.postings)).collect();
        println!("\n{name}\n{HEADER}");
        for (half, tasks) in &halves {
            for (what, tasks) in [("titles", &tasks.questions), ("subjects", &tasks.subjects)] {
                print(
                    &format!("{what}, {half}"),
                    tasks.len(),
                    score(tasks, |query| best(&lists, query, analysis.articles.len() as u32, file)),
                );
            }
        }
    }
    Ok(())
}

fn best(lists: &HashMap<&str, &Vec<Posting>>, query: &str, docs: u32, file: fn(&str) -> String) -> Vec<u32> {
    let mut scores: HashMap<u32, u32> = HashMap::new();
    for word in Query::parse(query).words {
        if let Some(list) = lists.get(file(&word.form).as_str()) {
            let weight = rarity(docs, list.len() as u32);
            list.iter().for_each(|p| *scores.entry(p.doc).or_default() += weight * p.level as u32);
        }
    }
    let mut order: Vec<(Reverse<u32>, u32)> = scores.into_iter().map(|(doc, score)| (Reverse(score), doc)).collect();
    let first = order.len().min(10);
    if first > 0 {
        order.select_nth_unstable(first - 1);
        order.truncate(first);
        order.sort_unstable();
    }
    order.into_iter().map(|o| o.1).collect()
}
