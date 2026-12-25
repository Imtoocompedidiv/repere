//! From a text to the words the index knows. `docs/spec.md` states the same rules in prose.

use crate::stem::stem;

/// A word as it stands in the text, in lower case with its accents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub form: String,
    /// Bytes of the source it covers.
    pub start: usize,
    pub end: usize,
}

/// Words that carry grammar and little meaning. They are not searchable by themselves, but the
/// index remembers which of them stand between two others, so quoted phrases stay exact.
const FUNCTION_WORDS: &[&str] = &[
    "au", "aux", "avec", "ce", "ces", "cet", "cette", "ceux", "celui", "celle", "celles", "dans", "de", "des", "du",
    "elle", "elles", "en", "est", "et", "eux", "il", "ils", "la", "le", "les", "leur", "leurs", "lui", "mais", "me",
    "ne", "ni", "nos", "notre", "nous", "on", "ont", "ou", "par", "pas", "pour", "qu", "que", "quel", "quelle",
    "quelles", "quels", "qui", "quoi", "sa", "se", "ses", "si", "son", "sont", "sur", "ta", "te", "tes", "tu", "un",
    "une", "vos", "votre", "vous",
];

/// `folded` has no accents. Single letters count as function words: they are elisions or list marks.
pub fn is_function_word(folded: &str) -> bool {
    folded.len() == 1 && folded.as_bytes()[0].is_ascii_lowercase() || FUNCTION_WORDS.contains(&folded)
}

/// The entry of the index under which a form is filed.
pub fn term(form: &str) -> String {
    if form.starts_with(|c: char| c.is_ascii_digit()) || is_reference(form) { form.into() } else { fold(&stem(form)) }
}

/// "l121-1": a letter or "lo" followed by a number.
pub fn is_reference(form: &str) -> bool {
    let digits = form.trim_start_matches(|c: char| c.is_ascii_lowercase());
    digits.len() < form.len() && digits.starts_with(|c: char| c.is_ascii_digit())
}

/// The number of an article as one word: "235terzd" for "235 ter ZD", "l121-1" for "L. 121-1".
/// Annexes and other articles without a number of their own have none.
pub fn number_key(num: &str) -> Option<String> {
    let words = tokens(num);
    let numbered = |t: &Token| is_reference(&t.form) || t.form.starts_with(|c: char| c.is_ascii_digit());
    words.first().filter(|t| numbered(t))?;
    Some(words.iter().map(|t| t.form.as_str()).collect())
}

pub fn fold(text: &str) -> String {
    text.chars().map(fold_char).collect()
}

pub fn fold_char(c: char) -> char {
    match c {
        'à'..='å' | 'ā' => 'a',
        'ç' => 'c',
        'è'..='ë' | 'ē' => 'e',
        'ì'..='ï' => 'i',
        'ñ' => 'n',
        'ò'..='ö' | 'ō' => 'o',
        'ù'..='ü' | 'ū' => 'u',
        'ý' | 'ÿ' => 'y',
        c => c,
    }
}

/// Keyboards type the micro sign of "µg", texts may have the Greek letter.
fn lower(c: char) -> char {
    if c == '\u{b5}' { 'μ' } else { c.to_lowercase().next().unwrap_or(c) }
}

fn letter(c: char) -> bool {
    matches!(lower(c), 'a'..='z' | 'ß'..='ö' | 'ø'..='ɏ' | 'Ͱ'..='Ͽ')
}

fn space(c: char) -> bool {
    matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\u{2009}')
}

/// All words of `text`, function words included.
pub fn tokens(text: &str) -> Vec<Token> {
    let mut found = Vec::new();
    let mut rest = Cursor { text, at: 0 };
    while let Some(c) = rest.peek() {
        let start = rest.at;
        let form = if let Some(reference) = rest.reference() {
            reference
        } else if c.is_ascii_digit() {
            rest.number()
        } else if letter(c) {
            rest.word()
        } else {
            rest.at += c.len_utf8();
            continue;
        };
        found.push(Token { form, start, end: rest.at });
    }
    found
}

struct Cursor<'a> {
    text: &'a str,
    at: usize,
}

impl Cursor<'_> {
    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }

    fn take(&mut self, wanted: impl Fn(char) -> bool) -> Option<char> {
        let c = self.peek().filter(|&c| wanted(c))?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn word(&mut self) -> String {
        let mut form = String::new();
        while let Some(c) = self.take(letter) {
            match lower(c) {
                'œ' => form.push_str("oe"),
                'æ' => form.push_str("ae"),
                c => form.push(c),
            }
        }
        form
    }

    /// "1240", "1384-1", "15 000" as "15000", "1er".
    fn number(&mut self) -> String {
        let mut form = self.digits();
        if form.len() <= 3 {
            while let Some(group) = self.thousands() {
                form.push_str(&group);
            }
        }
        form.push_str(&self.hyphenated());
        form.push_str(&self.word());
        form
    }

    fn digits(&mut self) -> String {
        std::iter::from_fn(|| self.take(|c| c.is_ascii_digit())).collect()
    }

    /// A space and exactly three digits.
    fn thousands(&mut self) -> Option<String> {
        let back = self.at;
        if self.take(space).is_some() {
            let group = self.digits();
            if group.len() == 3 {
                return Some(group);
            }
        }
        self.at = back;
        None
    }

    /// Any "-12" parts.
    fn hyphenated(&mut self) -> String {
        let mut parts = String::new();
        loop {
            let back = self.at;
            let digits = self.take(|c| matches!(c, '-' | '\u{2010}' | '\u{2011}')).map(|_| self.digits());
            match digits {
                Some(digits) if !digits.is_empty() => {
                    parts.push('-');
                    parts.push_str(&digits);
                }
                _ => {
                    self.at = back;
                    return parts;
                }
            }
        }
    }

    /// The number of an article of a modern code, however it is typed: "L. 121-1", "R.* 121-1",
    /// "L.O. 6111-1", "l121-1". Returns "l121-1" or nothing, leaving the cursor where it was.
    fn reference(&mut self) -> Option<String> {
        let back = self.at;
        let found = self.lettered_number();
        if found.is_none() {
            self.at = back;
        }
        found
    }

    fn lettered_number(&mut self) -> Option<String> {
        let first = self.take(|c| matches!(c, 'L' | 'R' | 'D' | 'A' | 'l' | 'r' | 'd' | 'a'))?;
        let mut form = lower(first).to_string();
        let mut marked = first.is_uppercase();
        marked |= self.take(|c| c == '.').is_some();
        if form == "l" && self.take(|c| matches!(c, 'O' | 'o')).is_some() {
            form.push('o');
            marked |= self.take(|c| c == '.').is_some();
        }
        // The star marks a decree taken in the Council of State. It is not part of the number.
        self.take(space);
        while self.take(|c| matches!(c, '*' | '.')).is_some() {
            marked = true;
        }
        let glued = !self.text[..self.at].ends_with(space);
        self.take(space);
        let glued = glued && !self.text[..self.at].ends_with(space);
        let digits = self.digits();
        let parts = self.hyphenated();
        // "il a 12 ans" must not become article A12.
        if digits.is_empty() || !(marked || glued || !parts.is_empty()) || self.peek().is_some_and(letter) {
            return None;
        }
        Some(form + &digits + &parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forms(text: &str) -> String {
        tokens(text).into_iter().map(|t| t.form).collect::<Vec<_>>().join("|")
    }

    #[test]
    fn splits_french() {
        assert_eq!(forms("L’œuvre d'Émile, c’est-à-dire"), "l|oeuvre|d|émile|c|est|à|dire");
        assert_eq!(forms("procès-verbal du 1er mars"), "procès|verbal|du|1er|mars");
        assert_eq!(forms("15 000 € ou 3,5 %, 12 345 678"), "15000|ou|3|5|12345678");
        assert_eq!(forms("loi n° 2019-222"), "loi|n|2019-222");
    }

    #[test]
    fn joins_article_numbers() {
        assert_eq!(forms("les articles L. 121-1 et R.* 123-4-1"), "les|articles|l121-1|et|r123-4-1");
        assert_eq!(forms("L.O. 6111-1, LO 144, L1 et D*12"), "lo6111-1|lo144|l1|et|d12");
        assert_eq!(forms("l121-1 r. 12 l 761-1"), "l121-1|r12|l761-1");
        assert_eq!(forms("il a 12 ans, l'article 1240 et 1240-1"), "il|a|12|ans|l|article|1240|et|1240-1");
        assert_eq!(forms("A 12h, L3bis, D21S11"), "a|12h|l|3bis|d|21s|11");
        assert_eq!(forms("40 \u{b5}g, 40 \u{3bc}g, 1383 \u{130}"), "40|μg|40|μg|1383|i");
    }

    #[test]
    fn files_forms_under_one_entry() {
        for form in ["responsabilité", "responsabilités", "responsable"] {
            assert_eq!(term(form), "respons");
        }
        assert_eq!(term("l121-1"), "l121-1");
        assert_eq!(term("1er"), "1er");
        assert!(is_function_word("de") && is_function_word("l") && !is_function_word("sans"));
    }
}
