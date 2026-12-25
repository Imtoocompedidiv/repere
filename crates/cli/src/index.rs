//! The index as files on a server.

use std::error::Error;
use std::fs;
use std::path::Path;

use rayon::prelude::*;
use repere::article::{Article, SLOT, read};
use repere::build::{Files, build};
use repere::coder::Decoder;
use repere::index::Index;
use repere::model::Model;
use repere::root::{Code, Page, Root, SHARD};
use repere::score::Settings;
use repere::store::{Read, requests};

use crate::snapshot::Snapshot;
use crate::{library, primer};

fn make(snapshot: &Snapshot, articles: &[Article]) -> Files {
    let first = |code: usize| snapshot.articles.partition_point(|a| a.code < code) as u32;
    let codes = snapshot.header.codes.iter().enumerate();
    let root = Root {
        day: snapshot.header.day.clone(),
        stock: snapshot.header.sources.stock.clone(),
        last: snapshot.header.sources.last.clone(),
        primer: primer::choose(articles),
        codes: codes.map(|(i, c)| Code { title: c.title.clone(), id: c.id.clone(), first: first(i), ..Code::default() }).collect(),
        ..Root::default()
    };
    build(articles, root, &Settings::default())
}

/// An index read from its files, counting what a browser would have to fetch.
pub struct Library {
    pub index: Index,
    data: Vec<u8>,
    pub cost: Cost,
}

#[derive(Clone, Copy, Default)]
pub struct Cost {
    pub rounds: u32,
    pub requests: u32,
    pub bytes: u32,
}

impl Library {
    pub fn open(folder: &Path) -> Result<Library, Box<dyn Error>> {
        let index = Index::open(&fs::read(folder.join("root.bin"))?);
        let mut data = Vec::new();
        for i in 0.. {
            let shard = folder.join(&index.root.edition).join(format!("{i}.bin"));
            if !shard.exists() {
                break;
            }
            data.extend(fs::read(shard)?);
        }
        Ok(Library { index, data, cost: Cost::default() })
    }

    /// Hand over the whole index at once, for those who are to read all of it.
    pub fn give_all(&mut self) {
        self.index.give(0, &self.data);
    }

    /// Do what the page does: ask, fetch what is missing, ask again.
    pub fn read<T>(&mut self, ask: impl Fn(&Index) -> Read<T>) -> T {
        self.cost = Cost::default();
        loop {
            match ask(&self.index) {
                Ok(answer) => return answer,
                Err(missing) => {
                    self.cost.rounds += 1;
                    for range in requests(missing) {
                        self.cost.requests += 1;
                        self.cost.bytes += range.end - range.start;
                        self.index.give(range.start, &self.data[range.start as usize..range.end as usize]);
                    }
                }
            }
        }
    }
}

pub fn write(snapshot: &Snapshot, folder: &Path) -> Result<(), Box<dyn Error>> {
    let articles = library::articles(snapshot)?;
    let files = make(snapshot, &articles);
    let (root, model) = Root::default().code(&mut Decoder::new(&files.root));
    check(&articles, &files, &root, &model)?;
    fs::create_dir_all(folder.join(&root.edition))?;
    fs::write(folder.join("root.bin"), &files.root)?;
    for (i, shard) in files.data.chunks(SHARD).enumerate() {
        fs::write(folder.join(&root.edition).join(format!("{i}.bin")), shard)?;
    }
    let pages: u32 = root.pages.iter().map(|p| p.slots).sum();
    let words: u32 = root.words.iter().map(|w| w.size).sum();
    let outlines: u32 = root.codes.iter().map(|c| c.outline.size).sum();
    println!("edition {}: {} articles of {} codes on {}", root.edition, root.docs, root.codes.len(), root.day);
    println!("{:>12} root, loaded once", files.root.len());
    let empty = |page: &Page| slots(&files, page).iter().rev().take_while(|b| **b == 0).count();
    let padding: usize = root.pages.iter().map(empty).sum();
    println!("{:>12} articles, {} pages, of which {padding} of padding", pages as usize * SLOT, root.pages.len());
    println!("{words:>12} dictionary, {} pages", root.words.len());
    println!("{:>12} lists", root.places - root.lists);
    println!("{:>12} occurrences", root.codes.first().map_or(files.data.len() as u32, |c| c.outline.at) - root.places);
    println!("{outlines:>12} outlines");
    println!("{:>12} in all", files.root.len() + files.data.len());
    Ok(())
}

/// An index is only written once every article has been read back from it as it was.
fn check(articles: &[Article], files: &Files, root: &Root, model: &Model) -> Result<(), String> {
    root.pages.par_iter().try_for_each(|page| {
        let there = read(Decoder::new(slots(files, page)), page.first, page.count, model);
        let wrong = there.iter().zip(&articles[page.first as usize..]).position(|(there, here)| there != here);
        wrong.map_or(Ok(()), |i| Err(format!("article {} is not what was indexed", page.first + i as u32)))
    })
}

fn slots<'a>(files: &'a Files, page: &Page) -> &'a [u8] {
    &files.data[page.at as usize * SLOT..][..page.slots as usize * SLOT]
}
