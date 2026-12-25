//! All codes in force, kept up to date from one run to the next.
//!
//! The stock is 1.2 GB of gzip that only reads from the start. What the site needs of it, every
//! article version that is still in force or will be, fits in about a twentieth of that. It is
//! kept between runs, so a refresh reads only the daily archives it has not seen.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::Path;

use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde::{Deserialize, Serialize};

use crate::dila::{self, Archive};
use crate::legi::{self, Article, Code, Record, Section};

#[derive(Default)]
pub struct Corpus {
    pub sources: Sources,
    pub codes: BTreeMap<String, Code>,
    pub sections: BTreeMap<String, Section>,
    pub articles: BTreeMap<String, Article>,
}

/// The files the corpus was read from, which the licence asks to name.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Sources {
    pub stock: String,
    pub last: String,
    pub stamp: String,
}

#[derive(Deserialize, Serialize)]
enum Line {
    Sources(Sources),
    Code(Code),
    Section(Section),
    Article(Article),
}

impl Corpus {
    pub fn load(path: &Path) -> Result<Self, Box<dyn Error>> {
        let mut corpus = Corpus::default();
        for line in BufReader::new(GzDecoder::new(File::open(path)?)).lines() {
            match serde_json::from_str(&line?)? {
                Line::Sources(s) => corpus.sources = s,
                Line::Code(c) => _ = corpus.codes.insert(c.id.clone(), c),
                Line::Section(s) => _ = corpus.sections.insert(s.id.clone(), s),
                Line::Article(a) => _ = corpus.articles.insert(a.id.clone(), a),
            }
        }
        Ok(corpus)
    }

    pub fn save(self, path: &Path) -> Result<(), Box<dyn Error>> {
        let mut out = GzEncoder::new(BufWriter::new(File::create(path)?), Compression::default());
        let lines = std::iter::once(Line::Sources(self.sources))
            .chain(self.codes.into_values().map(Line::Code))
            .chain(self.sections.into_values().map(Line::Section))
            .chain(self.articles.into_values().map(Line::Article));
        for line in lines {
            serde_json::to_writer(&mut out, &line)?;
            out.write_all(b"\n")?;
        }
        out.finish()?.flush()?;
        Ok(())
    }

    /// Bring the corpus up to the last archive of the folder.
    pub fn refresh(&mut self) -> Result<(), Box<dyn Error>> {
        let listing = dila::list()?;
        if self.sources.stock != listing.stock.name {
            *self = Corpus::default();
            self.apply(&listing.stock)?;
            self.sources.stock = listing.stock.name;
        }
        for archive in &listing.daily {
            if archive.stamp > self.sources.stamp {
                self.apply(archive)?;
            }
        }
        Ok(())
    }

    /// Read one archive. Its deletions come first: an item that moves is deleted and added again.
    fn apply(&mut self, archive: &Archive) -> Result<(), Box<dyn Error>> {
        let day = iso_day(&archive.stamp);
        let mut tar = tar::Archive::new(dila::open(archive)?);
        let mut deleted = String::new();
        let mut expired = Vec::new();
        let mut added = Vec::new();
        let mut read = 0;
        for entry in tar.entries()? {
            let mut entry = entry?;
            let path = entry.path()?.to_string_lossy().into_owned();
            if path.ends_with("liste_suppression_legi.dat") {
                entry.read_to_string(&mut deleted)?;
            } else if path.contains("/code_en_vigueur/") && path.ends_with(".xml") {
                let mut xml = String::new();
                entry.read_to_string(&mut xml)?;
                read += 1;
                match legi::parse(&xml).map_err(|e| format!("{path}: {e}"))? {
                    Some(Record::Article(a)) if a.to <= day => expired.push(a.id),
                    Some(record) => added.push(record),
                    None => {}
                }
            }
        }
        // What follows the last file still has to arrive for the archive to count as whole.
        std::io::copy(&mut tar.into_inner(), &mut std::io::sink())?;

        for path in deleted.lines().filter(|p| p.contains("/code_en_vigueur/")) {
            let id = path.trim().rsplit('/').next().unwrap_or_default();
            self.articles.remove(id);
            self.sections.remove(id);
        }
        for id in &expired {
            self.articles.remove(id);
        }
        for record in added {
            match record {
                Record::Article(a) => _ = self.articles.insert(a.id.clone(), a),
                Record::Section(s) => _ = self.sections.insert(s.id.clone(), s),
                Record::CodeHeader(c) => {
                    let code = self.codes.entry(c.id.clone()).or_default();
                    let children = std::mem::take(&mut code.children);
                    *code = Code { children, ..c };
                }
                Record::CodeOutline(c) => self.codes.entry(c.id).or_default().children = c.children,
            }
        }
        self.sources.last = archive.name.clone();
        self.sources.stamp = archive.stamp.clone();
        eprintln!("{}: {read} files of codes, {} articles kept", archive.name, self.articles.len());
        Ok(())
    }
}

/// "20261224-221423" to "2026-12-24".
pub fn iso_day(stamp: &str) -> String {
    format!("{}-{}-{}", &stamp[..4], &stamp[4..6], &stamp[6..8])
}
