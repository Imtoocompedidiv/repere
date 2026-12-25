mod bench;
mod corpus;
mod dila;
mod index;
mod legi;
mod library;
mod links;
mod markup;
mod primer;
mod relevance;
mod snapshot;

use std::error::Error;
use std::path::Path;

use corpus::{Corpus, iso_day};
use snapshot::Snapshot;

const USAGE: &str = "usage:
  repere corpus <corpus.jsonl.gz>                       read the LEGI stock and its daily archives
  repere snapshot <corpus.jsonl.gz> <out.jsonl> [code]  the codes as they stood that day
  repere index <snapshot.jsonl> <folder>                the files the page reads
  repere search <folder> <query>                        one query, and what it costs
  repere lists <folder> <out.jsonl>                     every list, to compare with another program
  repere answers <folder> <queries.txt> <out.jsonl>     many queries, and what they cost
  repere relevance <snapshot.jsonl> <folder> <sheets.jsonl>  is the right article among the first?
  repere parts <snapshot.jsonl> <sheets.jsonl>          the same with parts of the score left out";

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
        ["index", from, to] => index::write(&Snapshot::load(Path::new(from))?, Path::new(to)),
        ["relevance", snapshot, folder, sheets] => relevance::report(Path::new(snapshot), Path::new(folder), Path::new(sheets)),
        ["parts", snapshot, sheets] => relevance::parts(Path::new(snapshot), Path::new(sheets)),
        ["search", folder, ref words @ ..] => bench::show(Path::new(folder), &words.join(" ")),
        ["lists", folder, to] => bench::lists(Path::new(folder), Path::new(to)),
        ["answers", folder, queries, to] => bench::answers(Path::new(folder), Path::new(queries), Path::new(to)),
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2)
        }
    }
}
