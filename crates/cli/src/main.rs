mod corpus;
mod dila;
mod legi;
mod library;
mod links;
mod markup;
mod primer;
mod snapshot;

use std::error::Error;
use std::path::Path;

use corpus::{Corpus, iso_day};
use snapshot::Snapshot;

const USAGE: &str = "usage:
  repere corpus <corpus.jsonl.gz>                       read the LEGI stock and its daily archives
  repere snapshot <corpus.jsonl.gz> <out.jsonl> [code]  the codes as they stood that day";

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["corpus", path] => {
            let path = Path::new(path);
            let mut corpus = if path.exists() { Corpus::load(path)? } else { Corpus::default() };
            corpus.refresh()?;
            corpus.save(path)
        }
        ["snapshot", from, to, ref only @ ..] => {
            let corpus = Corpus::load(Path::new(from))?;
            let day = iso_day(&corpus.sources.stamp);
            let only: Vec<String> = only.iter().map(|&c| c.into()).collect();
            let snapshot = Snapshot::take(corpus, &day, &only)?;
            println!("{} codes, {} articles on {day}", snapshot.header.codes.len(), snapshot.articles.len());
            snapshot.save(Path::new(to))
        }
        ["pages", from] => {
            let snapshot = Snapshot::load(Path::new(from))?;
            let t = std::time::Instant::now();
            let articles = library::articles(&snapshot)?;
            drop(snapshot);
            let links: usize = articles.iter().map(|a| a.links.len()).sum();
            println!("{links} links, {} articles cited, {:?}", articles.iter().filter(|a| !a.cited_by.is_empty()).count(), t.elapsed());
            let primer = primer::choose(&articles);
            println!("primer {} bytes {:?}", primer.len(), t.elapsed());
            let mut model = repere::model::Model::default();
            let mut out = repere::coder::Encoder::default();
            model.block(&mut out, &primer.replace('\0', "\x01"));
            println!("primer packed {}", out.finish().len());
            use rayon::prelude::*;
            for slot in [1024usize, 1536, 2048, 3072] {
                let t = std::time::Instant::now();
                let starts: Vec<usize> = (0..articles.len()).step_by(512).step_by(10).collect();
                let pages: Vec<_> = starts.par_iter().flat_map_iter(|&s| repere::article::write(&articles[s..articles.len().min(s + 512)], s as u32, slot, &model)).collect();
                let n: u32 = pages.iter().map(|p| p.count).sum();
                let slots: usize = pages.iter().map(|p| p.bytes.len().div_ceil(slot)).sum();
                let used: usize = pages.iter().map(|p| p.bytes.len()).sum();
                let mut h = std::collections::BTreeMap::new();
                for p in &pages { *h.entry((p.count, p.bytes.len().div_ceil(slot))).or_insert(0usize) += 1; }
                let e: f64 = h.values().map(|&c| { let q = c as f64 / pages.len() as f64; -q * q.log2() }).sum();
                let read: f64 = pages.iter().map(|p| p.count as f64 * p.bytes.len() as f64).sum::<f64>() / n as f64;
                println!("slot {slot}: {n} articles, {} pages, {slots} slots, {:.1}% wasted, {:.0} bytes/article, directory {:.2} bits/page = {:.0} b in all, {read:.0} bytes to read one, {:?}",
                    pages.len(), 100.0 - used as f64 * 100.0 / (slots * slot) as f64, (slots * slot) as f64 / n as f64, e, e * pages.len() as f64 * articles.len() as f64 / n as f64 / 8.0, t.elapsed());
            }
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}
