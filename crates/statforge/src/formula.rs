//! Wilkinson formula parsing: `"y ~ x1 + C(g) + x1:x2 + log(x3)"`.
//!
//! The grammar implemented here is the subset that covers the overwhelming
//! majority of `statsmodels`/`patsy` formulas:
//!
//! ```text
//! formula  := [lhs "~"] rhs
//! rhs      := product (("+" | "-") product)*
//! product  := interaction ("*" interaction)*      // expands to all subsets
//! interaction := primary (":" primary)*
//! primary  := name | "C(" name ["," contrast] ")" | "poly(" name "," int ")"
//!           | ("log" | "sqrt") "(" name ")" | name "**" int
//! contrast := "Treatment" | "Sum" | "Helmert" | "Poly"
//! ```
//!
//! `1` inserts an intercept (the default), `0` and `-1` remove it. Terms are
//! de-duplicated; removing a term that is not present is a no-op. Anything else
//! is a hard error naming the offending token — never a silently dropped term.

use std::fmt;

use crate::error::{Error, Result};

/// A unary transform applied to one numeric column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransformKind {
    /// Natural logarithm.
    Log,
    /// Square root.
    Sqrt,
    /// Integer power `x^k`.
    Power(u32),
}

impl TransformKind {
    /// The design-matrix column name this transform produces for `var`.
    #[must_use]
    pub fn label(&self, var: &str) -> String {
        match self {
            Self::Log => format!("log({var})"),
            Self::Sqrt => format!("sqrt({var})"),
            Self::Power(k) => format!("{var}^{k}"),
        }
    }

    /// Apply the transform, returning `None` outside its domain.
    #[must_use]
    pub fn apply(&self, x: f64) -> Option<f64> {
        match self {
            Self::Log => (x > 0.0).then(|| x.ln()),
            Self::Sqrt => (x >= 0.0).then(|| x.sqrt()),
            Self::Power(k) => Some(x.powi(i32::try_from(*k).ok()?)),
        }
    }
}

impl fmt::Display for TransformKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Log => f.write_str("log"),
            Self::Sqrt => f.write_str("sqrt"),
            Self::Power(k) => write!(f, "**{k}"),
        }
    }
}

/// How a categorical column maps to design-matrix columns.
///
/// Every coding is reduced rank: it produces `levels - 1` columns, so it can sit
/// beside an intercept. The matrices and column names match `patsy` 1.0, which is
/// the encoder under `statsmodels`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Coding {
    /// Drop the first sorted level. Each column is one level against that
    /// reference: `C(g)[T.b]`. `C(g, Treatment)` is the same coding and is
    /// normalized to the short `C(g)` label.
    #[default]
    Treatment,
    /// Sum-to-zero coding. The last sorted level is the negative sum of the
    /// others: `C(g, Sum)[S.a]`.
    Sum,
    /// Helmert coding. Each column compares one level with the mean of the
    /// levels before it: `C(g, Helmert)[H.b]`.
    Helmert,
    /// Orthogonal polynomial coding on the sorted level order: `C(g,
    /// Poly).Linear`.
    Poly,
}

impl Coding {
    /// The name used in a formula and in column names.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Treatment => "Treatment",
            Self::Sum => "Sum",
            Self::Helmert => "Helmert",
            Self::Poly => "Poly",
        }
    }
}

/// One term of a formula, i.e. one block of design-matrix columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Term {
    /// An explicit intercept column (normally expressed with `1` and tracked by
    /// [`Formula::intercept`] instead).
    Intercept,
    /// A numeric column used as-is.
    Numeric(String),
    /// A categorical column with its contrast coding.
    Categorical {
        /// Column name.
        name: String,
        /// Contrast coding for the sorted levels.
        coding: Coding,
    },
    /// Raw powers `x, x², …, x^degree` of one numeric column.
    Poly {
        /// Column name.
        name: String,
        /// Highest power, at least 1.
        degree: usize,
    },
    /// A transformed numeric column.
    Transform {
        /// Which transform.
        kind: TransformKind,
        /// Column name.
        name: String,
    },
    /// Element-wise product of two or more terms.
    Interaction(Vec<Term>),
}

impl Term {
    /// Human-readable label, used in column names and error messages.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Intercept => "Intercept".to_string(),
            Self::Numeric(name) => name.clone(),
            Self::Categorical { name, coding } => match coding {
                Coding::Treatment => format!("C({name})"),
                other => format!("C({name}, {})", other.name()),
            },
            Self::Poly { name, degree } => format!("poly({name},{degree})"),
            Self::Transform { kind, name } => kind.label(name),
            Self::Interaction(parts) => parts.iter().map(Term::label).collect::<Vec<_>>().join(":"),
        }
    }
}

/// A parsed formula.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Formula {
    /// Left-hand-side column, if the formula had a `~`.
    pub response: Option<String>,
    /// Right-hand-side terms, intercept excluded.
    pub terms: Vec<Term>,
    /// Whether an intercept is part of the model (default `true`).
    pub intercept: bool,
}

impl Formula {
    /// Parse a formula string.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Formula`] with the offending token for anything this
    /// grammar does not cover.
    pub fn parse(input: &str) -> Result<Self> {
        parse(input)
    }

    /// Names of every column the formula reads.
    #[must_use]
    pub fn referenced_columns(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(r) = &self.response {
            out.push(r.clone());
        }
        for term in &self.terms {
            collect_columns(term, &mut out);
        }
        out.sort();
        out.dedup();
        out
    }
}

/// Parse a formula string. See [`Formula::parse`].
///
/// # Errors
///
/// [`Error::Formula`] for malformed input.
pub fn parse(input: &str) -> Result<Formula> {
    let tokens = tokenize(input)?;
    let (lhs, rhs) = split_tilde(&tokens)?;
    let response = match lhs {
        None => None,
        Some(tokens) => match tokens.as_slice() {
            [Token::Ident(name)] => Some(name.clone()),
            [] => None,
            _ => {
                return Err(Error::Formula(
                    "left-hand side must be a single column name".into(),
                ));
            }
        },
    };
    let (rhs, intercept) = strip_intercept(&rhs);
    // `y ~ 1` is the intercept-only model: nothing left to parse.
    let terms = if rhs.is_empty() {
        Vec::new()
    } else {
        let mut parser = Parser::new(rhs);
        let terms = parser.parse_additive()?;
        parser.expect_end()?;
        dedup(terms)
    };
    Ok(Formula {
        response,
        terms,
        intercept,
    })
}

// ---------------------------------------------------------------------------
// Tokeniser
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Ident(String),
    Int(i64),
    Tilde,
    Plus,
    Minus,
    Star,
    Caret,
    Colon,
    LParen,
    RParen,
    Comma,
}

impl Token {
    fn describe(&self) -> String {
        match self {
            Self::Ident(s) => format!("`{s}`"),
            Self::Int(v) => format!("`{v}`"),
            Self::Tilde => "`~`".into(),
            Self::Plus => "`+`".into(),
            Self::Minus => "`-`".into(),
            Self::Star => "`*`".into(),
            Self::Caret => "`**`".into(),
            Self::Colon => "`:`".into(),
            Self::LParen => "`(`".into(),
            Self::RParen => "`)`".into(),
            Self::Comma => "`,`".into(),
        }
    }
}

fn tokenize(input: &str) -> Result<Vec<Token>> {
    let chars: Vec<char> = input.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            c if c.is_whitespace() => i += 1,
            '~' => {
                tokens.push(Token::Tilde);
                i += 1;
            }
            '+' => {
                tokens.push(Token::Plus);
                i += 1;
            }
            '-' => {
                tokens.push(Token::Minus);
                i += 1;
            }
            ':' => {
                tokens.push(Token::Colon);
                i += 1;
            }
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            ',' => {
                tokens.push(Token::Comma);
                i += 1;
            }
            '*' => {
                if chars.get(i + 1) == Some(&'*') {
                    tokens.push(Token::Caret);
                    i += 2;
                } else {
                    tokens.push(Token::Star);
                    i += 1;
                }
            }
            c if c.is_ascii_digit() => {
                let start = i;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                let text: String = chars[start..i].iter().collect();
                let value = text
                    .parse::<i64>()
                    .map_err(|_| Error::Formula(format!("integer `{text}` is out of range")))?;
                tokens.push(Token::Int(value));
            }
            c if c.is_alphabetic() || c == '_' || c == '.' => {
                let start = i;
                while i < chars.len()
                    && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '.')
                {
                    i += 1;
                }
                tokens.push(Token::Ident(chars[start..i].iter().collect()));
            }
            other => {
                return Err(Error::Formula(format!(
                    "unexpected character `{other}` in formula"
                )));
            }
        }
    }
    if tokens.is_empty() {
        return Err(Error::Formula("empty formula".into()));
    }
    Ok(tokens)
}

/// Split at the (single) top-level `~`.
fn split_tilde(tokens: &[Token]) -> Result<(Option<Vec<Token>>, Vec<Token>)> {
    let mut depth = 0_i32;
    let mut tilde_at = None;
    for (i, token) in tokens.iter().enumerate() {
        match token {
            Token::LParen => depth += 1,
            Token::RParen => depth -= 1,
            Token::Tilde if depth == 0 => {
                if tilde_at.is_some() {
                    return Err(Error::Formula("formula has more than one `~`".into()));
                }
                tilde_at = Some(i);
            }
            _ => {}
        }
    }
    match tilde_at {
        None => Ok((None, tokens.to_vec())),
        Some(i) => {
            let lhs = tokens[..i].to_vec();
            let rhs = tokens[i + 1..].to_vec();
            if rhs.is_empty() {
                return Err(Error::Formula("nothing after `~`".into()));
            }
            Ok((Some(lhs), rhs))
        }
    }
}

/// Remove intercept tokens (`1`, `0`, `-1`) and decide whether the model has one.
fn strip_intercept(tokens: &[Token]) -> (Vec<Token>, bool) {
    let mut out: Vec<Token> = Vec::with_capacity(tokens.len());
    let mut intercept = true;
    let mut depth = 0_i32;
    let mut i = 0;
    while i < tokens.len() {
        match &tokens[i] {
            Token::LParen => {
                depth += 1;
                out.push(Token::LParen);
            }
            Token::RParen => {
                depth -= 1;
                out.push(Token::RParen);
            }
            Token::Int(0) if depth == 0 => {
                intercept = false;
                if matches!(out.last(), Some(Token::Plus)) {
                    out.pop();
                } else if matches!(tokens.get(i + 1), Some(Token::Plus)) {
                    // `0 + x`: drop the redundant leading operator.
                    i += 1;
                }
            }
            Token::Int(1) if depth == 0 => {
                intercept = true;
                if matches!(out.last(), Some(Token::Plus)) {
                    out.pop();
                } else if matches!(tokens.get(i + 1), Some(Token::Plus)) {
                    i += 1;
                }
            }
            Token::Minus if depth == 0 && matches!(tokens.get(i + 1), Some(Token::Int(1))) => {
                intercept = false;
                i += 1;
            }
            other => out.push(other.clone()),
        }
        i += 1;
    }
    (out, intercept)
}

// ---------------------------------------------------------------------------
// Recursive-descent parser
// ---------------------------------------------------------------------------

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn bump(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.pos).cloned();
        if token.is_some() {
            self.pos += 1;
        }
        token
    }

    fn expect_end(&self) -> Result<()> {
        match self.peek() {
            None => Ok(()),
            Some(token) => Err(Error::Formula(format!(
                "unexpected {} at the end of the formula",
                token.describe()
            ))),
        }
    }

    fn parse_additive(&mut self) -> Result<Vec<Term>> {
        let mut terms = self.parse_product()?;
        loop {
            match self.peek() {
                Some(Token::Plus) => {
                    self.pos += 1;
                    for term in self.parse_product()? {
                        push_unique(&mut terms, term);
                    }
                }
                Some(Token::Minus) => {
                    self.pos += 1;
                    for term in self.parse_product()? {
                        terms.retain(|existing| existing != &term);
                    }
                }
                _ => break,
            }
        }
        Ok(terms)
    }

    /// `a*b*c` expands to every non-empty subset: `a, b, c, a:b, a:c, b:c, a:b:c`.
    fn parse_product(&mut self) -> Result<Vec<Term>> {
        let first = self.parse_interaction()?;
        let mut factors = vec![first];
        while matches!(self.peek(), Some(Token::Star)) {
            self.pos += 1;
            factors.push(self.parse_interaction()?);
        }
        if factors.len() == 1 {
            return Ok(factors);
        }
        if factors.len() > 8 {
            return Err(Error::Formula(
                "`*` expansion is limited to 8 factors (256 terms)".into(),
            ));
        }
        let n = factors.len();
        let mut out = Vec::new();
        for mask in 1_u32..(1_u32 << n) {
            let subset: Vec<Term> = (0..n)
                .filter(|i| mask & (1 << i) != 0)
                .map(|i| factors[i].clone())
                .collect();
            if subset.len() == 1 {
                // Length checked above; `first` is always present.
                if let Some(only) = subset.into_iter().next() {
                    out.push(only);
                }
            } else {
                out.push(Term::Interaction(subset));
            }
        }
        Ok(out)
    }

    fn parse_interaction(&mut self) -> Result<Term> {
        let first = self.parse_primary()?;
        let mut parts = vec![first];
        while matches!(self.peek(), Some(Token::Colon)) {
            self.pos += 1;
            parts.push(self.parse_primary()?);
        }
        if parts.len() == 1 {
            // Length checked immediately above.
            parts
                .pop()
                .ok_or_else(|| Error::Formula("empty interaction".into()))
        } else {
            Ok(Term::Interaction(parts))
        }
    }

    fn parse_primary(&mut self) -> Result<Term> {
        let name = match self.bump() {
            Some(Token::Ident(name)) => name,
            Some(Token::Int(v)) => {
                return Err(Error::Formula(format!(
                    "`{v}` is only meaningful as an intercept flag at the top level"
                )));
            }
            Some(token) => {
                return Err(Error::Formula(format!(
                    "unexpected {} where a column name was expected",
                    token.describe()
                )));
            }
            None => return Err(Error::Formula("unexpected end of formula".into())),
        };

        match self.peek() {
            Some(Token::LParen) => self.parse_call(&name),
            Some(Token::Caret) => {
                self.pos += 1;
                let degree = match self.bump() {
                    Some(Token::Int(k)) if k >= 1 => u32::try_from(k)
                        .map_err(|_| Error::Formula(format!("power `{k}` is too large")))?,
                    Some(token) => {
                        return Err(Error::Formula(format!(
                            "expected a positive integer after `**`, found {}",
                            token.describe()
                        )));
                    }
                    None => {
                        return Err(Error::Formula("expected an integer after `**`".into()));
                    }
                };
                if degree == 1 {
                    Ok(Term::Numeric(name))
                } else {
                    Ok(Term::Transform {
                        kind: TransformKind::Power(degree),
                        name,
                    })
                }
            }
            _ => Ok(Term::Numeric(name)),
        }
    }

    fn parse_call(&mut self, function: &str) -> Result<Term> {
        self.pos += 1; // '('
        let mut args = Vec::new();
        loop {
            match self.bump() {
                Some(Token::Ident(arg)) => args.push(Token::Ident(arg)),
                Some(Token::Int(v)) => args.push(Token::Int(v)),
                Some(Token::RParen) => break,
                Some(Token::Comma) => {}
                Some(token) => {
                    return Err(Error::Formula(format!(
                        "unexpected {} in `{function}(...)`",
                        token.describe()
                    )));
                }
                None => {
                    return Err(Error::Formula(format!(
                        "unterminated call to `{function}(`"
                    )));
                }
            }
        }
        if args.is_empty() {
            return Err(Error::Formula(format!("`{function}()` needs an argument")));
        }
        match function {
            "C" => parse_categorical(&args),
            "poly" => {
                let Token::Ident(name) = &args[0] else {
                    return Err(Error::Formula("`poly()` expects a column name".into()));
                };
                if args.len() != 2 {
                    return Err(Error::Formula(
                        "`poly()` expects exactly two arguments: poly(x, degree)".into(),
                    ));
                }
                let Token::Int(degree) = &args[1] else {
                    return Err(Error::Formula("`poly()` degree must be an integer".into()));
                };
                if *degree < 1 {
                    return Err(Error::Formula("`poly()` degree must be at least 1".into()));
                }
                let degree = usize::try_from(*degree)
                    .map_err(|_| Error::Formula("`poly()` degree is too large".into()))?;
                Ok(Term::Poly {
                    name: name.clone(),
                    degree,
                })
            }
            "log" | "sqrt" => {
                let Token::Ident(name) = &args[0] else {
                    return Err(Error::Formula(format!(
                        "`{function}()` expects a column name"
                    )));
                };
                if args.len() != 1 {
                    return Err(Error::Formula(format!(
                        "`{function}()` takes exactly one argument"
                    )));
                }
                let kind = if function == "log" {
                    TransformKind::Log
                } else {
                    TransformKind::Sqrt
                };
                Ok(Term::Transform {
                    kind,
                    name: name.clone(),
                })
            }
            other => Err(Error::Formula(format!(
                "unknown function `{other}()`; supported: C, poly, log, sqrt"
            ))),
        }
    }
}

/// Parse the arguments of `C(name)` or `C(name, contrast)`.
fn parse_categorical(args: &[Token]) -> Result<Term> {
    if args.len() > 2 {
        return Err(Error::Formula(
            "`C()` takes a column and an optional contrast name".into(),
        ));
    }
    let Token::Ident(name) = &args[0] else {
        return Err(Error::Formula("`C()` expects a column name".into()));
    };
    let coding = match args.get(1) {
        None => Coding::Treatment,
        Some(Token::Ident(contrast)) => match contrast.as_str() {
            "Treatment" => Coding::Treatment,
            "Sum" => Coding::Sum,
            "Helmert" => Coding::Helmert,
            "Poly" => Coding::Poly,
            other => {
                return Err(Error::Formula(format!(
                    "unknown contrast `{other}`; supported: Treatment, Sum, Helmert, Poly"
                )));
            }
        },
        Some(token) => {
            return Err(Error::Formula(format!(
                "the contrast in `C()` must be a name, found {}",
                token.describe()
            )));
        }
    };
    Ok(Term::Categorical {
        name: name.clone(),
        coding,
    })
}

fn push_unique(terms: &mut Vec<Term>, term: Term) {
    if !terms.contains(&term) {
        terms.push(term);
    }
}

fn dedup(terms: Vec<Term>) -> Vec<Term> {
    let mut out = Vec::with_capacity(terms.len());
    for term in terms {
        push_unique(&mut out, term);
    }
    out
}

fn collect_columns(term: &Term, out: &mut Vec<String>) {
    match term {
        Term::Intercept => {}
        Term::Numeric(name)
        | Term::Categorical { name, .. }
        | Term::Poly { name, .. }
        | Term::Transform { name, .. } => out.push(name.clone()),
        Term::Interaction(parts) => {
            for part in parts {
                collect_columns(part, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Coding, Term, TransformKind, parse};

    #[test]
    fn simple_formula() {
        let f = parse("y ~ x1 + x2").unwrap();
        assert_eq!(f.response.as_deref(), Some("y"));
        assert!(f.intercept);
        assert_eq!(
            f.terms,
            vec![Term::Numeric("x1".into()), Term::Numeric("x2".into())]
        );
    }

    #[test]
    fn intercept_flags() {
        assert!(!parse("y ~ x + 0").unwrap().intercept);
        assert!(!parse("y ~ x - 1").unwrap().intercept);
        assert!(!parse("y ~ 0 + x").unwrap().intercept);
        assert!(parse("y ~ 1 + x").unwrap().intercept);
        assert!(parse("y ~ x + 1").unwrap().intercept);
        let only = parse("y ~ 1").unwrap();
        assert!(only.intercept);
        assert_eq!(only.terms.len(), 0);
    }

    #[test]
    fn star_expands_to_subsets() {
        let f = parse("y ~ a*b").unwrap();
        assert_eq!(
            f.terms,
            vec![
                Term::Numeric("a".into()),
                Term::Numeric("b".into()),
                Term::Interaction(vec![Term::Numeric("a".into()), Term::Numeric("b".into())]),
            ]
        );
    }

    #[test]
    fn colon_builds_interaction() {
        let f = parse("y ~ x1:x2").unwrap();
        assert_eq!(
            f.terms,
            vec![Term::Interaction(vec![
                Term::Numeric("x1".into()),
                Term::Numeric("x2".into())
            ])]
        );
    }

    #[test]
    fn functions_and_powers() {
        assert_eq!(
            parse("y ~ C(g) + poly(x, 2) + log(z) + sqrt(w) + q**3")
                .unwrap()
                .terms,
            vec![
                Term::Categorical {
                    name: "g".into(),
                    coding: Coding::Treatment,
                },
                Term::Poly {
                    name: "x".into(),
                    degree: 2
                },
                Term::Transform {
                    kind: TransformKind::Log,
                    name: "z".into()
                },
                Term::Transform {
                    kind: TransformKind::Sqrt,
                    name: "w".into()
                },
                Term::Transform {
                    kind: TransformKind::Power(3),
                    name: "q".into()
                },
            ]
        );
    }

    #[test]
    fn duplicates_are_collapsed() {
        let f = parse("y ~ x + x").unwrap();
        assert_eq!(f.terms.len(), 1);
    }

    #[test]
    fn removal_is_silent_but_parsing_errors_are_not() {
        assert_eq!(parse("y ~ a + b - b").unwrap().terms.len(), 1);
        assert_eq!(
            parse("y ~ C(g, Treatment)").unwrap().terms,
            vec![Term::Categorical {
                name: "g".into(),
                coding: Coding::Treatment,
            }]
        );
        assert_eq!(
            parse("y ~ C(g, Sum)").unwrap().terms,
            vec![Term::Categorical {
                name: "g".into(),
                coding: Coding::Sum,
            }]
        );
        assert_eq!(
            parse("y ~ C(g, Helmert) + C(g, Poly)").unwrap().terms,
            vec![
                Term::Categorical {
                    name: "g".into(),
                    coding: Coding::Helmert,
                },
                Term::Categorical {
                    name: "g".into(),
                    coding: Coding::Poly,
                },
            ]
        );
        assert!(parse("y ~ C(g, Diff)").is_err());
        assert!(parse("y ~ C(g, Treatment, b)").is_err());
        assert!(parse("y ~ C(g, 2)").is_err());
        assert!(parse("y ~ bs(x, 3)").is_err());
        assert!(parse("y ~ x +").is_err());
        assert!(parse("y ~").is_err());
        assert!(parse("~").is_err());
    }

    #[test]
    fn referenced_columns_are_unique_and_sorted() {
        let f = parse("y ~ x + C(g) + x:z").unwrap();
        assert_eq!(
            f.referenced_columns(),
            vec![
                "g".to_string(),
                "x".to_string(),
                "y".to_string(),
                "z".to_string()
            ]
        );
    }
}
