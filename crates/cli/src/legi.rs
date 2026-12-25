//! The XML of LEGI, reduced to what the search engine needs.

use std::error::Error;

use roxmltree::{Document, Node};
use serde::{Deserialize, Serialize};

/// A child of a code or of a section, with the period during which it stands there.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Child {
    pub id: String,
    pub from: String,
    pub to: String,
    /// Heading of a section, number of an article.
    pub label: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Code {
    pub id: String,
    pub title: String,
    pub from: String,
    pub to: String,
    pub children: Vec<Child>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Section {
    pub id: String,
    pub children: Vec<Child>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Article {
    pub id: String,
    pub code: String,
    pub num: String,
    pub from: String,
    pub to: String,
    pub html: String,
    pub note: String,
    /// Articles of codes that this one cites, as the DILA recorded them: (code, number).
    pub cites: Vec<(String, String)>,
}

pub enum Record {
    Article(Article),
    Section(Section),
    /// `texte/version`: title and dates of a code.
    CodeHeader(Code),
    /// `texte/struct`: its first level.
    CodeOutline(Code),
}

pub fn parse(xml: &str) -> Result<Option<Record>, Box<dyn Error>> {
    let doc = Document::parse(xml)?;
    let root = doc.root_element();
    Ok(match root.tag_name().name() {
        "ARTICLE" => Some(Record::Article(article(root, xml))),
        "SECTION_TA" => Some(Record::Section(Section {
            id: text(root, "ID"),
            children: descendant(root, "STRUCTURE_TA").map(children).unwrap_or_default(),
        })),
        "TEXTE_VERSION" => Some(Record::CodeHeader(Code {
            id: text(root, "ID"),
            title: text(root, "TITREFULL"),
            from: text(root, "DATE_DEBUT"),
            to: text(root, "DATE_FIN"),
            children: Vec::new(),
        })),
        "TEXTELR" => Some(Record::CodeOutline(Code {
            id: text(root, "ID"),
            children: descendant(root, "STRUCT").map(children).unwrap_or_default(),
            ..Code::default()
        })),
        _ => None,
    })
}

fn article(root: Node, xml: &str) -> Article {
    let cites = root
        .descendants()
        .filter(|n| n.has_tag_name("LIEN"))
        .filter(|n| n.attribute("naturetexte") == Some("CODE"))
        .filter(|n| n.attribute("sens") == Some("source") && n.attribute("typelien") == Some("CITATION"))
        .map(|n| (attribute(n, "cidtexte"), attribute(n, "num")))
        .collect();
    Article {
        id: text(root, "ID"),
        code: descendant(root, "TEXTE").map(|n| attribute(n, "cid")).unwrap_or_default(),
        num: text(root, "NUM"),
        from: text(root, "DATE_DEBUT"),
        to: text(root, "DATE_FIN"),
        html: content(root, "BLOC_TEXTUEL", xml),
        note: content(root, "NOTA", xml),
        cites,
    }
}

fn children(list: Node) -> Vec<Child> {
    list.children()
        .filter(|n| n.has_tag_name("LIEN_SECTION_TA") || n.has_tag_name("LIEN_ART"))
        .map(|n| Child {
            id: attribute(n, "id"),
            from: attribute(n, "debut"),
            to: attribute(n, "fin"),
            label: match n.attribute("num") {
                Some(num) => num.into(),
                None => all_text(n),
            },
        })
        .collect()
}

fn descendant<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.descendants().find(|n| n.has_tag_name(name))
}

fn attribute(node: Node, name: &str) -> String {
    node.attribute(name).unwrap_or_default().into()
}

fn text(root: Node, name: &str) -> String {
    descendant(root, name).map(all_text).unwrap_or_default()
}

fn all_text(node: Node) -> String {
    let joined: String = node.descendants().filter_map(|n| n.is_text().then(|| n.text()).flatten()).collect();
    joined.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The markup inside `<parent><CONTENU>`, as it was written.
fn content(root: Node, parent: &str, xml: &str) -> String {
    let Some(node) = descendant(root, parent).and_then(|n| descendant(n, "CONTENU")) else {
        return String::new();
    };
    match (node.first_child(), node.last_child()) {
        (Some(first), Some(last)) => xml[first.range().start..last.range().end].trim().into(),
        _ => String::new(),
    }
}
