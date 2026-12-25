//! The sample of the corpus that the text model reads before anything else.
//!
//! Every visitor downloads these sixty-four kilobytes, compressed. On nine codes, pages of
//! articles take half the room they would without them. They are chosen one article at a time: the
//! next one is that whose strings of eight bytes, weighted by how many articles share them, are the
//! most numerous for its length, leaving out those already in the sample.

use std::collections::{HashMap, HashSet};

use repere::article::Article;

const SIZE: usize = 64 * 1024;

pub fn choose(articles: &[Article]) -> Vec<String> {
    // One article in eight tells what is common, one in sixteen may be chosen.
    let mut shared: HashMap<u64, u32> = HashMap::new();
    for article in articles.iter().step_by(8) {
        for string in strings(&as_stored(article)) {
            *shared.entry(string).or_default() += 1;
        }
    }
    shared.retain(|_, n| *n >= 3);

    let mut known: HashSet<u64> = HashSet::new();
    let worth = |text: &str, known: &HashSet<u64>| {
        let new = strings(text).into_iter().filter(|s| !known.contains(s));
        let gain: f64 = new.filter_map(|s| shared.get(&s)).map(|&n| (n as f64).sqrt()).sum();
        gain / (text.len() + 20) as f64
    };
    let texts = articles.iter().skip(4).step_by(16).map(as_stored).filter(|t| (100..3000).contains(&t.len()));
    let mut waiting: Vec<(f64, String)> = texts.map(|t| (worth(&t, &known), t)).collect();
    waiting.sort_by(|a, b| a.0.total_cmp(&b.0));

    // What an article is worth only goes down as the sample grows, so the best one is known as
    // soon as its worth, brought up to date, still beats the old worth of the next.
    let mut chosen = Vec::new();
    let mut size = 0;
    while size < SIZE
        && let Some((_, text)) = waiting.pop()
    {
        let now = worth(&text, &known);
        if waiting.last().is_some_and(|next| now < next.0) {
            let at = waiting.partition_point(|w| w.0 < now);
            waiting.insert(at, (now, text));
            continue;
        }
        known.extend(strings(&text));
        size += text.len();
        chosen.push(text);
    }
    // The model remembers best what it read last.
    chosen.reverse();
    chosen
}

/// Headings, number and text in the order of a page.
fn as_stored(article: &Article) -> String {
    let headings: String = article.path.iter().map(|h| format!("{h}\n")).collect();
    format!("{headings}{}\n{}", article.num, article.text)
}

fn strings(text: &str) -> HashSet<u64> {
    text.as_bytes().windows(8).filter_map(|w| Some(u64::from_le_bytes(w.try_into().ok()?))).collect()
}
