//! What is shown of an article: its text cut where a word was searched or an article is cited.

use std::ops::Range;

use crate::article::Article;
use crate::text::{term, tokens};

/// A stretch of text to show in one way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub marked: bool,
    /// The article it cites.
    pub to: Option<u32>,
}

/// Bytes of an excerpt, give or take a word.
const LENGTH: usize = 200;

/// Where the words filed under `terms` are, each with its place in `terms`.
fn marks(text: &str, terms: &[Vec<String>]) -> Vec<(Range<usize>, usize)> {
    let found = tokens(text).into_iter().filter_map(|token| {
        let key = term(&token.form);
        Some((token.start..token.end, terms.iter().position(|t| t.contains(&key))?))
    });
    found.collect()
}

/// The passage of a text that holds the most different words searched, or its first words.
/// Each item of `terms` lists what one searched word may stand for.
pub fn excerpt(text: &str, terms: &[Vec<String>]) -> Vec<Run> {
    let marks = marks(text, terms);
    let mut best = (0, 0..0);
    for (i, (first, _)) in marks.iter().enumerate() {
        let within = marks[i..].iter().take_while(|(m, _)| m.end - first.start <= LENGTH - 60);
        let (mut found, mut count, mut end) = (vec![false; terms.len()], 0, first.end);
        for (mark, which) in within {
            (found[*which], count, end) = (true, count + 1, mark.end);
        }
        let worth = found.iter().filter(|f| **f).count() * 100 + count;
        if worth > best.0 {
            best = (worth, first.start..end);
        }
    }
    let core = best.1;
    // Start at the line if it is near, or a few words before.
    let line = text[..core.start].rfind('\n').map_or(0, |i| i + 1);
    let start = if core.start - line <= 80 { line } else { word_start(text, core.start - 60) };
    let end = if text.len() - start <= LENGTH + 20 { text.len() } else { word_end(text, (start + LENGTH).max(core.end)) };
    let mut runs = runs(text, start..end, &marks, &[]);
    for run in &mut runs {
        run.text = run.text.replace(['\n', '\t', '\u{2028}'], " ");
    }
    if start > 0 {
        runs.insert(0, Run { text: "… ".into(), ..Run::default() });
    }
    if end < text.len() {
        runs.push(Run { text: " …".into(), ..Run::default() });
    }
    runs
}

fn word_start(text: &str, near: usize) -> usize {
    let near = (near..text.len()).find(|&i| text.is_char_boundary(i)).unwrap_or(text.len());
    text[near..].find(char::is_whitespace).map_or(near, |i| near + i + 1)
}

fn word_end(text: &str, near: usize) -> usize {
    let near = (near..text.len()).find(|&i| text.is_char_boundary(i)).unwrap_or(text.len());
    text[near..].find(char::is_whitespace).map_or(text.len(), |i| near + i)
}

/// A paragraph, or a row of a table and its cells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Paragraph(Vec<Run>),
    Row(Vec<Vec<Run>>),
}

pub fn blocks(article: &Article, terms: &[Vec<String>]) -> Vec<Block> {
    let marks = marks(&article.text, terms);
    let links: Vec<_> = article.links.iter().map(|l| (l.start..l.end, l.to)).collect();
    let mut blocks = Vec::new();
    let mut at = 0;
    for line in article.text.split('\n') {
        let range = at..at + line.len();
        at = range.end + 1;
        let Some(cells) = line.strip_prefix('\t') else {
            blocks.push(Block::Paragraph(runs(&article.text, range, &marks, &links)));
            continue;
        };
        let mut from = range.start + 1;
        let row = cells.split('\t').map(|cell| {
            let cell = from..from + cell.len();
            from = cell.end + 1;
            runs(&article.text, cell, &marks, &links)
        });
        blocks.push(Block::Row(row.collect()));
    }
    blocks
}

fn runs(text: &str, range: Range<usize>, marks: &[(Range<usize>, usize)], links: &[(Range<usize>, u32)]) -> Vec<Run> {
    let mut cuts = vec![range.start, range.end];
    let ends = marks.iter().map(|m| &m.0).chain(links.iter().map(|l| &l.0)).flat_map(|r| [r.start, r.end]);
    cuts.extend(ends.filter(|at| range.contains(at)));
    cuts.sort_unstable();
    cuts.dedup();
    let run = |cut: &[usize]| Run {
        text: text[cut[0]..cut[1]].into(),
        marked: marks.iter().any(|(m, _)| m.start <= cut[0] && cut[1] <= m.end),
        to: links.iter().find(|(l, _)| l.start <= cut[0] && cut[1] <= l.end).map(|l| l.1),
    };
    cuts.windows(2).map(run).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::article::Link;

    fn shown(runs: &[Run]) -> String {
        runs.iter().map(|r| if r.marked { format!("[{}]", r.text) } else { r.text.clone() }).collect()
    }

    #[test]
    fn picks_the_passage_with_most_words() {
        let filler = "Les dispositions du présent chapitre sont d'ordre public et s'appliquent à toute personne. ".repeat(6);
        let text = format!("{filler}Le vol simple est puni.\n{filler}\nLe vol à l'étalage est puni d'une amende.\n{filler}");
        let terms = [vec![term("vol")], vec![term("étalage")]];
        let found = shown(&excerpt(&text, &terms));
        assert!(found.starts_with("… Le [vol] à l'[étalage] est puni d'une amende. Les dispositions"), "{found}");
        assert!(shown(&excerpt(&text, &[])).starts_with("Les dispositions"));
        assert_eq!(shown(&excerpt("Tout court.", &terms)), "Tout court.");
    }

    #[test]
    fn cuts_lines_and_cells() {
        let text = "Voir l'article 12 du code.\n\tVol\t\tAmende".to_string();
        let links = vec![Link { start: 15, end: 17, to: 7 }];
        let blocks = blocks(&Article { text, links, ..Article::default() }, &[vec![term("vol")]]);
        let Block::Paragraph(first) = &blocks[0] else { panic!() };
        assert_eq!((first.len(), first[1].text.as_str(), first[1].to), (3, "12", Some(7)));
        let Block::Row(cells) = &blocks[1] else { panic!() };
        assert_eq!(cells.iter().map(|c| shown(c)).collect::<Vec<_>>(), ["[Vol]", "", "Amende"]);
    }
}
