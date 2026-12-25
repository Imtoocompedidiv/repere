//! The headings of a code, in order: its table of contents.

use crate::article::Article;
use crate::coder::{Bits, Number};
use crate::model::Model;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heading {
    pub depth: u32,
    pub title: String,
    /// The first article under it.
    pub first: u32,
}

/// The outline of consecutive articles, the first of which is number `first`.
pub fn of(articles: &[Article], first: u32) -> Vec<Heading> {
    let mut outline = Vec::new();
    let mut open: &[String] = &[];
    for (doc, article) in (first..).zip(articles) {
        let shared = article.path.iter().zip(open).take_while(|(a, b)| a == b).count();
        for (depth, title) in article.path.iter().enumerate().skip(shared) {
            outline.push(Heading { depth: depth as u32, title: title.clone(), first: doc });
        }
        open = &article.path;
    }
    outline
}

pub fn code(bits: &mut impl Bits, outline: &[Heading], first: u32, model: &Model) -> Vec<Heading> {
    let mut model = model.clone();
    let (mut count, mut depth, mut step) = (Number::default(), Number::default(), Number::default());
    let mut read: Vec<Heading> = Vec::new();
    let mut doc = first;
    for i in 0..count.code(bits, outline.len() as u32) as usize {
        let heading = outline.get(i).cloned().unwrap_or_default();
        doc += step.code(bits, heading.first.wrapping_sub(doc));
        read.push(Heading { depth: depth.code(bits, heading.depth), title: model.line(bits, &heading.title), first: doc });
    }
    read
}
