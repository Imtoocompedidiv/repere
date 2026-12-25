//! Just enough JSON to answer the page.

use std::fmt::Write;

#[derive(Default)]
pub struct Json(String);

impl Json {
    pub fn object(fields: impl FnOnce(&mut Fields)) -> Json {
        let mut object = Fields { text: "{".into() };
        fields(&mut object);
        object.text.push('}');
        Json(object.text)
    }

    pub fn list(items: impl IntoIterator<Item = Json>) -> Json {
        let mut text = String::from("[");
        for item in items {
            if text.len() > 1 {
                text.push(',');
            }
            text.push_str(&item.0);
        }
        text.push(']');
        Json(text)
    }

    pub fn text(self) -> String {
        self.0
    }
}

pub struct Fields {
    text: String,
}

impl Fields {
    pub fn set(&mut self, name: &str, value: impl Into<Json>) -> &mut Self {
        if self.text.len() > 1 {
            self.text.push(',');
        }
        let _ = write!(self.text, "\"{name}\":{}", value.into().0);
        self
    }
}

impl From<&str> for Json {
    fn from(value: &str) -> Json {
        let mut text = String::with_capacity(value.len() + 2);
        text.push('"');
        for c in value.chars() {
            match c {
                '"' => text.push_str("\\\""),
                '\\' => text.push_str("\\\\"),
                '\n' => text.push_str("\\n"),
                c if c < ' ' => {
                    let _ = write!(text, "\\u{:04x}", c as u32);
                }
                c => text.push(c),
            }
        }
        text.push('"');
        Json(text)
    }
}

impl From<&String> for Json {
    fn from(value: &String) -> Json {
        value.as_str().into()
    }
}

impl From<u32> for Json {
    fn from(value: u32) -> Json {
        Json(value.to_string())
    }
}

impl From<bool> for Json {
    fn from(value: bool) -> Json {
        Json(value.to_string())
    }
}

impl<T: Into<Json>> From<Option<T>> for Json {
    fn from(value: Option<T>) -> Json {
        value.map_or(Json("null".into()), Into::into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_what_must_be() {
        let json = Json::object(|o| {
            o.set("a", "dit « \"non\" »\n\\\u{1}").set("b", Json::list([1.into(), None::<u32>.into(), true.into()]));
        });
        assert_eq!(json.text(), r#"{"a":"dit « \"non\" »\n\\\u0001","b":[1,null,true]}"#);
    }
}
