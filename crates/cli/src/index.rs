//! The index as files on a server.

use std::error::Error;
use std::fs;
use std::path::Path;

use repere::build::{Files, build};
use repere::root::{Code, Root};
use repere::score::Settings;

use crate::snapshot::Snapshot;
use crate::{library, primer};

/// A host may cache or cut off very large files, so the data is spread over several.
pub const SHARD: usize = 8 << 20;

pub fn make(snapshot: &Snapshot, settings: &Settings) -> Result<Files, Box<dyn Error>> {
    let articles = library::articles(snapshot)?;
    let first = |code: usize| snapshot.articles.partition_point(|a| a.code < code) as u32;
    let codes = snapshot.header.codes.iter().enumerate();
    let root = Root {
        day: snapshot.header.day.clone(),
        stock: snapshot.header.sources.stock.clone(),
        last: snapshot.header.sources.last.clone(),
        primer: primer::choose(&articles),
        codes: codes.map(|(i, c)| Code { title: c.title.clone(), id: c.id.clone(), first: first(i), ..Code::default() }).collect(),
        ..Root::default()
    };
    Ok(build(&articles, root, settings))
}

pub fn write(snapshot: &Snapshot, folder: &Path) -> Result<(), Box<dyn Error>> {
    let files = make(snapshot, &Settings::default())?;
    let (root, _) = Root::default().code(&mut repere::coder::Decoder::new(&files.root));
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
    println!("{:>12} articles, {} pages", pages as usize * repere::article::SLOT, root.pages.len());
    println!("{words:>12} dictionary, {} pages", root.words.len());
    println!("{:>12} lists", root.places - root.lists);
    println!("{:>12} occurrences", root.codes.first().map_or(files.data.len() as u32, |c| c.outline.at) - root.places);
    println!("{outlines:>12} outlines");
    println!("{:>12} in all", files.root.len() + files.data.len());
    Ok(())
}
