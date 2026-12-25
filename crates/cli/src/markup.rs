//! From the HTML of LEGI to the plain text that is indexed, stored and shown.
//!
//! One paragraph a line. A line that starts with a tab is a row of a table, with a tab before
//! each cell and U+2028 between the lines of a cell. The dump has no pictures: where one belongs,
//! mostly a formula, its text says so.

use std::error::Error;

use roxmltree::{Document, Node};

pub fn plain(html: &str) -> Result<String, Box<dyn Error>> {
    let wrapped = format!("<x>{html}</x>");
    let mut out = Writer::default();
    out.children(Document::parse(&wrapped)?.root_element());
    out.end_line();
    Ok(out.text.trim_end().into())
}

#[derive(Default)]
struct Writer {
    text: String,
    space: bool,
}

impl Writer {
    fn children(&mut self, node: Node) {
        for child in node.children() {
            self.node(child);
        }
    }

    fn node(&mut self, node: Node) {
        if node.is_text() {
            return self.words(node.text().unwrap_or_default());
        }
        match node.tag_name().name().to_ascii_lowercase().as_str() {
            "" => {}
            "table" => self.table(node),
            "sup" => self.raised(node, "0123456789+-n", "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻ⁿ"),
            "sub" => self.raised(node, "0123456789+-", "₀₁₂₃₄₅₆₇₈₉₊₋"),
            "br" => self.end_line(),
            "a" | "b" | "strong" | "em" | "i" | "u" | "font" | "span" => self.children(node),
            _ => {
                self.end_line();
                self.children(node);
                self.end_line();
            }
        }
    }

    fn words(&mut self, text: &str) {
        for c in text.chars() {
            if c.is_whitespace() || c == '\u{ad}' || c == '\u{200b}' {
                self.space |= c.is_whitespace();
            } else {
                if self.space && !self.text.is_empty() && !self.text.ends_with(['\n', '\t']) {
                    self.text.push(' ');
                }
                self.space = false;
                self.text.push(c);
            }
        }
    }

    fn end_line(&mut self) {
        self.space = false;
        if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.text.push('\n');
        }
    }

    /// "m<sup>2</sup>" becomes "m²"; "1<sup>er</sup>" has no such letters and becomes "1er".
    fn raised(&mut self, node: Node, from: &str, to: &str) {
        let inner: String = node.descendants().filter_map(|n| n.is_text().then(|| n.text()).flatten()).collect();
        let raised: Option<String> =
            inner.trim().chars().map(|c| from.chars().position(|f| f == c).and_then(|i| to.chars().nth(i))).collect();
        self.words(&raised.unwrap_or(inner));
    }

    fn table(&mut self, table: Node) {
        let rows = rows(table);
        self.end_line();
        for row in rows.iter().filter(|row| row.iter().any(|cell| !cell.is_empty())) {
            for cell in row {
                if row.len() > 1 {
                    self.text.push('\t');
                }
                self.text.push_str(cell);
            }
            self.end_line();
        }
    }
}

/// The cells of a table, with an empty one wherever a wide or tall cell extends.
fn rows(table: Node) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    // For each column, how many of the next rows a cell above still covers.
    let mut covered: Vec<usize> = Vec::new();
    for tr in table.descendants().filter(|n| n.has_tag_name("tr")) {
        let mut row = Vec::new();
        let skip = |row: &mut Vec<String>, covered: &mut Vec<usize>| {
            while covered.get(row.len()).is_some_and(|&n| n > 0) {
                covered[row.len()] -= 1;
                row.push(String::new());
            }
        };
        for cell in tr.children().filter(|n| n.has_tag_name("td") || n.has_tag_name("th")) {
            skip(&mut row, &mut covered);
            let span = |name| cell.attribute(name).and_then(|v| v.trim().parse().ok()).unwrap_or(1).clamp(1, 60);
            let mut inner = Writer::default();
            inner.children(cell);
            let lines = inner.text.lines().map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "));
            let mut text = lines.filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\u{2028}");
            for _ in 0..span("colspan") {
                covered.resize(covered.len().max(row.len() + 1), 0);
                covered[row.len()] = span("rowspan") - 1;
                row.push(std::mem::take(&mut text));
            }
        }
        skip(&mut row, &mut covered);
        rows.push(row);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn keeps_paragraphs() {
        let html = "<br/>   Les époux s'obligent\u{a0}: <br/>\n<p>1<sup>er</sup> du m<sup>2</sup>, a<b>rt</b>. 2</p><br/>";
        assert_eq!(plain(html).unwrap(), "Les époux s'obligent :\n1er du m², art. 2");
        assert_eq!(plain("A &amp; B").unwrap(), "A & B");
        assert_eq!(plain("").unwrap(), "");
    }

    #[test]
    fn lines_up_tables() {
        let html = "<p>Avant</p><table><tr><td rowspan=\"2\">a</td><td colspan=\"2\">b<br/>c</td></tr>\
            <tr><td>d</td><td>e</td></tr><tr><td/><td/><td/></tr></table>Après";
        assert_eq!(plain(html).unwrap(), "Avant\n\ta\tb\u{2028}c\t\n\t\td\te\nAprès");
        assert_eq!(plain("<table><tr><td>seule</td></tr></table>").unwrap(), "seule");
    }
}
