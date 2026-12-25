//! From the snapshot to what the engine indexes.

use std::error::Error;

use repere::article::{Article, Link};
use repere::day::Day;

use crate::snapshot::Snapshot;

/// The articles of the snapshot, each with those that cite it.
pub fn articles(snapshot: &Snapshot) -> Result<Vec<Article>, Box<dyn Error>> {
    let mut articles = Vec::with_capacity(snapshot.articles.len());
    for source in &snapshot.articles {
        let day = |iso: &str| Day::parse(iso).ok_or_else(|| format!("{}: bad date {iso}", source.id));
        articles.push(Article {
            num: source.num.clone(),
            id: source.id.trim_start_matches(|c: char| !c.is_ascii_digit()).parse()?,
            from: day(&source.from)?,
            until: source.until.as_deref().map(day).transpose()?,
            path: source.path.clone(),
            text: source.text.clone(),
            note: source.note.clone(),
            links: source.links.iter().map(|&(start, end, to)| Link { start, end, to: to as u32 }).collect(),
            cited_by: Vec::new(),
        });
    }
    for from in 0..articles.len() {
        let mut cited: Vec<u32> = articles[from].links.iter().map(|l| l.to).filter(|&to| to != from as u32).collect();
        cited.sort_unstable();
        cited.dedup();
        for to in cited {
            articles[to as usize].cited_by.push(from as u32);
        }
    }
    Ok(articles)
}
