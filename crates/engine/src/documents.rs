//! Documents that the visitor brings, cut into passages that are searched like articles.

use crate::article::Article;

/// A passage closes once it is this long, at the end of a paragraph.
const LONG: usize = 900;

/// `text` is plain text or Markdown. Headings, when there are some, make the path.
pub fn passages(text: &str) -> Vec<Article> {
    let mut passages: Vec<Article> = Vec::new();
    let mut path: Vec<(usize, String)> = Vec::new();
    let mut open = String::new();
    let mut close = |open: &mut String, path: &[(usize, String)]| {
        if !open.trim().is_empty() {
            let path = path.iter().map(|p| p.1.clone()).collect();
            let num = (passages.len() + 1).to_string();
            passages.push(Article { num, path, text: open.trim().into(), ..Article::default() });
        }
        open.clear();
    };
    for paragraph in paragraphs(text) {
        let level = paragraph.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&level) && paragraph[level..].starts_with(' ') {
            close(&mut open, &path);
            path.retain(|(above, _)| *above < level);
            path.push((level, paragraph[level..].trim().trim_end_matches('#').trim_end().into()));
            continue;
        }
        if !open.is_empty() {
            open.push('\n');
        }
        open.push_str(&paragraph);
        if open.len() >= LONG {
            close(&mut open, &path);
        }
    }
    close(&mut open, &path);
    passages
}

/// Lines that belong together, joined. A heading or an item of a list stands alone.
fn paragraphs(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut joined = false;
    for line in text.lines() {
        // Neither the separators of the index nor stray control characters get in.
        let line: String = line.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        let line = line.trim();
        let alone = line.starts_with('#') || line.starts_with("- ") || line.starts_with("* ") || line.starts_with('>');
        match found.last_mut() {
            Some(last) if joined && !alone && !line.is_empty() => {
                last.push(' ');
                last.push_str(line);
            }
            _ if !line.is_empty() => found.push(line.into()),
            _ => {}
        }
        joined = !line.is_empty() && !line.starts_with('#');
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_headings_and_paragraphs() {
        let text = "Avant-propos sur\ndeux lignes.\n\n# Faits\nLe salarié\0 est absent.\n\n## Suite\n- un\n- deux\n# Droit\n\n";
        let shown: Vec<_> = passages(text).into_iter().map(|p| (p.num, p.path.join(" > "), p.text)).collect();
        let expected = [
            ("1", "", "Avant-propos sur deux lignes."),
            ("2", "Faits", "Le salarié  est absent."),
            ("3", "Faits > Suite", "- un\n- deux"),
        ];
        assert_eq!(shown, expected.map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string())));
    }

    #[test]
    fn cuts_long_texts() {
        let text = format!("{}\n\n", "mot ".repeat(100)).repeat(10);
        let passages = passages(&text);
        assert!(passages.len() > 2 && passages.iter().all(|p| p.text.len() < LONG + 400));
    }
}
