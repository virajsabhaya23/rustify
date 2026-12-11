//! Recursive-descent parser for the supported TeX subset.
//!
//! The grammar is deliberately small and permissive: anything the parser does
//! not understand becomes literal text plus a [`MathWarning`], because a typo in
//! a plot label must never cost the caller a figure.

use crate::symbols::{AtomKind, class_of, command};
use crate::{FontFace, MathWarning};

/// A parsed math node.
#[derive(Clone, Debug)]
pub(crate) enum Node {
    /// Horizontal sequence of nodes.
    Seq(Vec<Node>),
    /// A single glyph.
    Sym {
        ch: char,
        kind: AtomKind,
        italic: bool,
        width_em: Option<f64>,
    },
    /// `\frac{num}{den}`.
    Frac { num: Box<Node>, den: Box<Node> },
    /// `\sqrt{body}` or `\sqrt[index]{body}`.
    Sqrt {
        body: Box<Node>,
        index: Option<Box<Node>>,
    },
    /// An accent over a body.
    Accent { mark: Accent, body: Box<Node> },
    /// `\left<delim> body \right<delim>`, with glyphs scaled to the body.
    Delim {
        left: Option<char>,
        right: Option<char>,
        body: Box<Node>,
    },
    /// A base with optional superscript and subscript.
    Scripts {
        base: Box<Node>,
        sup: Option<Box<Node>>,
        sub: Option<Box<Node>>,
    },
    /// Explicit horizontal space, in em.
    Space(f64),
    /// Literal upright text (`\text{...}`).
    Text(String),
    /// A body rendered with a forced face/style.
    Styled {
        face: Option<FontFace>,
        italic: Option<bool>,
        bold: bool,
        body: Box<Node>,
    },
}

/// Accent marks drawn above a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Accent {
    Hat,
    Bar,
    Vec,
    Dot,
    Tilde,
}

/// Result of parsing: the node tree plus recoverable problems.
pub(crate) struct ParseResult {
    pub nodes: Vec<Node>,
    pub warnings: Vec<MathWarning>,
}

/// Parse a math string (without `$` delimiters).
pub(crate) fn parse(src: &str) -> ParseResult {
    let chars: Vec<char> = src.chars().collect();
    let mut parser = Parser {
        src: &chars,
        pos: 0,
        warnings: Vec::new(),
    };
    let nodes = parser.parse_seq(None);
    ParseResult {
        nodes,
        warnings: parser.warnings,
    }
}

struct Parser<'a> {
    src: &'a [char],
    pos: usize,
    warnings: Vec<MathWarning>,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.src.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(c) if c.is_whitespace()) {
            self.pos += 1;
        }
    }

    /// Parse until `stop` (consumed) or end of input.
    fn parse_seq(&mut self, stop: Option<char>) -> Vec<Node> {
        self.parse_seq_until(stop, None).0
    }

    /// Parse until `stop` (consumed), the `\name` command (consumed), or end.
    ///
    /// The command stop is how `\left…\right` finds the end of its body
    /// without treating `\right` as an unknown command. Returns the nodes and
    /// whether the stop was found.
    fn parse_seq_until(&mut self, stop: Option<char>, command: Option<&str>) -> (Vec<Node>, bool) {
        let mut nodes: Vec<Node> = Vec::new();
        let mut closed = stop.is_none() && command.is_none();
        loop {
            self.skip_whitespace();
            let Some(c) = self.peek() else { break };
            if Some(c) == stop {
                self.pos += 1;
                closed = true;
                break;
            }
            if c == '}' {
                self.warnings.push(MathWarning::UnbalancedBrace);
                break;
            }
            if c == '\\' {
                if let Some(name) = command {
                    if self.consume_command(name) {
                        closed = true;
                        break;
                    }
                }
            }
            match c {
                '^' => {
                    self.pos += 1;
                    let arg = self.parse_argument();
                    attach_script(&mut nodes, Some(arg), None);
                }
                '_' => {
                    self.pos += 1;
                    let arg = self.parse_argument();
                    attach_script(&mut nodes, None, Some(arg));
                }
                '{' => {
                    self.pos += 1;
                    let inner = self.parse_seq(Some('}'));
                    nodes.push(Node::Seq(inner));
                }
                '\\' => {
                    self.pos += 1;
                    if let Some(node) = self.parse_command() {
                        nodes.push(node);
                    }
                }
                '~' => {
                    self.pos += 1;
                    nodes.push(Node::Space(0.25));
                }
                other => {
                    self.pos += 1;
                    nodes.push(Node::Sym {
                        ch: other,
                        kind: class_of(other),
                        italic: other.is_alphabetic(),
                        width_em: None,
                    });
                }
            }
        }
        if stop.is_some() && !closed {
            self.warnings.push(MathWarning::UnbalancedBrace);
        }
        (nodes, closed)
    }

    /// Consume `\name` at the cursor if it is exactly that command.
    fn consume_command(&mut self, name: &str) -> bool {
        let mut end = self.pos + 1;
        for expected in name.chars() {
            if self.src.get(end) != Some(&expected) {
                return false;
            }
            end += 1;
        }
        if self.src.get(end).is_some_and(char::is_ascii_alphabetic) {
            return false;
        }
        self.pos = end;
        true
    }

    /// Parse a macro argument: a braced group or a single atom.
    fn parse_argument(&mut self) -> Node {
        self.skip_whitespace();
        match self.peek() {
            Some('{') => {
                self.pos += 1;
                Node::Seq(self.parse_seq(Some('}')))
            }
            Some(_) => self.parse_atom(),
            None => {
                self.warnings.push(MathWarning::MissingArgument);
                Node::Seq(Vec::new())
            }
        }
    }

    /// Parse a single atom (a braced group, a command, or one character).
    fn parse_atom(&mut self) -> Node {
        match self.peek() {
            Some('{') => {
                self.pos += 1;
                Node::Seq(self.parse_seq(Some('}')))
            }
            Some('\\') => {
                self.pos += 1;
                self.parse_command().unwrap_or(Node::Seq(Vec::new()))
            }
            Some(c) => {
                self.pos += 1;
                Node::Sym {
                    ch: c,
                    kind: class_of(c),
                    italic: c.is_alphabetic(),
                    width_em: None,
                }
            }
            None => Node::Seq(Vec::new()),
        }
    }

    /// Parse the body of a command whose leading backslash was consumed.
    #[allow(clippy::too_many_lines)]
    fn parse_command(&mut self) -> Option<Node> {
        let mut name = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_alphabetic() {
                name.push(c);
                self.pos += 1;
            } else {
                break;
            }
        }

        if name.is_empty() {
            // Escaped literal or spacing command such as `\,` or `\{`.
            let Some(c) = self.bump() else {
                self.warnings.push(MathWarning::TrailingBackslash);
                return None;
            };
            return Some(match c {
                ',' => Node::Space(1.0 / 6.0),
                ';' => Node::Space(5.0 / 18.0),
                ':' => Node::Space(2.0 / 9.0),
                '!' => Node::Space(-1.0 / 6.0),
                ' ' => Node::Space(0.25),
                '\\' => Node::Space(0.0),
                other => Node::Sym {
                    ch: other,
                    kind: class_of(other),
                    italic: false,
                    width_em: None,
                },
            });
        }

        Some(match name.as_str() {
            "frac" | "dfrac" | "tfrac" => {
                let num = self.parse_argument();
                let den = self.parse_argument();
                Node::Frac {
                    num: Box::new(num),
                    den: Box::new(den),
                }
            }
            "sqrt" => {
                self.skip_whitespace();
                // TeX's optional root index is math, not raw text: nested
                // braces and commands are allowed inside `[...]`.
                let index = if self.peek() == Some('[') {
                    self.pos += 1;
                    Some(Box::new(Node::Seq(self.parse_seq(Some(']')))))
                } else {
                    None
                };
                Node::Sqrt {
                    body: Box::new(self.parse_argument()),
                    index,
                }
            }
            "left" => {
                let left = self.parse_delimiter();
                let (body, closed) = self.parse_seq_until(None, Some("right"));
                let right = if closed {
                    self.parse_delimiter()
                } else {
                    self.warnings.push(MathWarning::UnbalancedDelimiter);
                    None
                };
                Node::Delim {
                    left,
                    right,
                    body: Box::new(Node::Seq(body)),
                }
            }
            "right" => {
                self.warnings.push(MathWarning::UnbalancedDelimiter);
                Node::Text("\\right".to_string())
            }
            "text" | "textrm" | "textnormal" | "mbox" => Node::Text(self.parse_raw_group()),
            "mathrm" | "mathup" => self.styled(None, Some(false), false),
            "mathbf" | "textbf" | "bm" => self.styled(None, Some(false), true),
            "mathit" | "textit" => self.styled(None, Some(true), false),
            "mathsf" => self.styled(Some(FontFace::SansSerif), None, false),
            "mathtt" => self.styled(Some(FontFace::Mono), None, false),
            "mathcal" | "mathscr" => self.styled(None, Some(true), false),
            "hat" | "widehat" => self.accent(Accent::Hat),
            "bar" | "overline" => self.accent(Accent::Bar),
            "vec" => self.accent(Accent::Vec),
            "dot" => self.accent(Accent::Dot),
            "tilde" | "widetilde" => self.accent(Accent::Tilde),
            "quad" => Node::Space(1.0),
            "qquad" => Node::Space(2.0),
            other => match command(other) {
                Some(def) => Node::Sym {
                    ch: def.ch,
                    kind: def.kind,
                    italic: def.italic,
                    width_em: def.width_em,
                },
                None => {
                    self.warnings
                        .push(MathWarning::UnknownCommand(format!("\\{other}")));
                    Node::Text(format!("\\{other}"))
                }
            },
        })
    }

    /// Read the delimiter after `\left`/`\right`: a character, a delimiter
    /// command, or `.` for an invisible delimiter.
    fn parse_delimiter(&mut self) -> Option<char> {
        self.skip_whitespace();
        let Some(c) = self.peek() else {
            self.warnings.push(MathWarning::MissingArgument);
            return None;
        };
        self.pos += 1;
        if c == '.' {
            return None;
        }
        if c != '\\' {
            return Some(c);
        }
        let Some(escaped) = self.peek() else {
            self.warnings.push(MathWarning::MissingArgument);
            return None;
        };
        if !escaped.is_ascii_alphabetic() {
            self.pos += 1;
            return Some(match escaped {
                '{' => '{',
                '}' => '}',
                '|' => '‖',
                other => other,
            });
        }
        let mut name = String::new();
        while let Some(letter) = self.peek() {
            if !letter.is_ascii_alphabetic() {
                break;
            }
            name.push(letter);
            self.pos += 1;
        }
        match name.as_str() {
            "lbrace" => Some('{'),
            "rbrace" => Some('}'),
            "langle" => Some('⟨'),
            "rangle" => Some('⟩'),
            "lvert" | "rvert" | "vert" => Some('|'),
            "Vert" | "parallel" => Some('‖'),
            other => {
                self.warnings
                    .push(MathWarning::UnknownCommand(format!("\\{other}")));
                None
            }
        }
    }

    fn styled(&mut self, face: Option<FontFace>, italic: Option<bool>, bold: bool) -> Node {
        let body = self.parse_argument();
        Node::Styled {
            face,
            italic,
            bold,
            body: Box::new(body),
        }
    }

    fn accent(&mut self, mark: Accent) -> Node {
        let body = self.parse_argument();
        Node::Accent {
            mark,
            body: Box::new(body),
        }
    }

    /// Read a `{...}` group verbatim, preserving spaces.
    fn parse_raw_group(&mut self) -> String {
        self.skip_whitespace();
        if self.peek() != Some('{') {
            self.warnings.push(MathWarning::MissingArgument);
            return String::new();
        }
        self.pos += 1;
        let mut depth = 1usize;
        let mut out = String::new();
        while let Some(c) = self.bump() {
            match c {
                '{' => {
                    depth += 1;
                    out.push(c);
                }
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    out.push(c);
                }
                other => out.push(other),
            }
        }
        out
    }
}

/// Attach `sup`/`sub` to the most recent node, merging with existing scripts.
fn attach_script(nodes: &mut Vec<Node>, sup: Option<Node>, sub: Option<Node>) {
    match nodes.pop() {
        Some(Node::Scripts {
            base,
            sup: old_sup,
            sub: old_sub,
        }) => nodes.push(Node::Scripts {
            base,
            sup: sup.map(Box::new).or(old_sup),
            sub: sub.map(Box::new).or(old_sub),
        }),
        Some(other) => nodes.push(Node::Scripts {
            base: Box::new(other),
            sup: sup.map(Box::new),
            sub: sub.map(Box::new),
        }),
        None => nodes.push(Node::Scripts {
            base: Box::new(Node::Seq(Vec::new())),
            sup: sup.map(Box::new),
            sub: sub.map(Box::new),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_ok(src: &str) -> Vec<Node> {
        let r = parse(src);
        assert!(
            r.warnings.is_empty(),
            "unexpected warnings: {:?}",
            r.warnings
        );
        r.nodes
    }

    #[test]
    fn plain_symbols() {
        let nodes = parse_ok("ab");
        assert_eq!(nodes.len(), 2);
        match &nodes[0] {
            Node::Sym { ch, italic, .. } => {
                assert_eq!(*ch, 'a');
                assert!(*italic);
            }
            other => panic!("expected symbol, got {other:?}"),
        }
    }

    #[test]
    fn superscript_binds_to_previous() {
        let nodes = parse_ok("x^2");
        assert_eq!(nodes.len(), 1);
        match &nodes[0] {
            Node::Scripts { base, sup, sub } => {
                assert!(matches!(**base, Node::Sym { ch: 'x', .. }));
                assert!(sup.is_some());
                assert!(sub.is_none());
            }
            other => panic!("expected scripts, got {other:?}"),
        }
    }

    #[test]
    fn sub_and_sup_merge() {
        let nodes = parse_ok("x_i^2");
        match &nodes[0] {
            Node::Scripts { sup, sub, .. } => {
                assert!(sup.is_some() && sub.is_some());
            }
            other => panic!("expected scripts, got {other:?}"),
        }
    }

    #[test]
    fn fraction_takes_two_groups() {
        let nodes = parse_ok("\\frac{a}{b}");
        match &nodes[0] {
            Node::Frac { num, den } => {
                assert!(matches!(**num, Node::Seq(_)));
                assert!(matches!(**den, Node::Seq(_)));
            }
            other => panic!("expected fraction, got {other:?}"),
        }
    }

    #[test]
    fn unknown_command_is_literal_text() {
        let r = parse("\\notarealcommand");
        assert_eq!(r.warnings.len(), 1);
        assert!(matches!(r.nodes[0], Node::Text(_)));
    }

    #[test]
    fn text_preserves_spaces() {
        let nodes = parse_ok("\\text{per second}");
        match &nodes[0] {
            Node::Text(s) => assert_eq!(s, "per second"),
            other => panic!("expected text, got {other:?}"),
        }
    }

    #[test]
    fn unbalanced_brace_warns() {
        let r = parse("{a");
        assert!(r.warnings.contains(&MathWarning::UnbalancedBrace));
    }

    #[test]
    fn trailing_backslash_warns() {
        let r = parse("a\\");
        assert!(r.warnings.contains(&MathWarning::TrailingBackslash));
    }
}
