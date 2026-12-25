//! What was typed, taken apart.

use crate::analysis::BREAK;
use crate::text::{Token, fold, is_function_word, is_reference, tokens};

/// Words that ask rather than describe. They are left out when others remain.
const ASKING: &[&str] =
    &["comment", "pourquoi", "quand", "combien", "puis", "peut", "peux", "doit", "dois", "ai", "ma", "mon", "mes", "faut"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub words: Vec<Word>,
    pub phrases: Vec<Phrase>,
    /// Words and phrases that no result may hold.
    pub without: Vec<Phrase>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Word {
    /// In lower case, with its accents.
    pub form: String,
    /// The cursor is still on it: it may be the start of a longer word.
    pub open: bool,
}

/// Searchable words in a row, each with the function words before it. A single excluded word is
/// a phrase of one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Phrase {
    pub words: Vec<(String, String)>,
}

impl Query {
    pub fn parse(typed: &str) -> Query {
        let mut query = Query::default();
        let mut words: Vec<Word> = Vec::new();
        let mut rest = typed;
        while let Some(c) = rest.chars().next() {
            // A hyphen excludes only at the start of a word: "procès-verbal" is not concerned.
            let without = c == '-' && !typed[..typed.len() - rest.len()].ends_with(|c: char| c.is_alphanumeric());
            let body = if without { &rest[1..] } else { rest };
            if let Some(quoted) = body.strip_prefix(QUOTES) {
                let end = quoted.find(QUOTES);
                let phrase = Phrase::parse(&quoted[..end.unwrap_or(quoted.len())]);
                rest = end.map_or("", |end| quoted[end..].trim_start_matches(|c| quoted[end..].starts_with(c) && QUOTES.contains(&c)));
                if !phrase.words.is_empty() {
                    if without { &mut query.without } else { &mut query.phrases }.push(phrase);
                }
                continue;
            }
            let end =
                body.char_indices().skip(1).find(|&(i, c)| QUOTES.contains(&c) || c == '-' && body[..i].ends_with(char::is_whitespace));
            let end = end.map_or(body.len(), |(i, _)| i);
            if without {
                // Only the word that touches the hyphen.
                let end = body.find(char::is_whitespace).unwrap_or(body.len()).min(end);
                let phrase = Phrase::parse(&body[..end]);
                if !phrase.words.is_empty() {
                    query.without.push(phrase);
                }
                rest = &body[end..];
                continue;
            }
            let found = tokens(&body[..end]);
            let last = found.last().map_or(0, |t| t.end);
            words.extend(found.into_iter().filter(|t| !is_function_word(&fold(&t.form))).map(|Token { form, end: at, .. }| Word {
                open: at == last && last == body.len() && form.bytes().all(|b| !b.is_ascii_digit()),
                form,
            }));
            rest = &body[end..];
        }
        let asking = |w: &Word| ASKING.contains(&fold(&w.form).as_str());
        if words.iter().any(|w| !asking(w)) || !query.phrases.is_empty() {
            words.retain(|w| !asking(w));
        }
        for word in words {
            if !query.words.iter().any(|w| w.form == word.form) {
                query.words.push(word);
            }
        }
        query
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.phrases.is_empty()
    }
}

const QUOTES: [char; 5] = ['"', '«', '»', '“', '”'];

impl Phrase {
    fn parse(text: &str) -> Phrase {
        let mut words = Vec::new();
        let mut glue = String::new();
        for token in tokens(text) {
            let folded = fold(&token.form);
            if !is_function_word(&folded) {
                words.push((std::mem::take(&mut glue), token.form));
            } else {
                if !glue.is_empty() {
                    glue.push(' ');
                }
                glue.push_str(&folded);
            }
        }
        // What stands before the first word is not looked at.
        if let Some(first) = words.first_mut() {
            first.0 = String::new();
        }
        debug_assert!(words.iter().all(|w| w.0 != BREAK));
        Phrase { words }
    }
}

/// The number of an article, looked for by its number: "art. L. 121-1 consommation".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reference {
    /// The ways to read the number, longest first, each with the words that are left.
    pub readings: Vec<(String, Vec<String>)>,
}

impl Reference {
    pub fn parse(typed: &str) -> Option<Reference> {
        if typed.contains(QUOTES) {
            return None;
        }
        let words: Vec<String> = tokens(typed).into_iter().map(|t| t.form).collect();
        let naming = |w: &str| matches!(w, "article" | "articles" | "art" | "code");
        let numbered = |w: &str| is_reference(w) || w.starts_with(|c: char| c.is_ascii_digit());
        let start = words.iter().position(|w| numbered(w))?;
        let left = |from: usize| -> Vec<String> {
            let others = words[..start].iter().chain(&words[from..]);
            others.filter(|w| !naming(w) && !is_function_word(&fold(w))).cloned().collect()
        };
        let ends = (start + 1..=words.len().min(start + 4)).rev();
        Some(Reference { readings: ends.map(|end| (words[start..end].concat(), left(end))).collect() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(typed: &str) -> String {
        let query = Query::parse(typed);
        let phrase = |p: &Phrase| {
            p.words.iter().map(|(g, w)| if g.is_empty() { w.clone() } else { format!("[{g}]{w}") }).collect::<Vec<_>>().join(" ")
        };
        let mut parts: Vec<String> = query.words.iter().map(|w| format!("{}{}", w.form, if w.open { "…" } else { "" })).collect();
        parts.extend(query.phrases.iter().map(|p| format!("\"{}\"", phrase(p))));
        parts.extend(query.without.iter().map(|p| format!("-{}", phrase(p))));
        parts.join(", ")
    }

    #[test]
    fn takes_queries_apart() {
        assert_eq!(shown("responsabilité du fait des choses"), "responsabilité, fait, choses…");
        assert_eq!(shown("vol à l'étalage "), "vol, étalage");
        assert_eq!(shown("bail \"clause de non-concurrence\" -commercial"), "bail, \"clause [de]non concurrence\", -commercial");
        assert_eq!(shown("« les faits » procès-verbal -\"en l'état\" fin"), "procès, verbal, fin…, \"faits\", -état");
        assert_eq!(shown("comment porter plainte ?"), "porter, plainte");
        assert_eq!(shown("comment"), "comment…");
        assert_eq!(shown("\"force ma"), "\"force ma\"");
        assert_eq!(shown("de la, - \"\" «"), "");
        assert_eq!(shown("vol vol vols"), "vol, vols…");
        assert_eq!(shown("article 1240"), "article, 1240");
    }

    #[test]
    fn reads_references() {
        let first = |typed: &str| Reference::parse(typed).map(|r| r.readings);
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        assert_eq!(
            first("art. L. 121-1 du code de la consommation").unwrap().last().unwrap(),
            &("l121-1".into(), words(&["consommation"]))
        );
        assert_eq!(first("235 ter ZD CGI").unwrap()[1], ("235terzd".into(), words(&["cgi"])));
        assert_eq!(first("code civil 1240").unwrap(), [("1240".into(), words(&["civil"]))]);
        assert_eq!(first("responsabilité"), None);
    }
}
