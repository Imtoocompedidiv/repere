//! From articles to the bytes of an index.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use crate::analysis::{Analysis, analyse};
use crate::article::{self, Article, SLOT};
use crate::coder::Encoder;
use crate::invert::{Inverted, invert};
use crate::list::{self, GLUES, Written};
use crate::root::{self, Root};
use crate::score::Settings;
use crate::text::{fold, number_key, term};
use crate::words::{Completion, Entry, Form, GIVEN, Page, Span};
use crate::{outline, parallel};

/// The files of an index: what is loaded first, then what is read in places.
#[derive(Clone, Default)]
pub struct Files {
    pub root: Vec<u8>,
    pub data: Vec<u8>,
}

/// Forms on a page of the dictionary.
/// Articles packed by one thread at a time.
const CHUNK: usize = 128;
const FORMS: usize = 160;
/// Forms proposed for the word being typed, and the letters it takes to propose any.
pub const PROPOSED: usize = 4;
pub const PREFIX: usize = 3;

/// `root` says what the index is about: its day, sources, primer, and codes with their first
/// articles. The rest is filled in here.
pub fn build(articles: &[Article], mut root: Root, settings: &Settings) -> Files {
    let docs = articles.len() as u32;
    root.docs = docs;
    let shelf = |doc: usize| root.codes[root.code_of(doc as u32)].title.as_str();
    let mut analysis = analyse(articles, shelf);
    number_glues(&mut analysis, &mut root);
    let inverted = invert(&analysis, settings, term);
    analysis.articles = Vec::new();

    let mut bits = Encoder::default();
    let (_, model) = Root { primer: root.primer.clone(), ..Root::default() }.code(&mut bits);

    let mut data = Vec::new();
    let starts: Vec<usize> = (0..articles.len()).step_by(CHUNK).collect();
    let chunk = |&start: &usize| article::write(&articles[start..articles.len().min(start + CHUNK)], start as u32, &model);
    root.pages.clear();
    for page in parallel::map(&starts, chunk).into_iter().flatten() {
        data.extend(&page.bytes);
        data.resize(data.len().next_multiple_of(SLOT), 0);
        root.pages.push(root::Page { count: page.count, slots: page.bytes.len().div_ceil(SLOT) as u32, ..root::Page::default() });
    }

    let mut dictionary = Dictionary::new(articles, &analysis, &inverted);
    let written = parallel::map(&inverted.terms, |t| list::write(&t.postings, &t.places, docs));
    // The dictionary comes first but its pages say where the lists are, counted from its end.
    let (lists, places) = dictionary.place(&written);
    let pages = dictionary.pages();
    let packed = parallel::map(&pages, |(_, page)| {
        let mut bits = Encoder::default();
        page.code(&mut bits, &model);
        bits.finish()
    });
    root.words = pages.into_iter().zip(&packed).map(|((first, _), bytes)| root::Words { first, at: 0, size: bytes.len() as u32 }).collect();
    data.extend(packed.concat());
    root.lists = data.len() as u32;
    data.extend(lists);
    root.places = data.len() as u32;
    data.extend(places);

    for code in 0..root.codes.len() {
        let range = root.docs_of(code);
        let headings = outline::of(&articles[range.start as usize..range.end as usize], range.start);
        let mut bits = Encoder::default();
        outline::code(&mut bits, &headings, range.start, &model);
        let bytes = bits.finish();
        root.codes[code].outline = Span { at: data.len() as u32, head: 0, size: bytes.len() as u32 };
        data.extend(bytes);
    }

    root.edition = format!("{:08x}", root::hash(0, &data));
    let mut bits = Encoder::default();
    root.code(&mut bits);
    Files { root: bits.finish(), data }
}

/// Number the glues by frequency. The rare ones become hashes, with a salt that keeps them apart.
fn number_glues(analysis: &mut Analysis, root: &mut Root) {
    let mut uses = vec![0u64; analysis.glues.len()];
    analysis.articles.iter().flat_map(|a| &a.text).for_each(|w| uses[w.glue as usize] += 1);
    let mut order: Vec<usize> = (0..uses.len()).collect();
    order.sort_by_key(|&g| (Reverse(uses[g]), &analysis.glues[g]));
    root.glues = order.iter().take(GLUES as usize).map(|&g| analysis.glues[g].clone()).collect();
    let ids = loop {
        let ids: Vec<u32> = analysis.glues.iter().map(|g| root.glue(g)).collect();
        if ids.iter().collect::<BTreeSet<_>>().len() == ids.len() {
            break ids;
        }
        root.salt += 1;
    };
    analysis.articles.iter_mut().flat_map(|a| &mut a.text).for_each(|w| w.glue = ids[w.glue as usize]);
}

/// Everything the pages of the dictionary hold, before it is cut into pages.
struct Dictionary<'a> {
    inverted: &'a Inverted,
    /// Folded spelling, form, number of the form when a text holds it.
    forms: Vec<(String, String, Option<usize>)>,
    entries: HashMap<String, Arc<Entry>>,
}

impl<'a> Dictionary<'a> {
    fn new(articles: &[Article], analysis: &Analysis, inverted: &'a Inverted) -> Self {
        let mut named: BTreeMap<String, Vec<u32>> = BTreeMap::new();
        for (doc, article) in (0..).zip(articles) {
            if let Some(key) = number_key(&article.num) {
                named.entry(key).or_default().push(doc);
            }
        }
        let known: BTreeSet<&str> = analysis.forms.iter().map(|f| f.as_str()).collect();
        let mut forms: Vec<_> = analysis.forms.iter().enumerate().map(|(i, f)| (fold(f), f.clone(), Some(i))).collect();
        // "235 ter ZD" is the number of an article and no word of any text.
        forms.extend(named.keys().filter(|k| !known.contains(k.as_str())).map(|k| (fold(k), k.clone(), None)));
        forms.sort();
        let mut entries: HashMap<String, Arc<Entry>> = HashMap::with_capacity(inverted.terms.len());
        for term in &inverted.terms {
            let holders = term.postings.len() as u32;
            let given = if holders <= GIVEN { term.postings.clone() } else { Vec::new() };
            entries.insert(term.key.clone(), Arc::new(Entry { holders, given, ..Entry::default() }));
        }
        for (key, docs) in named {
            Arc::make_mut(entries.entry(key).or_default()).named = docs;
        }
        Dictionary { inverted, forms, entries }
    }

    /// Lay out the lists in the order in which the dictionary mentions them.
    fn place(&mut self, written: &[(Written, Written)]) -> (Vec<u8>, Vec<u8>) {
        let (mut lists, mut places) = (Vec::new(), Vec::new());
        let mut placed = vec![false; written.len()];
        for form in self.forms.iter().filter_map(|f| f.2) {
            let term = self.inverted.term_of[form] as usize;
            if std::mem::replace(&mut placed[term], true) {
                continue;
            }
            let entry = Arc::make_mut(self.entries.get_mut(&self.inverted.terms[term].key).expect("every term has an entry"));
            let add = |area: &mut Vec<u8>, part: &Written| {
                let span = Span { at: area.len() as u32, head: part.head, size: part.bytes.len() as u32 };
                area.extend(&part.bytes);
                span
            };
            if entry.holders > GIVEN {
                entry.list = add(&mut lists, &written[term].0);
            }
            entry.places = add(&mut places, &written[term].1);
        }
        (lists, places)
    }

    /// The pages, each with the key that opens it.
    fn pages(&self) -> Vec<(String, Page)> {
        let mut cuts = vec![0];
        while let Some(&start) = cuts.last()
            && start < self.forms.len()
        {
            let mut end = self.forms.len().min(start + FORMS);
            // Forms that differ only by their accents stay together.
            while end < self.forms.len() && self.forms[end].0 == self.forms[end - 1].0 {
                end += 1;
            }
            cuts.push(end);
        }
        let opening = |start: usize| match start.checked_sub(1) {
            None => String::new(),
            Some(before) => shortest_after(&self.forms[before].0, &self.forms[start].0),
        };
        let mut pages: Vec<(String, Page)> = Vec::new();
        for cut in cuts.windows(2) {
            let mut page = Page::default();
            for (_, form, number) in &self.forms[cut[0]..cut[1]] {
                let (rank, uses) = number.map_or((0, 0), |f| (self.inverted.rank_of[f], self.inverted.uses[f]));
                page.forms.push(Form { form: form.clone(), rank, uses });
                let key = term(form);
                // A number can be spelt by an article alone; its key is then the number itself.
                let entry = self.entries.get(&key).cloned().unwrap_or_default();
                page.entries.insert(key, entry);
            }
            let first = opening(cut[0]);
            if cut[1] < self.forms.len() {
                page.completions = self.completions(&first, &opening(cut[1]));
            }
            pages.push((first, page));
        }
        for (key, entry) in &self.entries {
            let at = pages.partition_point(|(first, _)| first <= key).saturating_sub(1);
            pages[at].1.entries.entry(key.clone()).or_insert_with(|| entry.clone());
        }
        pages
    }

    /// For each prefix that sorts on this page while forms on the next ones start with it.
    fn completions(&self, first: &str, next: &str) -> Vec<Completion> {
        let prefixes = (PREFIX..next.len()).filter_map(|n| next.get(..n)).filter(|p| *p >= first);
        prefixes
            .filter(|p| p.bytes().all(|b| b.is_ascii_lowercase()))
            .map(|prefix| {
                let start = self.forms.partition_point(|f| f.0.as_str() < prefix);
                let forms = self.forms[start..].iter().take_while(|f| f.0.starts_with(prefix));
                let forms = forms.map(|(_, form, number)| (form.as_str(), number.map_or(0, |f| self.inverted.uses[f])));
                Completion { letters: prefix.len() as u32, forms: most_used(forms) }
            })
            .collect()
    }
}

/// The forms to propose, from those that start with what was typed.
pub fn most_used<'a>(forms: impl Iterator<Item = (&'a str, u32)>) -> Vec<String> {
    let mut forms: Vec<_> = forms.enumerate().map(|(i, (form, uses))| (Reverse(uses), i, form)).collect();
    forms.sort_unstable();
    forms.into_iter().take(PROPOSED).map(|f| f.2.into()).collect()
}

/// The shortest beginning of `word` that sorts after `before`.
fn shortest_after(before: &str, word: &str) -> String {
    let ends = word.char_indices().map(|(i, c)| i + c.len_utf8());
    ends.map(|end| &word[..end]).find(|s| *s > before).unwrap_or(word).into()
}
