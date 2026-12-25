//! Words within a few typing errors of another, found without reading the whole dictionary.
//!
//! The dictionary is cut into pages, and the page keeps in memory the first word of each. Walking
//! a Levenshtein automaton alongside those words tells which pages can hold a neighbour at all:
//! only those are fetched. An error is a letter added, missing or replaced, or two neighbours
//! swapped (the "optimal string alignment" distance).

pub struct Near {
    word: Vec<u8>,
    errors: u8,
}

/// Two rows of the distance table and the letter that led to the last one.
struct State {
    row: Vec<u8>,
    before: Vec<u8>,
    last: u8,
}

const LETTERS: std::ops::RangeInclusive<u8> = b'a'..=b'z';

impl Near {
    /// `word` is made of the letters a to z.
    pub fn new(word: &str, errors: u8) -> Self {
        Near { word: word.into(), errors }
    }

    /// The number of errors, if few enough.
    pub fn distance(&self, other: &str) -> Option<u8> {
        let mut state = self.start();
        for &c in other.as_bytes() {
            state = self.step(&state, c);
            if !self.alive(&state) {
                return None;
            }
        }
        self.accepted(&state)
    }

    /// Can a word `w` with `from <= w`, and `w < to` when there is an end, be close enough?
    pub fn meets(&self, from: &str, to: Option<&str>) -> bool {
        self.first_after(from).is_some_and(|w| to.is_none_or(|to| w.as_slice() < to.as_bytes()))
    }

    /// The first string close enough, in alphabetical order, that does not come before `from`.
    fn first_after(&self, from: &str) -> Option<Vec<u8>> {
        let from = from.as_bytes();
        let mut states = vec![self.start()];
        for &c in from {
            let next = self.step(&states[states.len() - 1], c);
            if !LETTERS.contains(&c) || !self.alive(&next) {
                break;
            }
            states.push(next);
        }
        if states.len() > from.len() {
            return Some(self.complete(from.to_vec(), states.pop()?));
        }
        // No such string starts with `from`: raise its last possible letter and end at the earliest.
        while let Some(state) = states.pop() {
            let shared = &from[..states.len()];
            for c in LETTERS.filter(|&c| c > from[shared.len()]) {
                let next = self.step(&state, c);
                if self.alive(&next) {
                    return Some(self.complete([shared, &[c]].concat(), next));
                }
            }
        }
        None
    }

    fn complete(&self, mut word: Vec<u8>, mut state: State) -> Vec<u8> {
        while self.accepted(&state).is_none() {
            let (c, next) = LETTERS
                .map(|c| (c, self.step(&state, c)))
                .find(|(_, next)| self.alive(next))
                .expect("a live state always leads to a match");
            word.push(c);
            state = next;
        }
        word
    }

    fn start(&self) -> State {
        let row: Vec<u8> = (0..=self.word.len()).map(|i| self.cap(i as u32)).collect();
        State { before: row.clone(), row, last: 0 }
    }

    fn cap(&self, distance: u32) -> u8 {
        distance.min(self.errors as u32 + 1) as u8
    }

    fn step(&self, state: &State, c: u8) -> State {
        let mut row = vec![self.cap(state.row[0] as u32 + 1)];
        for (i, &w) in self.word.iter().enumerate() {
            let mut best = (state.row[i] + (w != c) as u8).min(state.row[i + 1] + 1).min(row[i] + 1);
            if i > 0 && w == state.last && self.word[i - 1] == c {
                best = best.min(state.before[i - 1] + 1);
            }
            row.push(self.cap(best as u32));
        }
        State { row, before: state.row.clone(), last: c }
    }

    fn alive(&self, state: &State) -> bool {
        state.row.iter().any(|&d| d <= self.errors)
    }

    fn accepted(&self, state: &State) -> Option<u8> {
        state.row.last().copied().filter(|&d| d <= self.errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Random;

    /// The definition, computed on the full table.
    fn distance(a: &[u8], b: &[u8]) -> u8 {
        let mut d = vec![vec![0; b.len() + 1]; a.len() + 1];
        for i in 0..=a.len() {
            for j in 0..=b.len() {
                d[i][j] = if i == 0 || j == 0 {
                    (i + j) as u8
                } else {
                    let mut best = (d[i - 1][j - 1] + (a[i - 1] != b[j - 1]) as u8).min(d[i - 1][j] + 1).min(d[i][j - 1] + 1);
                    if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                        best = best.min(d[i - 2][j - 2] + 1);
                    }
                    best
                };
            }
        }
        d[a.len()][b.len()]
    }

    fn words(letters: u8, longest: usize) -> Vec<Vec<u8>> {
        let mut all: Vec<Vec<u8>> = vec![vec![]];
        let mut from = 0;
        for _ in 0..longest {
            let to = all.len();
            for i in from..to {
                all.extend((0..letters).map(|c| [&all[i][..], &[b'a' + c]].concat()).collect::<Vec<_>>());
            }
            from = to;
        }
        all
    }

    #[test]
    fn every_pair_of_short_words_over_three_letters() {
        let all = words(3, 5);
        for a in all.iter().filter(|w| w.len() <= 4) {
            for errors in 1..=2 {
                let near = Near::new(std::str::from_utf8(a).unwrap(), errors);
                for b in &all {
                    let expected = Some(distance(a, b)).filter(|&d| d <= errors);
                    assert_eq!(near.distance(std::str::from_utf8(b).unwrap()), expected, "{a:?} {b:?}");
                }
            }
        }
    }

    /// `first_after` is checked against a search through all strings of the alphabet. Only three
    /// letters are enumerated, so the comparison is on strings that use no other letter.
    #[test]
    fn a_range_is_skipped_only_when_it_holds_nothing() {
        let mut random = Random::from_env("fuzzy");
        let mut all = words(3, 6);
        all.sort();
        let text = |w: &[u8]| String::from_utf8(w.to_vec()).unwrap();
        let (mut met, mut skipped) = (0, 0);
        for _ in 0..3000 {
            let word = &all[1 + random.below(300)];
            let near = Near::new(&text(word), 1 + random.below(2) as u8);
            let (a, b) = (random.below(all.len()), random.below(200));
            let to = all.get(a + b).map(|w| text(w));
            let holds = all[a..(a + b).min(all.len())].iter().any(|w| near.distance(&text(w)).is_some());
            let meets = near.meets(&text(&all[a]), to.as_deref());
            assert!(meets || !holds, "{} missed in {:?}..{to:?}", text(word), text(&all[a]));
            // What it announces does exist: the string it found is close enough and inside.
            if meets {
                let found = near.first_after(&text(&all[a])).unwrap();
                assert!(found >= all[a] && near.distance(&text(&found)).is_some());
                met += 1;
            } else {
                skipped += 1;
            }
        }
        assert!(met > 100 && skipped > 100, "{met} met, {skipped} skipped");
    }
}
