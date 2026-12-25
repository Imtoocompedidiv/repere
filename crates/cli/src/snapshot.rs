//! The codes as they stand on one day, article by article in reading order.
//!
//! This file is what both search engines read, the one of the page and the naive one it is
//! compared with.

use std::collections::HashSet;
use std::error::Error;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;

use repere::text::fold;
use serde::{Deserialize, Serialize};

use crate::corpus::{Corpus, Sources};
use crate::legi::Child;
use crate::links::Linker;
use crate::markup;

#[derive(Default, Deserialize, Serialize)]
pub struct Snapshot {
    pub header: Header,
    #[serde(skip)]
    pub articles: Vec<Article>,
}

#[derive(Default, Deserialize, Serialize)]
pub struct Header {
    pub day: String,
    pub sources: Sources,
    pub codes: Vec<Code>,
}

#[derive(Deserialize, Serialize)]
pub struct Code {
    pub id: String,
    pub title: String,
}

#[derive(Deserialize, Serialize)]
pub struct Article {
    pub id: String,
    /// Position of its code in the header.
    pub code: usize,
    pub num: String,
    pub from: String,
    /// The day it stops applying, when that day is already set.
    pub until: Option<String>,
    /// Headings above it, outermost first.
    pub path: Vec<String>,
    pub text: String,
    pub note: String,
    /// References to other articles found in the text: first byte, last byte, article.
    pub links: Vec<(usize, usize, usize)>,
    /// The same as the DILA recorded them: code and number.
    pub cites: Vec<(String, String)>,
}

const NO_END: &str = "2999-01-01";

fn stands(from: &str, to: &str, day: &str) -> bool {
    from <= day && day < to
}

impl Snapshot {
    /// `only` limits the snapshot to the codes whose identifiers it lists, for work on a laptop.
    pub fn take(corpus: Corpus, day: &str, only: &[String]) -> Result<Self, Box<dyn Error>> {
        let mut codes: Vec<_> = corpus
            .codes
            .values()
            .filter(|c| stands(&c.from, &c.to, day) && (only.is_empty() || only.contains(&c.id)))
            .collect();
        codes.sort_by_key(|c| fold(&c.title.to_lowercase()));
        let mut walk = Walk { corpus: &corpus, day, code: 0, path: Vec::new(), done: HashSet::new(), articles: Vec::new() };
        for (i, code) in codes.iter().enumerate() {
            walk.code = i;
            walk.children(&code.children)?;
        }
        let mut articles = walk.articles;
        let codes = codes.iter().map(|c| Code { id: c.id.clone(), title: c.title.clone() }).collect();
        let header = Header { day: day.into(), sources: corpus.sources.clone(), codes };
        let linker = Linker::new(&header, &articles);
        for article in &mut articles {
            article.links = linker.find(&article.text, article.code).iter().map(|l| (l.start, l.end, l.to as usize)).collect();
        }
        Ok(Snapshot { header, articles })
    }

    pub fn save(&self, path: &Path) -> Result<(), Box<dyn Error>> {
        let mut out = BufWriter::new(File::create(path)?);
        serde_json::to_writer(&mut out, &self.header)?;
        for article in &self.articles {
            out.write_all(b"\n")?;
            serde_json::to_writer(&mut out, article)?;
        }
        Ok(out.flush()?)
    }

    pub fn load(path: &Path) -> Result<Self, Box<dyn Error>> {
        let mut lines = BufReader::new(File::open(path)?).lines();
        let header = serde_json::from_str(&lines.next().ok_or("empty snapshot")??)?;
        let articles = lines.map(|l| Ok(serde_json::from_str(&l?)?)).collect::<Result<_, Box<dyn Error>>>()?;
        Ok(Snapshot { header, articles })
    }
}

struct Walk<'a> {
    corpus: &'a Corpus,
    day: &'a str,
    code: usize,
    path: Vec<String>,
    done: HashSet<&'a str>,
    articles: Vec<Article>,
}

impl<'a> Walk<'a> {
    fn children(&mut self, children: &'a [Child]) -> Result<(), Box<dyn Error>> {
        for child in children.iter().filter(|c| stands(&c.from, &c.to, self.day)) {
            if let Some(section) = self.corpus.sections.get(&child.id) {
                self.path.push(child.label.clone());
                self.children(&section.children)?;
                self.path.pop();
            } else if let Some(article) = self.corpus.articles.get(&child.id)
                && stands(&article.from, &article.to, self.day)
                && self.done.insert(&article.id)
            {
                let text = markup::plain(&article.html).map_err(|e| format!("{}: {e}", article.id))?;
                let note = markup::plain(&article.note)?;
                if text.is_empty() && note.is_empty() {
                    continue;
                }
                self.articles.push(Article {
                    id: article.id.clone(),
                    code: self.code,
                    num: article.num.clone(),
                    from: article.from.clone(),
                    until: Some(article.to.clone()).filter(|to| to != NO_END),
                    path: self.path.clone(),
                    text,
                    note,
                    links: Vec::new(),
                    cites: article.cites.clone(),
                });
            }
        }
        Ok(())
    }
}
