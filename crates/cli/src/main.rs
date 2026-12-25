mod corpus;
mod dila;
mod legi;

use std::error::Error;
use std::path::Path;

use corpus::Corpus;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["corpus", path] => {
            let path = Path::new(path);
            let mut corpus = if path.exists() { Corpus::load(path)? } else { Corpus::default() };
            corpus.refresh()?;
            corpus.save(path)
        }
        _ => Err("usage: repere corpus <file>".into()),
    }
}
