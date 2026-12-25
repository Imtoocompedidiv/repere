//! The French stemmer of the Snowball project, version 3.2, written by hand.
//!
//! The rules are those of `algorithms/french.sbl`. The names of its routines are kept so that the
//! two can be read side by side. Snowball reads a word from its end and lets a rule change the
//! word even when the rule then fails, which is why several functions below edit before they
//! return `false`.

/// `word` must be in lower case.
pub fn stem(word: &str) -> String {
    let mut w = Word { c: word.chars().collect(), v: 0, r1: 0, r2: 0 };
    w.elisions();
    w.prelude();
    w.mark_regions();
    if w.standard_suffix() || w.i_verb_suffix() || w.verb_suffix() {
        match w.c.last() {
            Some('Y') => *w.c.last_mut().unwrap() = 'i',
            Some('ç') => *w.c.last_mut().unwrap() = 'c',
            _ => {}
        }
    } else {
        w.residual_suffix();
    }
    w.un_double();
    w.un_accent();
    w.postlude()
}

struct Word {
    c: Vec<char>,
    /// Starts of the regions RV, R1 and R2. They stay put while the word shrinks.
    v: usize,
    r1: usize,
    r2: usize,
}

fn vowel(c: char) -> bool {
    "aeiouyâàëéêèïîôûù".contains(c)
}

const STANDARD: &[&str] = &[
    "ance",
    "iqUe",
    "isme",
    "able",
    "iste",
    "eux",
    "ances",
    "iqUes",
    "ismes",
    "ables",
    "istes",
    "atrice",
    "ateur",
    "ation",
    "atrices",
    "ateurs",
    "ations",
    "logie",
    "logies",
    "usion",
    "ution",
    "usions",
    "utions",
    "ence",
    "ences",
    "ement",
    "ements",
    "ité",
    "ités",
    "if",
    "ive",
    "ifs",
    "ives",
    "eaux",
    "aux",
    "oux",
    "euse",
    "euses",
    "issement",
    "issements",
    "amment",
    "emment",
    "ment",
    "ments",
];
const I_VERB: &[&str] = &[
    "îmes", "ît", "îtes", "i", "ie", "ies", "ir", "ira", "irai", "iraIent", "irais", "irait", "iras", "irent", "irez", "iriez", "irions",
    "irons", "iront", "is", "issaIent", "issais", "issait", "issant", "issante", "issantes", "issants", "isse", "issent", "isses", "issez",
    "issiez", "issions", "issons", "it",
];
const VERB: &[&str] = &[
    "ions", "é", "ée", "ées", "és", "èrent", "er", "era", "erai", "eraIent", "erais", "erait", "eras", "erez", "eriez", "erions", "erons",
    "eront", "ez", "iez", "âmes", "ât", "âtes", "a", "ai", "aIent", "ait", "ant", "ante", "antes", "ants", "as", "asse", "assent", "asses",
    "assiez", "assions", "ais", "aise", "aises", "eais",
];

impl Word {
    fn elisions(&mut self) {
        let end = match self.c[..] {
            ['c' | 'd' | 'j' | 'l' | 'm' | 'n' | 's' | 't' | 'z', '\'', _, ..] => 2,
            ['q', 'u', '\'', _, ..] => 3,
            _ => 0,
        };
        self.c.drain(..end);
    }

    /// Put in upper case the i, u and y that act as consonants. H marks a removed diaeresis.
    fn prelude(&mut self) {
        let mut at = 0;
        while at < self.c.len() {
            let next = self.c.get(at + 1).copied().unwrap_or('.');
            let after = self.c.get(at + 2).copied().unwrap_or('.');
            match self.c[at] {
                c if vowel(c) && next == 'u' && vowel(after) => self.c[at + 1] = 'U',
                c if vowel(c) && next == 'i' && vowel(after) => self.c[at + 1] = 'I',
                c if vowel(c) && next == 'y' => self.c[at + 1] = 'Y',
                'ë' => _ = self.c.splice(at..=at, ['H', 'e']),
                'ï' => _ = self.c.splice(at..=at, ['H', 'i']),
                'y' if vowel(next) => self.c[at] = 'Y',
                'q' if next == 'u' => self.c[at + 1] = 'U',
                _ => at += 1,
            }
        }
    }

    fn mark_regions(&mut self) {
        let c = &self.c;
        let end = c.len();
        let past = |from: usize, want: bool| (from..end).find(|&i| vowel(c[i]) == want).map(|i| i + 1);
        self.v = match c[..] {
            [a, b, _, ..] if vowel(a) && vowel(b) => 3,
            ['p', 'a', 'r', ..] | ['c', 'o', 'l', ..] | ['t', 'a', 'p', ..] => 3,
            ['n', 'i', d, ..] if vowel(d) => 3,
            _ => past(1, true).unwrap_or(end),
        };
        let region = |from| past(from, true).and_then(|i| past(i, false));
        self.r1 = region(0).unwrap_or(end);
        self.r2 = region(self.r1).unwrap_or(end);
    }

    /// Start of the longest suffix of the list that the word ends with.
    fn substring<'a>(&self, list: &[&'a str]) -> Option<(usize, &'a str)> {
        let found = list.iter().filter(|s| self.ends(self.c.len(), s)).max_by_key(|s| s.chars().count())?;
        Some((self.c.len() - found.chars().count(), found))
    }

    /// Does `c[..end]` end with `suffix`?
    fn ends(&self, end: usize, suffix: &str) -> bool {
        let n = suffix.chars().count();
        n <= end && self.c[end - n..end].iter().copied().eq(suffix.chars())
    }

    fn replace(&mut self, from: usize, with: &str) -> bool {
        self.c.truncate(from);
        self.c.extend(with.chars());
        true
    }

    /// Delete `suffix` where the word now ends with it in R2; say whether it did.
    fn drop_in_r2(&mut self, suffix: &str) -> bool {
        let end = self.c.len();
        let at = end - suffix.chars().count().min(end);
        self.ends(end, suffix) && self.r2 <= at && self.replace(at, "")
    }

    /// The same, or change the suffix when it stands before R2.
    fn drop_or_change(&mut self, suffix: &str, with: &str) {
        if self.ends(self.c.len(), suffix) && !self.drop_in_r2(suffix) {
            self.replace(self.c.len() - suffix.chars().count(), with);
        }
    }

    fn standard_suffix(&mut self) -> bool {
        let Some((at, suffix)) = self.substring(STANDARD) else { return false };
        let before = at.checked_sub(1).map(|i| self.c[i]);
        let (rv, r1, r2) = (self.v <= at, self.r1 <= at, self.r2 <= at);
        match suffix.trim_end_matches('s') {
            "ance" | "iqUe" | "isme" | "able" | "iste" | "eux" => r2 && self.replace(at, ""),
            "atrice" | "ateur" | "ation" => {
                r2 && self.replace(at, "") && {
                    self.drop_or_change("ic", "iqU");
                    true
                }
            }
            "logie" => r2 && self.replace(at, "log"),
            "usion" | "ution" => r2 && self.replace(at, "u"),
            "ence" => r2 && self.replace(at, "ent"),
            "ement" => rv && self.replace(at, "") && self.after_ement(),
            "ité" => {
                r2 && self.replace(at, "") && {
                    match self.substring(&["abil", "ic", "iv"]) {
                        Some((_, "abil")) => self.drop_or_change("abil", "abl"),
                        Some((_, "ic")) => self.drop_or_change("ic", "iqU"),
                        Some(_) => _ = self.drop_in_r2("iv"),
                        None => {}
                    }
                    true
                }
            }
            "if" | "ive" => {
                r2 && self.replace(at, "") && {
                    if self.drop_in_r2("at") {
                        self.drop_or_change("ic", "iqU");
                    }
                    true
                }
            }
            "eaux" => self.replace(at, "eau"),
            "aux" => r1 && self.replace(at, "al"),
            "oux" => before.is_some_and(|c| "bhjlnp".contains(c)) && self.replace(at, "ou"),
            "euse" => (r2 && self.replace(at, "")) || (r1 && self.replace(at, "eux")),
            "issement" => r1 && before.is_some_and(|c| !vowel(c)) && self.replace(at, ""),
            // These three hand the word over to the verb rules.
            "amment" => rv && self.replace(at, "ant") && false,
            "emment" => rv && self.replace(at, "ent") && false,
            "ment" => before.is_some_and(vowel) && self.v < at && self.replace(at, "") && false,
            _ => unreachable!("every suffix of the list is handled"),
        }
    }

    fn after_ement(&mut self) -> bool {
        match self.substring(&["iv", "eus", "abl", "iqU", "ièr", "Ièr"]) {
            Some((_, "iv")) => _ = self.drop_in_r2("iv") && self.drop_in_r2("at"),
            Some((at, "eus")) => _ = self.drop_in_r2("eus") || (self.r1 <= at && self.replace(at, "eux")),
            Some((at, "ièr" | "Ièr")) if self.v <= at => _ = self.replace(at, "i"),
            Some((_, other @ ("abl" | "iqU"))) => _ = self.drop_in_r2(other),
            _ => {}
        }
        true
    }

    /// The longest suffix of the list that lies within RV.
    fn substring_in_rv<'a>(&self, list: &[&'a str]) -> Option<(usize, &'a str)> {
        let room = self.c.len().checked_sub(self.v)?;
        let fits: Vec<&str> = list.iter().copied().filter(|s| s.chars().count() <= room).collect();
        self.substring(&fits)
    }

    fn i_verb_suffix(&mut self) -> bool {
        let Some((at, _)) = self.substring_in_rv(I_VERB) else { return false };
        at > self.v && self.c[at - 1] != 'H' && !vowel(self.c[at - 1]) && self.replace(at, "")
    }

    fn verb_suffix(&mut self) -> bool {
        let Some((at, suffix)) = self.substring_in_rv(VERB) else { return false };
        match suffix {
            "ions" => self.r2 <= at && self.replace(at, ""),
            "ais" | "aise" | "aises" => {
                let kept = (at == 3 && self.ends(at, "al")) || self.ends(at, "auv") || self.ends(at, "épl");
                !kept && self.replace(at, "")
            }
            "âmes" | "ât" | "âtes" | "a" | "ai" | "aIent" | "ait" | "ant" | "ante" | "antes" | "ants" | "as" | "asse" | "assent"
            | "asses" | "assiez" | "assions" => {
                let with_e = at > self.v && self.c[at - 1] == 'e';
                self.replace(at - with_e as usize, "")
            }
            _ => self.replace(at, ""),
        }
    }

    fn residual_suffix(&mut self) {
        if let [.., before, 's'] = self.c[..] {
            let end = self.c.len() - 1;
            if self.ends(end, "Hi") || !"aiouès".contains(before) {
                self.c.pop();
            }
        }
        match self.substring_in_rv(&["ion", "ier", "ière", "Ier", "Ière", "e"]) {
            Some((at, "ion")) => {
                if self.r2 <= at && at > self.v && matches!(self.c[at - 1], 's' | 't') {
                    self.replace(at, "");
                }
            }
            Some((at, "e")) => _ = self.replace(at, ""),
            Some((at, _)) => _ = self.replace(at, "i"),
            None => {}
        }
    }

    fn un_double(&mut self) {
        if self.substring(&["enn", "onn", "ett", "ell", "eill"]).is_some() {
            self.c.pop();
        }
    }

    fn un_accent(&mut self) {
        let consonants = self.c.iter().rev().take_while(|&&c| !vowel(c)).count();
        if let Some(i) = self.c.len().checked_sub(consonants + 1)
            && consonants > 0
            && matches!(self.c[i], 'é' | 'è')
        {
            self.c[i] = 'e';
        }
    }

    fn postlude(self) -> String {
        let mut out = String::with_capacity(self.c.len());
        let mut letters = self.c.into_iter().peekable();
        while let Some(c) = letters.next() {
            match c {
                'I' => out.push('i'),
                'U' => out.push('u'),
                'Y' => out.push('y'),
                'H' => match letters.next_if(|&n| n == 'e' || n == 'i') {
                    Some('e') => out.push('ë'),
                    Some(_) => out.push('ï'),
                    None => {}
                },
                c => out.push(c),
            }
        }
        out
    }
}
