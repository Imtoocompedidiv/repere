//! The search against a reading of everything, on random libraries of random articles.

#[path = "../src/random.rs"]
mod random;

use std::collections::{BTreeMap, BTreeSet};

use random::Random;
use repere::analysis::{Analysis, analyse};
use repere::article::Article;
use repere::build::build;
use repere::index::Index;
use repere::invert::invert;
use repere::query::Query;
use repere::root::{Code, Root};
use repere::score::{Settings, rarity};
use repere::search::{Hit, search};
use repere::store::{Ranges, requests};
use repere::text::{fold, term};

/// Forms with shared stems, accents and prefixes; the first ones are the most frequent.
const WORDS: &[&str] = &[
    "contrat",
    "contrats",
    "travail",
    "travaux",
    "durée",
    "dure",
    "salarié",
    "salariés",
    "employeur",
    "rupture",
    "faute",
    "grave",
    "préavis",
    "indemnité",
    "indemnités",
    "congé",
    "congés",
    "maternité",
    "licenciement",
    "licencié",
    "juge",
    "jugement",
    "appel",
    "pourvoi",
    "cassation",
];
const GLUES: &[&str] = &["", "", "", "de", "de la", "du", "à l'", "et", "ou à la", "sur ce", ",", "\n"];

fn library(random: &mut Random, count: usize) -> Vec<Article> {
    let mut articles = Vec::new();
    let mut topic = 0;
    for i in 0..count {
        if random.below(30) == 0 {
            topic = random.below(WORDS.len());
        }
        let word = |random: &mut Random| {
            let skewed = random.below(WORDS.len()).min(random.below(WORDS.len())).min(random.below(WORDS.len()));
            if random.below(3) == 0 { WORDS[(topic + random.below(3)) % WORDS.len()] } else { WORDS[skewed] }
        };
        let mut text = String::new();
        for _ in 0..random.below(25) {
            text += &format!("{} {} ", GLUES[random.below(GLUES.len())], word(random));
        }
        articles.push(Article {
            num: format!("L{}", i + 1),
            path: vec![word(random).into(), word(random).into()],
            text,
            ..Article::default()
        });
    }
    articles
}

/// Scores and phrases straight from the definitions, on the words of each article.
struct Reference {
    analysis: Analysis,
    levels: BTreeMap<String, BTreeMap<u32, u32>>,
}

impl Reference {
    fn new(articles: &[Article]) -> Self {
        let analysis = analyse(articles, |_| "Code du travail");
        let inverted = invert(&analysis, &Settings::default(), term);
        let levels = inverted.terms.into_iter().map(|t| (t.key, t.postings.iter().map(|p| (p.doc, p.level as u32)).collect())).collect();
        Reference { analysis, levels }
    }

    fn holds(&self, doc: u32, phrase: &[(String, String)]) -> bool {
        let text = &self.analysis.articles[doc as usize].text;
        let same = |typed: &str, form: &str| {
            if self.analysis.forms.iter().any(|f| f == typed && fold(f) != *typed) { typed == form } else { fold(typed) == fold(form) }
        };
        text.windows(phrase.len()).any(|run| {
            run.iter().zip(phrase).enumerate().all(|(i, (word, (glue, typed)))| {
                same(typed, &self.analysis.forms[word.form as usize]) && (i == 0 || self.analysis.glues[word.glue as usize] == *glue)
            })
        })
    }

    /// Corrections are tested elsewhere: here every word must exist.
    fn knows(&self, query: &Query) -> bool {
        query.words.iter().all(|w| self.analysis.forms.iter().any(|f| fold(f) == fold(&w.form)))
    }

    fn search(&self, query: &Query, count: usize) -> Vec<Hit> {
        let docs = self.analysis.articles.len() as u32;
        let empty = BTreeMap::new();
        let lists = |typed: &str| -> Vec<&BTreeMap<u32, u32>> {
            let mut forms: Vec<&String> = self.analysis.forms.iter().filter(|f| fold(f) == fold(typed)).collect();
            if typed != fold(typed) && forms.iter().any(|f| *f == typed) {
                forms.retain(|f| *f == typed);
            }
            let terms: BTreeSet<String> = forms.iter().map(|f| term(f)).collect();
            terms.iter().map(|t| self.levels.get(t).unwrap_or(&empty)).collect()
        };
        let typed = query.words.iter().map(|w| &w.form).chain(query.phrases.iter().flat_map(|p| p.words.iter().map(|w| &w.1)));
        let clauses: Vec<_> = typed
            .map(|typed| {
                let lists = lists(typed);
                let holders = lists.iter().map(|l| l.len() as u32).max().unwrap_or(0);
                (rarity(docs, holders), lists)
            })
            .collect();
        let excluded: Vec<_> = query.without.iter().filter(|p| p.words.len() == 1).flat_map(|p| lists(&p.words[0].1)).collect();
        let mut hits = Vec::new();
        for doc in 0..docs {
            let score = clauses.iter().map(|(rarity, lists)| rarity * lists.iter().filter_map(|l| l.get(&doc)).max().unwrap_or(&0)).sum();
            let kept = score > 0
                && excluded.iter().all(|l| !l.contains_key(&doc))
                && query.phrases.iter().all(|p| self.holds(doc, &p.words))
                && query.without.iter().all(|p| p.words.len() == 1 || !self.holds(doc, &p.words));
            if kept {
                hits.push(Hit { doc, score });
            }
        }
        hits.sort_by_key(|h| (std::cmp::Reverse(h.score), h.doc));
        hits.truncate(count);
        hits
    }
}

fn typed(random: &mut Random) -> String {
    let mut query = String::new();
    let word = |random: &mut Random| WORDS[random.below(WORDS.len())];
    for _ in 0..1 + random.below(3) {
        query += &match random.below(8) {
            0 => format!("\"{} {} {}\" ", word(random), GLUES[random.below(9)], word(random)),
            1 => format!("-{} ", word(random)),
            2 => format!("-\"{} {} {}\" ", word(random), GLUES[random.below(9)], word(random)),
            3 => format!("{} ", fold(word(random))),
            _ => format!("{} ", word(random)),
        };
    }
    query
}

/// Run as the page does: fetch what is missing and start again.
fn run<T>(index: &mut Index, data: &[u8], mut step: impl FnMut(&Index) -> Result<T, Ranges>) -> (T, u32) {
    for round in 0.. {
        match step(index) {
            Ok(done) => return (done, round),
            Err(missing) => {
                assert!(!missing.is_empty() && round < 30, "asks for nothing, or never ends");
                requests(missing).into_iter().for_each(|r| index.give(r.start, &data[r.start as usize..r.end as usize]));
            }
        }
    }
    unreachable!()
}

#[test]
fn finds_what_a_full_reading_finds() {
    let mut random = Random::from_env("search");
    let (mut skipped, mut answered) = (0, 0);
    for count in [1, 40, 3000, 9000] {
        let articles = library(&mut random, count);
        let codes = vec![Code { title: "Code du travail".into(), ..Code::default() }];
        let files = build(&articles, Root { codes, ..Root::default() }, &Settings::default());
        let reference = Reference::new(&articles);
        for _ in 0..if count > 1000 { 60 } else { 150 } {
            let query = typed(&mut random);
            let parsed = Query::parse(&query);
            if !reference.knows(&parsed) {
                continue;
            }
            // A new index each time, so that every query starts with nothing loaded.
            let mut index = Index::open(&files.root);
            // These libraries are small: lists have to be read by blocks for any to be skipped.
            index.whole = [0, 0, 400, index.whole][random.below(4)];
            let asked = 1 + random.below(20);
            let (results, _) = run(&mut index, &files.data, |index| search(index, &parsed, asked, 0..count as u32));
            assert_eq!(results.hits, reference.search(&parsed, asked), "{query:?} on {count} articles");
            skipped += results.held - results.read;
            answered += (results.hits.len() == asked) as u32;
        }
    }
    assert!(skipped > 10_000 && answered > 50, "{skipped} entries skipped, {answered} full pages");
}

#[test]
fn gives_back_the_articles() {
    let mut random = Random::from_env("articles");
    let mut articles = library(&mut random, 700);
    for (i, article) in articles.iter_mut().enumerate() {
        article.id = random.next() as u32 >> 4;
        article.note = ["", "Note : à lire."][random.below(2)].into();
        article.cited_by = (0..i as u32).filter(|_| random.below(200) == 0).collect();
        if random.below(40) == 0 {
            article.text = library(&mut random, 1500).into_iter().map(|a| a.text).collect();
        }
    }
    let codes = vec![Code { title: "Code du travail".into(), ..Code::default() }];
    let files = build(&articles, Root { codes, ..Root::default() }, &Settings::default());
    let mut index = Index::open(&files.root);
    let mut cut = 0;
    for _ in 0..200 {
        let doc = random.below(articles.len());
        let (glimpse, _) = run(&mut index, &files.data, |index| index.glimpse(doc as u32));
        // Of a very long article, only the beginning.
        let text = &articles[doc].text;
        assert!(text.starts_with(&glimpse.text) && glimpse.text.len() >= text.len().min(4000), "{doc}: {:?}", glimpse.text);
        cut += (glimpse.text.len() < text.len()) as u32;
        assert_eq!((&glimpse.num, &glimpse.path), (&articles[doc].num, &articles[doc].path));
        let (read, _) = run(&mut index, &files.data, |index| index.article(doc as u32));
        assert_eq!(*read, articles[doc]);
    }
    assert!(cut > 0);
}
