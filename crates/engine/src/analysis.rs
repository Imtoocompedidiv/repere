//! Every word of every article, as numbers.

use std::collections::{BTreeMap, HashMap};

use crate::article::Article;
use crate::parallel;
use crate::text::{self, fold, is_function_word};

/// Mark of a line break between two words: no phrase runs across it.
pub const BREAK: &str = "\n";

/// A searchable word of a text. `glue` is what stands between it and the one before: function
/// words without their accents, or a line break.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Word {
    pub form: u32,
    pub glue: u32,
}

/// The words of an article by field: number, nearest heading, headings above, text.
#[derive(Default)]
pub struct Fields {
    pub headings: [Vec<u32>; 3],
    pub text: Vec<Word>,
    /// Articles that cite this one.
    pub cited: u32,
}

#[derive(Default)]
pub struct Analysis {
    /// Forms sorted by their folded spelling, then by themselves: the order of the dictionary.
    pub forms: Vec<String>,
    pub glues: Vec<String>,
    pub articles: Vec<Fields>,
}

/// Numbers given to strings in order of appearance.
#[derive(Default)]
struct Interner(HashMap<String, u32>);

impl Interner {
    fn id(&mut self, key: &str) -> u32 {
        if let Some(&id) = self.0.get(key) {
            return id;
        }
        let id = self.0.len() as u32;
        self.0.insert(key.into(), id);
        id
    }

    fn list(self) -> Vec<String> {
        let mut list = vec![String::new(); self.0.len()];
        for (key, id) in self.0 {
            list[id as usize] = key;
        }
        list
    }
}

/// `shelf` gives the title of the code that an article belongs to.
pub fn analyse<'a>(articles: &'a [Article], shelf: impl Fn(usize) -> &'a str + Sync + Send) -> Analysis {
    let starts: Vec<usize> = (0..articles.len()).step_by(512).collect();
    let parts = parallel::map(&starts, |&start| {
        let (mut forms, mut glues) = (Interner::default(), Interner::default());
        let fields: Vec<Fields> = articles[start..articles.len().min(start + 512)]
            .iter()
            .enumerate()
            .map(|(i, article)| fields(article, shelf(start + i), &mut forms, &mut glues))
            .collect();
        (forms.list(), glues.list(), fields)
    });

    let mut order: BTreeMap<(String, String), u32> = BTreeMap::new();
    let mut glues = Interner::default();
    for (forms, _, _) in &parts {
        order.extend(forms.iter().map(|f| ((fold(f), f.clone()), 0)));
    }
    for (i, id) in order.values_mut().enumerate() {
        *id = i as u32;
    }
    let mut all = Vec::with_capacity(articles.len());
    for (forms, part_glues, mut fields) in parts {
        let form: Vec<u32> = forms.into_iter().map(|f| order[&(fold(&f), f)]).collect();
        let glue: Vec<u32> = part_glues.iter().map(|g| glues.id(g)).collect();
        for article in &mut fields {
            article.headings.iter_mut().flatten().for_each(|f| *f = form[*f as usize]);
            article.text.iter_mut().for_each(|w| *w = Word { form: form[w.form as usize], glue: glue[w.glue as usize] });
        }
        all.append(&mut fields);
    }
    Analysis { forms: order.into_keys().map(|(_, form)| form).collect(), glues: glues.list(), articles: all }
}

fn fields(article: &Article, shelf: &str, forms: &mut Interner, glues: &mut Interner) -> Fields {
    let mut read = Fields { cited: article.cited_by.len() as u32, ..Fields::default() };
    let (nearest, above) = article.path.split_last().map_or(("", &[][..]), |(last, above)| (last.as_str(), above));
    let mut heading = |field: usize, text: &str| {
        let words = text::tokens(text).into_iter().filter(|t| !is_function_word(&fold(&t.form)));
        read.headings[field].extend(words.map(|t| forms.id(&t.form)));
    };
    heading(0, &article.num);
    heading(1, nearest);
    heading(2, shelf);
    above.iter().for_each(|h| heading(2, h));

    let mut glue = String::new();
    let mut from = 0;
    for token in text::tokens(&article.text) {
        if article.text[from..token.start].contains('\n') {
            glue = BREAK.into();
        }
        from = token.end;
        let folded = fold(&token.form);
        if !is_function_word(&folded) {
            read.text.push(Word { form: forms.id(&token.form), glue: glues.id(&glue) });
            glue.clear();
        } else if glue != BREAK {
            if !glue.is_empty() {
                glue.push(' ');
            }
            glue.push_str(&folded);
        }
    }
    read
}
