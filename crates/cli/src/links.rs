//! References from one article to another, read in the text.
//!
//! "aux articles L. 121-1 et L. 121-2 du code de la consommation" gives two links to that code;
//! "à l'article 1240" gives one to the code being read. References to laws, decrees, treaties or
//! regulations of the European Union are recognised so as to be left alone, and nothing is linked
//! unless the article exists in the index.

use std::collections::HashMap;

use repere::article::Link;
use repere::text::{self, Token, fold};

use crate::snapshot::{Article, Header};

pub struct Linker {
    /// Folded words of each code title, with its position in the header.
    titles: Vec<(Vec<String>, usize)>,
    /// (code, number as words) to the article.
    numbers: HashMap<(usize, String), u32>,
}

enum Target {
    Here,
    Code(usize),
    Elsewhere,
}

/// Texts whose articles are numbered too and are not in the codes.
const ELSEWHERE: &[&str] = &[
    "accord",
    "arrete",
    "avenant",
    "charte",
    "circulaire",
    "constitution",
    "convention",
    "conventions",
    "cahier",
    "decision",
    "decret",
    "decrets",
    "deliberation",
    "directive",
    "directives",
    "instruction",
    "loi",
    "lois",
    "ordonnance",
    "ordonnances",
    "pacte",
    "protocole",
    "reglement",
    "reglements",
    "reglementaire",
    "statut",
    "statuts",
    "traite",
    "acte",
    "annexe",
];
const SUFFIXES: &[&str] = &[
    "bis",
    "ter",
    "quater",
    "quinquies",
    "sexies",
    "septies",
    "octies",
    "nonies",
    "decies",
    "undecies",
    "duodecies",
    "terdecies",
    "quaterdecies",
    "quindecies",
    "sexdecies",
    "septdecies",
    "octodecies",
    "novodecies",
    "vicies",
];

impl Linker {
    pub fn new(header: &Header, articles: &[Article]) -> Self {
        let mut titles: Vec<_> = header
            .codes
            .iter()
            .enumerate()
            .map(|(i, c)| (text::tokens(&c.title).iter().map(|t| fold(&t.form)).collect::<Vec<_>>(), i))
            .collect();
        // The longest title wins: "code de la route" must not hide behind a shorter one.
        titles.sort_by_key(|(words, _)| std::cmp::Reverse(words.len()));
        let mut numbers = HashMap::new();
        for (doc, article) in articles.iter().enumerate() {
            numbers.entry((article.code, key(&text::tokens(&article.num)))).or_insert(doc as u32);
        }
        Linker { titles, numbers }
    }

    pub fn find(&self, text: &str, here: usize) -> Vec<Link> {
        let words = text::tokens(text);
        let mut links = Vec::new();
        let mut last_code = here;
        let mut i = 0;
        while i < words.len() {
            let announced = i > 0 && matches!(words[i - 1].form.as_str(), "article" | "articles" | "art");
            if !(text::is_reference(&words[i].form) || announced && is_number(&words[i])) {
                i += 1;
                continue;
            }
            let (list, next) = enumeration(text, &words, i);
            let code = match self.target(&words[next..], last_code) {
                // "le code du travail, notamment son article L. 1221-1"
                Target::Here if announced && i > 1 && matches!(words[i - 2].form.as_str(), "son" | "ses") => {
                    self.mentioned(&words[..i - 2])
                }
                Target::Here => Some(here),
                Target::Code(code) => Some(code),
                Target::Elsewhere => None,
            };
            if let Some(code) = code {
                last_code = code;
                links.extend(list.iter().filter_map(|&(from, to)| self.resolve(&words[from..to], code)));
            }
            i = next;
        }
        links
    }

    /// "200 quater" when there is no such article is not "200".
    fn resolve(&self, words: &[Token], code: usize) -> Option<Link> {
        let to = *self.numbers.get(&(code, key(words)))?;
        Some(Link { start: words[0].start, end: words[words.len() - 1].end, to })
    }

    /// The last code named in the words before, if it is not far.
    fn mentioned(&self, before: &[Token]) -> Option<usize> {
        let words: Vec<String> = before[before.len().saturating_sub(30)..].iter().map(|t| fold(&t.form)).collect();
        (0..words.len()).rev().find_map(|at| self.titles.iter().find(|(title, _)| words[at..].starts_with(title)).map(|t| t.1))
    }

    /// What follows a list of numbers says which text they belong to.
    fn target(&self, after: &[Token], last_code: usize) -> Target {
        let words: Vec<String> = after.iter().take(16).map(|t| fold(&t.form)).collect();
        let word = |i: usize| words.get(i).map_or("", |w| w);
        let start = match (word(0), word(1)) {
            ("du", "present" | "meme") | ("de", "ce") | ("dudit", _) if word(1) == "code" || word(2) == "code" => {
                return if word(1) == "present" { Target::Here } else { Target::Code(last_code) };
            }
            ("du", _) => 1,
            ("de", "la" | "l") => 2,
            ("des" | "de" | "d", _) => 1,
            _ => return Target::Here,
        };
        for (title, code) in &self.titles {
            if words[start..].starts_with(title) {
                return Target::Code(*code);
            }
        }
        // A code that the index does not hold, or a text of another kind.
        let kind = words[start..].iter().find(|w| *w != "meme" && *w != "presente" && *w != "present");
        match kind {
            Some(kind) if kind == "code" || ELSEWHERE.contains(&kind.as_str()) => Target::Elsewhere,
            _ => Target::Here,
        }
    }
}

fn is_number(word: &Token) -> bool {
    word.form.starts_with(|c: char| c.is_ascii_digit())
}

/// "R. 123-4" and "r123-4" are the same number, "200 quater-0 A" is four words.
fn key(words: &[Token]) -> String {
    words.iter().map(|w| w.form.as_str()).collect::<Vec<_>>().join(" ")
}

/// Starting at a number: each number of the list as a range of words, then what comes next.
fn enumeration(text: &str, words: &[Token], from: usize) -> (Vec<(usize, usize)>, usize) {
    let mut list = Vec::new();
    let mut i = from;
    loop {
        let mut end = i + 1;
        while end < words.len() && end < i + 5 && continues(text, words, end) {
            end += 1;
        }
        list.push((i, end));
        let mut next = end;
        while next < words.len()
            && next < end + 4
            && matches!(words[next].form.as_str(), "et" | "ou" | "à" | "l" | "les" | "aux" | "article" | "articles" | "des")
        {
            next += 1;
        }
        let gap = |a: usize, b: usize| text[words[a].end..words[b].start].trim();
        let separated = next < words.len() && (end..=next).all(|w| matches!(gap(w - 1, w), "" | "," | "'" | "’"));
        let number = separated && (is_number(&words[next]) || text::is_reference(&words[next].form));
        // "l'article 3, 2 mois" is no list: a bare comma only goes on after a plural or before "L. 4".
        let plural = from > 0 && words[from - 1].form == "articles";
        if !number || next == end && (gap(end - 1, end) != "," || !plural && is_number(&words[next])) {
            return (list, end);
        }
        i = next;
    }
}

/// Does this word belong to the number before it: "bis", "A", the 0 of "quater-0"?
fn continues(text: &str, words: &[Token], i: usize) -> bool {
    let word = &words[i];
    let gap = &text[words[i - 1].end..word.start];
    let source = &text[word.start..word.end];
    match gap {
        " " => SUFFIXES.contains(&word.form.as_str()) || (source.len() == 1 && source.starts_with(|c: char| c.is_ascii_uppercase())),
        "-" => is_number(word),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::Code;

    /// Links found in `text`, read in the Code civil, as "code number".
    fn links(text: &str) -> Vec<String> {
        let titles = ["Code civil", "Code de la consommation", "Code général des impôts", "Livre des procédures fiscales"];
        let codes = titles.iter().map(|t| Code { id: String::new(), title: t.to_string() }).collect();
        let nums = [
            (0, "1240"),
            (0, "1240-1"),
            (0, "16"),
            (1, "L121-1"),
            (1, "R*121-2"),
            (2, "200"),
            (2, "200 quater-0 A"),
            (2, "1609 nonies C"),
            (3, "L16"),
        ];
        let articles: Vec<_> = nums
            .iter()
            .map(|&(code, num)| Article {
                id: String::new(),
                code,
                num: num.into(),
                from: String::new(),
                until: None,
                path: vec![],
                text: String::new(),
                note: String::new(),
                links: vec![],
                cites: vec![],
            })
            .collect();
        let linker = Linker::new(&Header { codes, ..Header::default() }, &articles);
        linker
            .find(text, 0)
            .iter()
            .map(|l| {
                let (code, num) = nums[l.to as usize];
                format!("{} {num} [{}]", titles[code], &text[l.start..l.end])
            })
            .collect()
    }

    #[test]
    fn follows_the_text_named_after_the_numbers() {
        assert_eq!(links("Voir l'article 1240, 16 ans après."), ["Code civil 1240 [1240]"]);
        assert_eq!(
            links("aux articles L. 121-1 et R.* 121-2 du code de la consommation, puis à l'article 1240-1"),
            ["Code de la consommation L121-1 [L. 121-1]", "Code de la consommation R*121-2 [R.* 121-2]", "Code civil 1240-1 [1240-1]"]
        );
        assert_eq!(
            links("Les articles 200, 200 quater-0 A et 1609 nonies C du code général des impôts et L. 16 du livre des procédures fiscales"),
            [
                "Code général des impôts 200 [200]",
                "Code général des impôts 200 quater-0 A [200 quater-0 A]",
                "Code général des impôts 1609 nonies C [1609 nonies C]",
                "Livre des procédures fiscales L16 [L. 16]"
            ]
        );
        assert_eq!(
            links("l'article 1240 du présent code et l'article L. 121-1 du code de la consommation, l'article R. 121-2 du même code").len(),
            3
        );
        assert_eq!(
            links("en application du code de la consommation, notamment de son article L. 121-1"),
            ["Code de la consommation L121-1 [L. 121-1]"]
        );
    }

    #[test]
    fn leaves_other_texts_alone() {
        for text in [
            "l'article 16 de la loi n° 78-17",
            "article 16 du décret du 1er mars",
            "l'article 16 du code du travail",
            "les 1240 euros",
            "l'article 1999",
            "à l'article 200 decies A",
            "aux articles 16 et 1240 de l'ordonnance",
        ] {
            assert_eq!(links(text), [""; 0], "{text}");
        }
    }
}
