//! Shared reader for the committed JSON fixtures.
//!
//! The fixtures are plain arrays of numbers, strings and nested arrays. The
//! reader is deliberately tiny: adding `serde` just for the tests would be a
//! dependency the library itself does not need.

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Json {
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
}

pub(crate) struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    #[must_use]
    pub(crate) fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if b == b' ' || b == b'\n' || b == b'\r' || b == b'\t' || b == b',' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    #[must_use]
    pub(crate) fn value(&mut self) -> Json {
        self.skip_ws();
        match self.bytes.get(self.pos).copied() {
            Some(b'[') => {
                self.pos += 1;
                let mut items = Vec::new();
                loop {
                    self.skip_ws();
                    match self.bytes.get(self.pos).copied() {
                        Some(b']') => {
                            self.pos += 1;
                            break;
                        }
                        Some(_) => items.push(self.value()),
                        None => break,
                    }
                }
                Json::Arr(items)
            }
            Some(b'"') => {
                self.pos += 1;
                let start = self.pos;
                while self.pos < self.bytes.len() && self.bytes[self.pos] != b'"' {
                    self.pos += 1;
                }
                let s = String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned();
                self.pos += 1;
                Json::Str(s)
            }
            _ => {
                let start = self.pos;
                while let Some(&b) = self.bytes.get(self.pos) {
                    if b.is_ascii_digit() || b"-+.eE".contains(&b) {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                let text = std::str::from_utf8(&self.bytes[start..self.pos]).unwrap_or("NaN");
                Json::Num(text.parse().unwrap_or(f64::NAN))
            }
        }
    }
}
