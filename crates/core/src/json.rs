//! Just enough JSON to read what a weather service answers.

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn parse(src: &str) -> Option<Self> {
        let mut p = Parser { s: src.as_bytes(), at: 0 };
        let v = p.value(0)?;
        p.blank();
        (p.at == p.s.len()).then_some(v)
    }

    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Self::Object(o) => o.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn at(&self, i: usize) -> Option<&Json> {
        match self {
            Self::List(l) => l.get(i),
            _ => None,
        }
    }

    pub fn number(&self) -> Option<f64> {
        if let Self::Number(n) = self { Some(*n) } else { None }
    }

    pub fn text(&self) -> Option<&str> {
        if let Self::Text(s) = self { Some(s) } else { None }
    }
}

struct Parser<'a> {
    s: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn blank(&mut self) {
        while self.s.get(self.at).is_some_and(|c| c.is_ascii_whitespace()) {
            self.at += 1;
        }
    }

    fn eat(&mut self, word: &str) -> Option<()> {
        self.s[self.at..].starts_with(word.as_bytes()).then(|| self.at += word.len())
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        // Nobody we listen to nests this much; a hostile answer must not exhaust the stack.
        if depth > 32 {
            return None;
        }
        self.blank();
        match self.s.get(self.at)? {
            b'{' => {
                let mut o = Vec::new();
                self.list(b'}', |p| {
                    p.blank();
                    let k = p.string()?;
                    p.blank();
                    p.eat(":")?;
                    o.push((k, p.value(depth + 1)?));
                    Some(())
                })?;
                Some(Json::Object(o))
            }
            b'[' => {
                let mut l = Vec::new();
                self.list(b']', |p| {
                    l.push(p.value(depth + 1)?);
                    Some(())
                })?;
                Some(Json::List(l))
            }
            b'"' => self.string().map(Json::Text),
            b't' => self.eat("true").map(|_| Json::Bool(true)),
            b'f' => self.eat("false").map(|_| Json::Bool(false)),
            b'n' => self.eat("null").map(|_| Json::Null),
            _ => {
                let from = self.at;
                while self.s.get(self.at).is_some_and(|c| matches!(c, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')) {
                    self.at += 1;
                }
                std::str::from_utf8(&self.s[from..self.at]).ok()?.parse().ok().map(Json::Number)
            }
        }
    }

    /// Between brackets, separated by commas.
    fn list(&mut self, end: u8, mut each: impl FnMut(&mut Self) -> Option<()>) -> Option<()> {
        self.at += 1;
        self.blank();
        if *self.s.get(self.at)? == end {
            self.at += 1;
            return Some(());
        }
        loop {
            each(self)?;
            self.blank();
            let c = *self.s.get(self.at)?;
            self.at += 1;
            match c {
                b',' => {}
                c if c == end => return Some(()),
                _ => return None,
            }
        }
    }

    fn string(&mut self) -> Option<String> {
        self.eat("\"")?;
        let mut out = Vec::new();
        loop {
            let c = *self.s.get(self.at)?;
            self.at += 1;
            match c {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let c = *self.s.get(self.at)?;
                    self.at += 1;
                    let c = match c {
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'u' => {
                            let a = self.hex()?;
                            if (0xd800..0xdc00).contains(&a) {
                                self.eat("\\u")?;
                                let b = self.hex()?.checked_sub(0xdc00)?;
                                char::from_u32(0x10000 + ((a - 0xd800) << 10) + b)?
                            } else {
                                char::from_u32(a)?
                            }
                        }
                        c => c as char,
                    };
                    out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                }
                c => out.push(c),
            }
        }
    }

    fn hex(&mut self) -> Option<u32> {
        let s = std::str::from_utf8(self.s.get(self.at..self.at + 4)?).ok()?;
        self.at += 4;
        u32::from_str_radix(s, 16).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_answer() {
        let j = Json::parse(r#" {"now": {"t": -3.5e0, "day": true}, "name": "Saint-\u00c9tienne \ud83c\udf27", "l": [1, [], {}, null]} "#)
            .unwrap();
        assert_eq!(j.get("now").and_then(|n| n.get("t")).and_then(Json::number), Some(-3.5));
        assert_eq!(j.get("name").and_then(Json::text), Some("Saint-Étienne 🌧"));
        assert_eq!(j.get("l").and_then(|l| l.at(3)), Some(&Json::Null));
        assert!(j.get("l").and_then(|l| l.at(4)).is_none());
    }

    #[test]
    fn nonsense_is_refused_and_not_a_crash() {
        for s in ["", "{", "[1,", "{\"a\"}", "\"\\u12", "tru", "[1] 2", "{\"a\":1,}", "\"\\ud800\\u0000\""] {
            assert!(Json::parse(s).is_none(), "{s}");
        }
        assert!(Json::parse(&"[".repeat(100_000)).is_none());
    }
}
