//! Symbol table, atom classes and font metrics for the built-in faces.
//!
//! Widths are Adobe base-14 AFM advance widths (units per 1000 em) for ASCII,
//! and class-based estimates for Greek letters and mathematical operators. The
//! estimate is within ~3% for ASCII text, which is what layout needs in order to
//! place labels; it is not a substitute for hinting or glyph shaping.

use crate::FontFace;

/// TeX atom class. Determines the spacing inserted between atoms and where
/// scripts attach to large operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AtomKind {
    Ord,
    Op,
    Bin,
    Rel,
    Open,
    Close,
    Punct,
}

/// A symbol produced by a TeX command.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SymDef {
    pub ch: char,
    pub kind: AtomKind,
    pub italic: bool,
    /// Width in em, used for glyphs whose AFM width is meaningless (large ops).
    pub width_em: Option<f64>,
}

const fn sym(ch: char, kind: AtomKind, italic: bool) -> SymDef {
    SymDef {
        ch,
        kind,
        italic,
        width_em: None,
    }
}

const fn wide(ch: char, kind: AtomKind, width_em: f64) -> SymDef {
    SymDef {
        ch,
        kind,
        italic: false,
        width_em: Some(width_em),
    }
}

/// Look up a symbol command (without the leading backslash).
#[allow(clippy::too_many_lines)]
pub(crate) fn command(name: &str) -> Option<SymDef> {
    use AtomKind::{Bin, Ord, Rel};
    Some(match name {
        // Lower-case Greek: italic by convention.
        "alpha" => sym('α', Ord, true),
        "beta" => sym('β', Ord, true),
        "gamma" => sym('γ', Ord, true),
        "delta" => sym('δ', Ord, true),
        "epsilon" => sym('ϵ', Ord, true),
        "varepsilon" => sym('ε', Ord, true),
        "zeta" => sym('ζ', Ord, true),
        "eta" => sym('η', Ord, true),
        "theta" => sym('θ', Ord, true),
        "vartheta" => sym('ϑ', Ord, true),
        "iota" => sym('ι', Ord, true),
        "kappa" => sym('κ', Ord, true),
        "lambda" => sym('λ', Ord, true),
        "mu" => sym('μ', Ord, true),
        "nu" => sym('ν', Ord, true),
        "xi" => sym('ξ', Ord, true),
        "omicron" => sym('ο', Ord, true),
        "pi" => sym('π', Ord, true),
        "varpi" => sym('ϖ', Ord, true),
        "rho" => sym('ρ', Ord, true),
        "varrho" => sym('ϱ', Ord, true),
        "sigma" => sym('σ', Ord, true),
        "varsigma" => sym('ς', Ord, true),
        "tau" => sym('τ', Ord, true),
        "upsilon" => sym('υ', Ord, true),
        "phi" => sym('ϕ', Ord, true),
        "varphi" => sym('φ', Ord, true),
        "chi" => sym('χ', Ord, true),
        "psi" => sym('ψ', Ord, true),
        "omega" => sym('ω', Ord, true),
        // Upper-case Greek: upright by convention.
        "Gamma" => sym('Γ', Ord, false),
        "Delta" => sym('Δ', Ord, false),
        "Theta" => sym('Θ', Ord, false),
        "Lambda" => sym('Λ', Ord, false),
        "Xi" => sym('Ξ', Ord, false),
        "Pi" => sym('Π', Ord, false),
        "Sigma" => sym('Σ', Ord, false),
        "Upsilon" => sym('Υ', Ord, false),
        "Phi" => sym('Φ', Ord, false),
        "Psi" => sym('Ψ', Ord, false),
        "Omega" => sym('Ω', Ord, false),
        // Operators.
        "pm" => sym('±', Bin, false),
        "mp" => sym('∓', Bin, false),
        "times" => sym('×', Bin, false),
        "div" => sym('÷', Bin, false),
        "cdot" => sym('·', Bin, false),
        "ast" => sym('∗', Bin, false),
        "star" => sym('⋆', Bin, false),
        "circ" => sym('∘', Bin, false),
        "bullet" => sym('•', Bin, false),
        "oplus" => sym('⊕', Bin, false),
        "otimes" => sym('⊗', Bin, false),
        "cup" => sym('∪', Bin, false),
        "cap" => sym('∩', Bin, false),
        // Relations.
        "le" | "leq" => sym('≤', Rel, false),
        "ge" | "geq" => sym('≥', Rel, false),
        "ne" | "neq" => sym('≠', Rel, false),
        "approx" => sym('≈', Rel, false),
        "equiv" => sym('≡', Rel, false),
        "sim" => sym('∼', Rel, false),
        "simeq" => sym('≃', Rel, false),
        "propto" => sym('∝', Rel, false),
        "ll" => sym('≪', Rel, false),
        "gg" => sym('≫', Rel, false),
        "in" => sym('∈', Rel, false),
        "notin" => sym('∉', Rel, false),
        "subset" => sym('⊂', Rel, false),
        "supset" => sym('⊃', Rel, false),
        "to" | "rightarrow" => sym('→', Rel, false),
        "leftarrow" => sym('←', Rel, false),
        "leftrightarrow" => sym('↔', Rel, false),
        "Rightarrow" => sym('⇒', Rel, false),
        "mapsto" => sym('↦', Rel, false),
        // Ordinary symbols.
        "infty" => sym('∞', Ord, false),
        "partial" => sym('∂', Ord, true),
        "nabla" => sym('∇', Ord, false),
        "ell" => sym('ℓ', Ord, true),
        "hbar" => sym('ℏ', Ord, false),
        "Re" => sym('ℜ', Ord, false),
        "Im" => sym('ℑ', Ord, false),
        "aleph" => sym('ℵ', Ord, false),
        "emptyset" => sym('∅', Ord, false),
        "forall" => sym('∀', Ord, false),
        "exists" => sym('∃', Ord, false),
        "neg" => sym('¬', Ord, false),
        "angle" => sym('∠', Ord, false),
        "prime" => sym('′', Ord, false),
        "degree" => sym('°', Ord, false),
        "ldots" | "dots" => sym('…', Ord, false),
        "cdots" => sym('⋯', Ord, false),
        // Large operators.
        "sum" => wide('∑', AtomKind::Op, 0.95),
        "prod" => wide('∏', AtomKind::Op, 0.95),
        "coprod" => wide('∐', AtomKind::Op, 0.95),
        "int" => wide('∫', AtomKind::Op, 0.55),
        "iint" => wide('∬', AtomKind::Op, 0.75),
        "oint" => wide('∮', AtomKind::Op, 0.55),
        // Delimiters.
        "langle" => sym('⟨', AtomKind::Open, false),
        "rangle" => sym('⟩', AtomKind::Close, false),
        "lvert" => sym('|', AtomKind::Open, false),
        "rvert" => sym('|', AtomKind::Close, false),
        "lVert" => sym('‖', AtomKind::Open, false),
        "rVert" => sym('‖', AtomKind::Close, false),
        "lfloor" => sym('⌊', AtomKind::Open, false),
        "rfloor" => sym('⌋', AtomKind::Close, false),
        "lceil" => sym('⌈', AtomKind::Open, false),
        "rceil" => sym('⌉', AtomKind::Close, false),
        _ => return None,
    })
}

/// Atom class of a literal character.
pub(crate) fn class_of(ch: char) -> AtomKind {
    use AtomKind::{Bin, Close, Op, Open, Ord, Punct, Rel};
    match ch {
        '+' | '-' | '±' | '∓' | '×' | '÷' | '·' | '*' | '∗' | '∪' | '∩' => Bin,
        '=' | '<' | '>' | '≤' | '≥' | '≠' | '≈' | '≡' | '∼' | '∝' | '→' | '←' | '↔' | '⇒' | '∈'
        | '∉' | '⊂' | '⊃' => Rel,
        '(' | '[' | '⟨' | '⌊' | '⌈' => Open,
        ')' | ']' | '⟩' | '⌋' | '⌉' => Close,
        ',' | ';' => Punct,
        '∑' | '∏' | '∐' | '∫' | '∬' | '∮' => Op,
        _ => Ord,
    }
}

/// Vertical metrics of a face, in em.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Metrics {
    pub ascent: f64,
    pub descent: f64,
}

/// Metrics for a face (Adobe base-14 values).
pub(crate) const fn metrics(face: FontFace) -> Metrics {
    match face {
        FontFace::Serif => Metrics {
            ascent: 0.683,
            descent: 0.217,
        },
        FontFace::SansSerif => Metrics {
            ascent: 0.718,
            descent: 0.207,
        },
        FontFace::Mono => Metrics {
            ascent: 0.629,
            descent: 0.157,
        },
    }
}

/// Advance width of a character, in em.
pub(crate) fn em_width(ch: char, face: FontFace, bold: bool) -> f64 {
    let base = if ch.is_ascii() {
        match face {
            FontFace::Serif => f64::from(times_width(ch)) / 1000.0,
            FontFace::SansSerif => f64::from(helvetica_width(ch)) / 1000.0,
            FontFace::Mono => 0.600,
        }
    } else {
        symbol_width(ch)
    };
    if bold { base * 1.03 } else { base }
}

/// Estimated width of a non-ASCII glyph, in em.
fn symbol_width(ch: char) -> f64 {
    if ('\u{03B1}'..='\u{03C9}').contains(&ch) {
        return 0.52;
    }
    if ('\u{0391}'..='\u{03A9}').contains(&ch) {
        return 0.68;
    }
    match ch {
        '∑' | '∏' | '∐' => 0.95,
        '∫' | '∬' | '∮' => 0.55,
        '√' => 0.90,
        '∞' => 0.78,
        '≤' | '≥' | '≠' | '≈' | '≡' | '∼' | '≃' => 0.62,
        '±' | '∓' => 0.62,
        '∂' | '∇' => 0.52,
        '·' | '⋅' => 0.28,
        '−' => 0.56,
        '×' | '÷' => 0.56,
        '→' | '←' | '↔' | '⇒' | '↦' => 0.80,
        '…' | '⋯' => 1.00,
        '°' => 0.40,
        'ℓ' | 'ℏ' | 'ℜ' | 'ℑ' => 0.60,
        '⟨' | '⟩' | '⌊' | '⌋' | '⌈' | '⌉' => 0.45,
        _ => 0.55,
    }
}

/// Times-Roman advance widths (units per 1000 em).
fn times_width(ch: char) -> u16 {
    match ch {
        ' ' => 250,
        '!' => 333,
        '"' => 408,
        '#' => 500,
        '$' => 500,
        '%' => 833,
        '&' => 778,
        '\'' => 180,
        '(' => 333,
        ')' => 333,
        '*' => 500,
        '+' => 564,
        ',' => 250,
        '-' => 333,
        '.' => 250,
        '/' => 278,
        '0'..='9' => 500,
        ':' => 278,
        ';' => 278,
        '<' => 564,
        '=' => 564,
        '>' => 564,
        '?' => 444,
        '@' => 921,
        'A' => 722,
        'B' => 667,
        'C' => 667,
        'D' => 722,
        'E' => 611,
        'F' => 556,
        'G' => 722,
        'H' => 722,
        'I' => 333,
        'J' => 389,
        'K' => 722,
        'L' => 611,
        'M' => 889,
        'N' => 722,
        'O' => 722,
        'P' => 556,
        'Q' => 722,
        'R' => 667,
        'S' => 556,
        'T' => 611,
        'U' => 722,
        'V' => 722,
        'W' => 944,
        'X' => 722,
        'Y' => 722,
        'Z' => 611,
        '[' => 333,
        '\\' => 278,
        ']' => 333,
        '^' => 469,
        '_' => 500,
        '`' => 333,
        'a' => 444,
        'b' => 500,
        'c' => 444,
        'd' => 500,
        'e' => 444,
        'f' => 333,
        'g' => 500,
        'h' => 500,
        'i' => 278,
        'j' => 278,
        'k' => 500,
        'l' => 278,
        'm' => 778,
        'n' => 500,
        'o' => 500,
        'p' => 500,
        'q' => 500,
        'r' => 333,
        's' => 389,
        't' => 278,
        'u' => 500,
        'v' => 500,
        'w' => 722,
        'x' => 500,
        'y' => 500,
        'z' => 444,
        '{' => 480,
        '|' => 200,
        '}' => 480,
        '~' => 541,
        _ => 500,
    }
}

/// Helvetica advance widths (units per 1000 em).
fn helvetica_width(ch: char) -> u16 {
    match ch {
        ' ' => 278,
        '!' => 278,
        '"' => 355,
        '#' => 556,
        '$' => 556,
        '%' => 889,
        '&' => 667,
        '\'' => 191,
        '(' => 333,
        ')' => 333,
        '*' => 389,
        '+' => 584,
        ',' => 278,
        '-' => 333,
        '.' => 278,
        '/' => 278,
        '0'..='9' => 556,
        ':' => 278,
        ';' => 278,
        '<' => 584,
        '=' => 584,
        '>' => 584,
        '?' => 556,
        '@' => 1015,
        'A' => 667,
        'B' => 667,
        'C' => 722,
        'D' => 722,
        'E' => 667,
        'F' => 611,
        'G' => 778,
        'H' => 722,
        'I' => 278,
        'J' => 500,
        'K' => 667,
        'L' => 556,
        'M' => 833,
        'N' => 722,
        'O' => 778,
        'P' => 667,
        'Q' => 778,
        'R' => 722,
        'S' => 667,
        'T' => 611,
        'U' => 722,
        'V' => 667,
        'W' => 944,
        'X' => 667,
        'Y' => 667,
        'Z' => 611,
        '[' => 278,
        '\\' => 278,
        ']' => 278,
        '^' => 469,
        '_' => 556,
        '`' => 333,
        'a' => 556,
        'b' => 556,
        'c' => 500,
        'd' => 556,
        'e' => 556,
        'f' => 278,
        'g' => 556,
        'h' => 556,
        'i' => 222,
        'j' => 222,
        'k' => 500,
        'l' => 222,
        'm' => 833,
        'n' => 556,
        'o' => 556,
        'p' => 556,
        'q' => 556,
        'r' => 333,
        's' => 500,
        't' => 278,
        'u' => 556,
        'v' => 500,
        'w' => 722,
        'x' => 500,
        'y' => 500,
        'z' => 500,
        '{' => 334,
        '|' => 260,
        '}' => 334,
        '~' => 584,
        _ => 556,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_widths_match_afm() {
        // "Hello" = H722 + e444 + l278 + l278 + o500 = 2222/1000 em.
        let sum: u16 = "Hello".chars().map(times_width).sum();
        assert_eq!(sum, 2222);
    }

    #[test]
    fn monospace_is_uniform() {
        for ch in ['a', 'W', '.', ' '] {
            assert!((em_width(ch, FontFace::Mono, false) - 0.6).abs() < 1e-12);
        }
    }

    #[test]
    fn classes_are_tex_like() {
        assert_eq!(class_of('+'), AtomKind::Bin);
        assert_eq!(class_of('='), AtomKind::Rel);
        assert_eq!(class_of('('), AtomKind::Open);
        assert_eq!(class_of('x'), AtomKind::Ord);
    }

    #[test]
    fn commands_resolve() {
        assert_eq!(command("alpha").map(|s| s.ch), Some('α'));
        assert_eq!(command("sum").map(|s| s.kind), Some(AtomKind::Op));
        assert!(command("notacommand").is_none());
    }
}
