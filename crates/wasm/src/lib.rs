//! The engine as the page calls it.
//!
//! The page writes a question into memory and reads an answer from it, both as text. A question
//! is a few lines; the answer is JSON, either `{"need":[[from,to],…]}`, bytes to fetch and give
//! before asking again, or `{"done":…}`.

mod json;

use std::cell::RefCell;

use json::{Fields, Json};
use repere::answer::{Shown, answer, terms};
use repere::article::Article;
use repere::index::Index;
use repere::passage::{Block, Run, blocks, excerpt};
use repere::query::Query;
use repere::reference::numbered;
use repere::root::SHARD;
use repere::store::{Read, all, requests};

thread_local! {
    static INDEX: RefCell<Option<Index>> = RefCell::default();
    static ANSWER: RefCell<String> = RefCell::default();
}

/// Room for `size` bytes, that the next call takes back.
#[unsafe(no_mangle)]
pub extern "C" fn room(size: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; size].into_boxed_slice()).cast()
}

/// # Safety
/// `at` comes from `room(size)` and is used once.
unsafe fn take(at: *mut u8, size: usize) -> Vec<u8> {
    unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(at, size)) }.into_vec()
}

/// # Safety
/// See `take`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn open(at: *mut u8, size: usize) {
    let root = unsafe { take(at, size) };
    INDEX.set(Some(Index::open(&root)));
}

/// Bytes of the data, `from` bytes from its start.
///
/// # Safety
/// See `take`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn give(from: u32, at: *mut u8, size: usize) {
    let bytes = unsafe { take(at, size) };
    INDEX.with_borrow_mut(|index| index.iter_mut().for_each(|index| index.give(from, &bytes)));
}

/// Ask a question. Returns the size of the answer, which starts at `answer_at`.
///
/// # Safety
/// See `take`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ask(at: *mut u8, size: usize) -> usize {
    let question = String::from_utf8(unsafe { take(at, size) }).unwrap_or_default();
    let text = INDEX.with_borrow(|index| index.as_ref().map_or_else(|| done(None::<bool>), |index| reply(index, &question))).text();
    ANSWER.with_borrow_mut(|a| {
        *a = text;
        a.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn answer_at() -> *const u8 {
    ANSWER.with_borrow(|a| a.as_ptr())
}

/// Index documents that the visitor brings, in place of what was open. They are separated by
/// 0x01, a title from its text by a line break. Only the second build of this crate has it: most
/// visits do without.
///
/// # Safety
/// See `take`.
#[cfg(feature = "bring")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bring(at: *mut u8, size: usize) {
    use repere::build::build;
    use repere::documents::passages;
    use repere::root::{Code, Root};
    use repere::score::Settings;

    let documents = String::from_utf8(unsafe { take(at, size) }).unwrap_or_default();
    let mut root = Root::default();
    let mut articles = Vec::new();
    for (title, text) in documents.split('\u{1}').filter_map(|d| d.split_once('\n')) {
        root.codes.push(Code { title: title.into(), first: articles.len() as u32, ..Code::default() });
        articles.extend(passages(text));
    }
    let files = build(&articles, root, &Settings::default());
    let mut index = Index::open(&files.root);
    index.give(0, &files.data);
    INDEX.set(Some(index));
}

fn reply(index: &Index, question: &str) -> Json {
    let (what, rest) = question.split_once('\n').unwrap_or((question, ""));
    let mut lines = rest.splitn(3, '\n');
    let mut number = || lines.next().and_then(|n| n.parse::<u32>().ok());
    let read = match what {
        "about" => Ok(about(index)),
        "search" => {
            let (count, code) = (number(), number());
            search(index, lines.next().unwrap_or(""), count.unwrap_or(10), code)
        }
        "article" => {
            let doc = number().unwrap_or(0).min(index.root.docs.saturating_sub(1));
            article(index, doc, lines.next().unwrap_or(""))
        }
        "find" => find(index, number().unwrap_or(0) as usize, lines.next().unwrap_or("")),
        "labels" => labels(index, rest),
        "outline" => outline(index, number().unwrap_or(0) as usize),
        _ => Ok(None::<bool>.into()),
    };
    match read {
        Ok(answer) => done(answer),
        Err(missing) => {
            let ranges = requests(missing).into_iter().map(|r| Json::list([r.start.into(), r.end.into()]));
            Json::object(|o| {
                o.set("need", Json::list(ranges));
            })
        }
    }
}

fn done(answer: impl Into<Json>) -> Json {
    Json::object(|o| {
        o.set("done", answer);
    })
}

fn about(index: &Index) -> Json {
    let root = &index.root;
    let codes = root.codes.iter().map(|code| {
        Json::object(|o| {
            o.set("title", &code.title).set("id", &code.id).set("first", code.first);
        })
    });
    Json::object(|o| {
        o.set("edition", &root.edition).set("day", &root.day).set("stock", &root.stock).set("last", &root.last);
        o.set("docs", root.docs).set("codes", Json::list(codes));
        // Where the articles end, and with them the dictionary, the lists and the occurrences.
        let ends = [root.words.first().map_or(0, |w| w.at), root.lists, root.places, root.codes.first().map_or(0, |c| c.outline.at)];
        o.set("areas", Json::list(ends.map(Json::from))).set("shard", SHARD as u32);
    })
}

fn search(index: &Index, typed: &str, count: u32, code: Option<u32>) -> Read<Json> {
    let within = code.filter(|&c| (c as usize) < index.root.codes.len()).map_or(0..index.root.docs, |c| index.root.docs_of(c as usize));
    let answer = answer(index, typed, count as usize, within)?;
    let hit = |shown: &Shown| {
        Json::object(|o| {
            heading(o, index, shown.doc, &shown.article);
            o.set("excerpt", runs(&excerpt(&shown.article.text, &answer.terms)));
        })
    };
    let words = answer.results.meanings.iter().map(|meaning| {
        let choices = meaning.choices.iter().map(|c| Json::list([(&c.form).into(), c.worth.into(), c.entry.holders.into()]));
        Json::object(|o| {
            o.set("typed", &meaning.typed).set("choices", Json::list(choices));
        })
    });
    // One letter for each window of articles: how much an article in it could score, from `a` for
    // nothing to `z` for the most, in capitals when it was read.
    let most = answer.results.windows.iter().map(|w| w.0).max().unwrap_or(0).max(1);
    let shade = |&(best, read): &(u32, bool)| {
        let shade = b'a' + (best * 25).div_ceil(most) as u8;
        (if read { shade.to_ascii_uppercase() } else { shade }) as char
    };
    let windows: String = answer.results.windows.iter().map(shade).collect();
    let query = Query::parse(typed);
    Ok(Json::object(|o| {
        o.set("empty", query.words.is_empty() && query.phrases.is_empty());
        o.set("named", answer.named as u32).set("first", Json::list(answer.first.iter().map(hit)));
        o.set("hits", Json::list(answer.shown.iter().map(hit))).set("words", Json::list(words));
        o.set("read", answer.results.read).set("held", answer.results.held).set("windows", windows.as_str());
    }))
}

fn heading(o: &mut Fields, index: &Index, doc: u32, article: &Article) {
    o.set("doc", doc).set("code", index.root.code_of(doc) as u32).set("num", &article.num).set("id", article.id);
    o.set("from", article.from.iso().as_str()).set("until", article.until.map(|d| d.iso()).as_deref());
    o.set("path", Json::list(article.path.iter().map(Json::from)));
}

/// Text, whether it is marked, and the article it cites.
fn runs(runs: &[Run]) -> Json {
    Json::list(runs.iter().map(|r| match r.to {
        Some(to) => Json::list([(&r.text).into(), (r.marked as u32).into(), to.into()]),
        None if r.marked => Json::list([(&r.text).into(), 1.into()]),
        None => (&r.text).into(),
    }))
}

fn article(index: &Index, doc: u32, typed: &str) -> Read<Json> {
    let root = &index.root;
    let code = root.docs_of(root.code_of(doc));
    let (terms, article) = match (terms(index, typed), index.article(doc)) {
        (Ok(terms), Ok(article)) => (terms, article),
        (terms, article) => return Err([terms.err(), article.err()].into_iter().flatten().flatten().collect()),
    };
    let blocks = blocks(&article, &terms).into_iter().map(|block| match block {
        Block::Paragraph(text) => runs(&text),
        Block::Row(cells) => Json::object(|o| {
            o.set("row", Json::list(cells.iter().map(|c| runs(c))));
        }),
    });
    Ok(Json::object(|o| {
        heading(o, index, doc, &article);
        o.set("text", Json::list(blocks)).set("note", &article.note);
        o.set("cited", Json::list(article.cited_by.iter().map(|&d| d.into())));
        o.set("before", (doc > code.start).then(|| doc - 1)).set("after", (doc + 1 < code.end).then_some(doc + 1));
    }))
}

/// An article by its number, for links that must outlive this edition.
fn find(index: &Index, code: usize, num: &str) -> Read<Json> {
    if code >= index.root.codes.len() {
        return Ok(None::<bool>.into());
    }
    let Some(doc) = numbered(index, code, num)? else { return Ok(None::<bool>.into()) };
    let article = index.glimpse(doc)?;
    Ok(Json::object(|o| heading(o, index, doc, &article)))
}

/// Numbers and places of a few articles, given as "12 57 1024".
fn labels(index: &Index, docs: &str) -> Read<Json> {
    let docs = docs.split(' ').filter_map(|d| d.parse().ok()).filter(|d| *d < index.root.docs);
    let labels = all(docs.map(|doc| {
        let article = index.glimpse(doc)?;
        Ok(Json::object(|o| heading(o, index, doc, &article)))
    }))?;
    Ok(Json::list(labels))
}

fn outline(index: &Index, code: usize) -> Read<Json> {
    if code >= index.root.codes.len() {
        return Ok(Json::list([]));
    }
    let headings = index.outline(code)?;
    Ok(Json::list(headings.iter().map(|h| Json::list([h.depth.into(), (&h.title).into(), h.first.into()]))))
}
