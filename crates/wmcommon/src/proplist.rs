//! GNUstep/OpenStep property lists, the format of every Window Maker config file.
use std::fmt::Write;

#[derive(Debug, Clone, PartialEq)]
pub enum Pl {
    Str(String),
    Arr(Vec<Pl>),
    Dict(Vec<(String, Pl)>),
}

impl Pl {
    pub fn s(v: impl Into<String>) -> Pl {
        Pl::Str(v.into())
    }
    pub fn str(&self) -> Option<&str> {
        match self {
            Pl::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn arr(&self) -> Option<&[Pl]> {
        match self {
            Pl::Arr(a) => Some(a),
            _ => None,
        }
    }
    pub fn get(&self, key: &str) -> Option<&Pl> {
        match self {
            Pl::Dict(d) => d.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn set(&mut self, key: &str, val: Pl) {
        if let Pl::Dict(d) = self {
            match d.iter_mut().find(|(k, _)| k == key) {
                Some(e) => e.1 = val,
                None => d.push((key.to_string(), val)),
            }
        }
    }
    /// Copies every key of `other` over this dictionary.
    pub fn merge(&mut self, other: &Pl) {
        if let Pl::Dict(d) = other {
            for (k, v) in d {
                self.set(k, v.clone());
            }
        }
    }

    pub fn parse(src: &str) -> Result<Pl, String> {
        let mut p = Parser { s: src.as_bytes(), i: 0, depth: 0 };
        let v = p.value()?;
        p.ws();
        if p.i < p.s.len() {
            return Err(p.err("unexpected text after the end"));
        }
        Ok(v)
    }

    pub fn write(&self) -> String {
        let mut o = String::new();
        self.emit(&mut o, 0);
        o.push('\n');
        o
    }

    fn emit(&self, o: &mut String, ind: usize) {
        match self {
            Pl::Str(s) => quote(o, s),
            Pl::Arr(a) if a.iter().all(|e| matches!(e, Pl::Str(_))) => {
                o.push('(');
                for (i, e) in a.iter().enumerate() {
                    if i > 0 {
                        o.push_str(", ");
                    }
                    e.emit(o, ind);
                }
                o.push(')');
            }
            Pl::Arr(a) => {
                o.push_str("(\n");
                for (i, e) in a.iter().enumerate() {
                    let _ = write!(o, "{:1$}", "", ind + 2);
                    e.emit(o, ind + 2);
                    o.push_str(if i + 1 < a.len() { ",\n" } else { "\n" });
                }
                let _ = write!(o, "{:1$})", "", ind);
            }
            Pl::Dict(d) => {
                o.push_str("{\n");
                for (k, v) in d {
                    let _ = write!(o, "{:1$}", "", ind + 2);
                    quote(o, k);
                    o.push_str(" = ");
                    v.emit(o, ind + 2);
                    o.push_str(";\n");
                }
                let _ = write!(o, "{:1$}}}", "", ind);
            }
        }
    }
}

fn bare(c: u8) -> bool {
    c.is_ascii_alphanumeric() || b"_.$/-+#".contains(&c)
}

fn quote(o: &mut String, s: &str) {
    if !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'.') {
        o.push_str(s);
        return;
    }
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c => o.push(c),
        }
    }
    o.push('"');
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    depth: usize,
}

impl Parser<'_> {
    fn err(&self, m: &str) -> String {
        let line = 1 + self.s[..self.i.min(self.s.len())].iter().filter(|c| **c == b'\n').count();
        format!("line {line}: {m}")
    }
    fn ws(&mut self) {
        loop {
            while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
                self.i += 1;
            }
            let rest = &self.s[self.i..];
            if rest.starts_with(b"//") {
                while self.i < self.s.len() && self.s[self.i] != b'\n' {
                    self.i += 1;
                }
            } else if rest.starts_with(b"/*") {
                let end = rest.windows(2).skip(2).position(|w| w == b"*/");
                self.i = end.map_or(self.s.len(), |e| self.i + e + 4);
            } else {
                return;
            }
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.ws();
        self.s.get(self.i).copied()
    }
    fn value(&mut self) -> Result<Pl, String> {
        self.depth += 1;
        if self.depth > 64 {
            return Err(self.err("nested too deeply"));
        }
        let r = match self.peek() {
            Some(b'(') => {
                self.i += 1;
                let mut a = vec![];
                loop {
                    match self.peek() {
                        Some(b')') => break,
                        None => return Err(self.err("missing ')'")),
                        _ => a.push(self.value()?),
                    }
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b')') => break,
                        _ => return Err(self.err("expected ',' or ')'")),
                    }
                }
                self.i += 1;
                Pl::Arr(a)
            }
            Some(b'{') => {
                self.i += 1;
                let mut d = vec![];
                loop {
                    match self.peek() {
                        Some(b'}') => break,
                        None => return Err(self.err("missing '}'")),
                        _ => {}
                    }
                    let k = self.string()?;
                    if self.peek() != Some(b'=') {
                        return Err(self.err("expected '='"));
                    }
                    self.i += 1;
                    let v = self.value()?;
                    match self.peek() {
                        Some(b';') => self.i += 1,
                        Some(b'}') => {}
                        _ => return Err(self.err("expected ';'")),
                    }
                    d.push((k, v));
                }
                self.i += 1;
                Pl::Dict(d)
            }
            Some(_) => Pl::Str(self.string()?),
            None => return Err(self.err("unexpected end")),
        };
        self.depth -= 1;
        Ok(r)
    }
    fn string(&mut self) -> Result<String, String> {
        if self.peek() == Some(b'"') {
            self.i += 1;
            let mut o = vec![];
            loop {
                let c = *self.s.get(self.i).ok_or_else(|| self.err("unterminated string"))?;
                self.i += 1;
                match c {
                    b'"' => break,
                    b'\\' => {
                        let e = *self.s.get(self.i).ok_or_else(|| self.err("unterminated string"))?;
                        self.i += 1;
                        o.push(match e {
                            b'n' => b'\n',
                            b't' => b'\t',
                            b'r' => b'\r',
                            e => e,
                        });
                    }
                    c => o.push(c),
                }
            }
            return Ok(String::from_utf8_lossy(&o).into_owned());
        }
        let st = self.i;
        while self.i < self.s.len() && bare(self.s[self.i]) {
            self.i += 1;
        }
        if st == self.i {
            return Err(self.err("unexpected character"));
        }
        Ok(String::from_utf8_lossy(&self.s[st..self.i]).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_comments() {
        let p = Pl::parse("{ A = (solid, \"rgb:a/b/c\"); /* x */ B = { C = \"q\\\"s\"; }; // y\n }").unwrap();
        assert_eq!(p.get("A").unwrap().arr().unwrap()[1].str(), Some("rgb:a/b/c"));
        assert_eq!(p.get("B").unwrap().get("C").unwrap().str(), Some("q\"s"));
        assert_eq!(Pl::parse(&p.write()).unwrap(), p);
    }

    #[test]
    fn broken_input_is_an_error() {
        for s in ["", "(", "{A}", "{A=", "\"x", "(a b)", "a b"] {
            assert!(Pl::parse(s).is_err(), "{s}");
        }
        assert!(Pl::parse(&"(".repeat(10000)).is_err());
    }

    #[test]
    fn shipped_files_parse() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");
        Pl::parse(&std::fs::read_to_string(format!("{root}/WindowMaker.default")).unwrap()).unwrap();
        for d in ["Styles", "Themes"] {
            for f in std::fs::read_dir(format!("{root}/{d}")).unwrap() {
                let f = f.unwrap().path();
                let pl = Pl::parse(&std::fs::read_to_string(&f).unwrap()).unwrap_or_else(|e| panic!("{f:?}: {e}"));
                for k in ["FTitleBack", "UTitleBack", "MenuTextBack", "IconBack", "ResizebarBack"] {
                    if let Some(t) = pl.get(k) {
                        assert!(crate::texture::Texture::parse(t).is_some(), "{f:?} {k} {t:?}");
                    }
                }
            }
        }
    }
}
