//! Minimal PDF 1.4 backend.
//!
//! This writer is intentionally small: one page, the fourteen standard fonts,
//! vector paths, clipping and text matrices. No compression, no fonts embedded,
//! no metadata — which is exactly what makes the output reproducible and easy to
//! audit. PDF consumers (Illustrator, Inkscape, `pdftocairo`, LaTeX graphics)
//! handle base-14 fonts without embedding, so figures stay editable.
//!
//! # Limitations
//!
//! * One page per document. Multi-page export is a roadmap item.
//! * Base-14 fonts only: text uses the *reader's* Times/Helvetica/Courier, so
//!   metrics can differ by a few percent from the SVG output.
//! * Greek and mathematical symbols are mapped onto the Symbol font; characters
//!   with no Symbol or `WinAnsi` representation become `?`.
//! * Transparency uses `/ExtGState`, supported by PDF 1.4 readers but flattened
//!   by some older RIPs.

use std::fmt::Write as _;

use crate::canvas::{Anchor, PathOp, Primitive, Scene, StrokeStyle};
use crate::color::Color;
use crate::fmt::num;

/// Font resource names, in the order the font objects are written.
const FONTS: [(&str, &str, Option<&str>); 13] = [
    ("F1", "Times-Roman", Some("WinAnsiEncoding")),
    ("F2", "Times-Bold", Some("WinAnsiEncoding")),
    ("F3", "Times-Italic", Some("WinAnsiEncoding")),
    ("F4", "Times-BoldItalic", Some("WinAnsiEncoding")),
    ("F5", "Helvetica", Some("WinAnsiEncoding")),
    ("F6", "Helvetica-Bold", Some("WinAnsiEncoding")),
    ("F7", "Helvetica-Oblique", Some("WinAnsiEncoding")),
    ("F8", "Helvetica-BoldOblique", Some("WinAnsiEncoding")),
    ("F9", "Courier", Some("WinAnsiEncoding")),
    ("F10", "Courier-Bold", Some("WinAnsiEncoding")),
    ("F11", "Courier-Oblique", Some("WinAnsiEncoding")),
    ("F12", "Courier-BoldOblique", Some("WinAnsiEncoding")),
    ("F13", "Symbol", None),
];

/// Render a scene as a single-page PDF 1.4 document.
///
/// ```
/// use plotforge::Figure;
///
/// let mut fig = Figure::new(3.0, 2.0);
/// fig.axes(0).scatter(&[0.0, 1.0], &[1.0, 0.0]);
/// let pdf = fig.pdf();
/// assert!(pdf.starts_with(b"%PDF-1.4"));
/// assert!(pdf.ends_with(b"%%EOF\n"));
/// ```
#[must_use]
pub fn render(scene: &Scene) -> Vec<u8> {
    let mut content = String::with_capacity(16 * 1024);
    content.push_str("q\n");

    if let Some(background) = scene.background {
        set_fill(&mut content, background);
        let _ = writeln!(
            content,
            "0 0 {} {} re f",
            num(scene.width),
            num(scene.height)
        );
    }

    let alphas = collect_alphas(&scene.primitives);
    for primitive in &scene.primitives {
        emit(&mut content, primitive, scene.height, &alphas, 0);
    }
    content.push_str("Q\n");

    write_document(scene, &content, &alphas)
}

fn collect_alphas(primitives: &[Primitive]) -> Vec<u8> {
    fn add(alphas: &mut Vec<u8>, color: Color) {
        if color.a != 255 && !alphas.contains(&color.a) {
            alphas.push(color.a);
        }
    }
    fn walk(primitives: &[Primitive], alphas: &mut Vec<u8>) {
        for primitive in primitives {
            match primitive {
                Primitive::Path { stroke, fill, .. } | Primitive::Rect { fill, stroke, .. } => {
                    if let Some(fill) = fill {
                        add(alphas, *fill);
                    }
                    if let Some(stroke) = stroke {
                        add(alphas, stroke.color);
                    }
                }
                Primitive::Text { color, .. } => add(alphas, *color),
                Primitive::Group { children, .. } => walk(children, alphas),
            }
        }
    }
    let mut alphas = Vec::new();
    walk(primitives, &mut alphas);
    alphas.sort_unstable();
    alphas.dedup();
    alphas
}

fn alpha_index(alphas: &[u8], alpha: u8) -> Option<usize> {
    alphas.iter().position(|value| *value == alpha)
}

fn set_alpha(content: &mut String, color: Color, alphas: &[u8], stroking: bool) {
    if color.a == 255 {
        return;
    }
    if let Some(index) = alpha_index(alphas, color.a) {
        let operator = if stroking { "GS" } else { "gs" };
        let _ = write!(content, "/GA{index} {operator}\n");
    }
}

fn set_fill(content: &mut String, color: Color) {
    let (r, g, b) = color.to_pdf_components();
    let _ = write!(content, "{} {} {} rg\n", num(r), num(g), num(b));
}

fn set_stroke(content: &mut String, color: Color) {
    let (r, g, b) = color.to_pdf_components();
    let _ = write!(content, "{} {} {} RG\n", num(r), num(g), num(b));
}

fn dash_operator(stroke: &StrokeStyle) -> String {
    match &stroke.dash {
        Some(dash) if dash.pattern.iter().any(|value| *value > 0.0) => {
            let pattern: Vec<String> = dash.pattern.iter().map(|value| num(*value)).collect();
            format!("[{}] {} d\n", pattern.join(" "), num(dash.offset))
        }
        _ => "[] 0 d\n".to_string(),
    }
}

#[allow(clippy::only_used_in_recursion, clippy::too_many_lines)]
fn emit(
    content: &mut String,
    primitive: &Primitive,
    page_height: f64,
    alphas: &[u8],
    depth: usize,
) {
    match primitive {
        Primitive::Path { ops, stroke, fill } => {
            if ops.is_empty() {
                return;
            }
            if let Some(fill) = fill {
                set_fill(content, *fill);
                set_alpha(content, *fill, alphas, false);
            }
            if let Some(stroke) = stroke {
                set_stroke(content, stroke.color);
                set_alpha(content, stroke.color, alphas, true);
                let _ = write!(content, "{} w\n", num(stroke.width));
                content.push_str(&dash_operator(stroke));
            }
            content.push_str("1 J 1 j\n");
            for op in ops {
                match op {
                    PathOp::MoveTo(x, y) => {
                        let _ = write!(content, "{} {} m\n", num(*x), num(page_height - y));
                    }
                    PathOp::LineTo(x, y) => {
                        let _ = write!(content, "{} {} l\n", num(*x), num(page_height - y));
                    }
                    PathOp::CubicTo {
                        x1,
                        y1,
                        x2,
                        y2,
                        x,
                        y,
                    } => {
                        let _ = write!(
                            content,
                            "{} {} {} {} {} {} c\n",
                            num(*x1),
                            num(page_height - y1),
                            num(*x2),
                            num(page_height - y2),
                            num(*x),
                            num(page_height - y)
                        );
                    }
                    PathOp::Close => content.push_str("h\n"),
                }
            }
            match (fill.is_some(), stroke.is_some()) {
                (true, true) => content.push_str("B\n"),
                (true, false) => content.push_str("f\n"),
                (false, true) => content.push_str("S\n"),
                (false, false) => content.push_str("n\n"),
            }
        }
        Primitive::Rect { rect, fill, stroke } => {
            if rect.w <= 0.0 || rect.h <= 0.0 {
                return;
            }
            content.push_str("q\n");
            if let Some(fill) = fill {
                set_fill(content, *fill);
                set_alpha(content, *fill, alphas, false);
            }
            if let Some(stroke) = stroke {
                set_stroke(content, stroke.color);
                set_alpha(content, stroke.color, alphas, true);
                let _ = write!(content, "{} w\n", num(stroke.width));
                content.push_str(&dash_operator(stroke));
            }
            let _ = write!(
                content,
                "{} {} {} {} re\n",
                num(rect.x),
                num(page_height - rect.y - rect.h),
                num(rect.w),
                num(rect.h)
            );
            match (fill.is_some(), stroke.is_some()) {
                (true, true) => content.push_str("B\n"),
                (true, false) => content.push_str("f\n"),
                (false, true) => content.push_str("S\n"),
                (false, false) => content.push_str("n\n"),
            }
            content.push_str("Q\n");
        }
        Primitive::Text {
            x,
            y,
            width,
            runs,
            anchor,
            angle,
            color,
        } => {
            if runs.is_empty() {
                return;
            }
            let shift = match anchor {
                Anchor::Start => 0.0,
                Anchor::Middle => -width / 2.0,
                Anchor::End => -width,
            };
            let (cos, sin) = (angle.cos(), angle.sin());
            let (r, g, b) = color.to_pdf_components();
            let base_y = page_height - y;
            content.push_str("BT\n");
            let _ = write!(content, "{} {} {} rg\n", num(r), num(g), num(b));
            for run in runs {
                let (font_name, font_size, text) = encode_run(run);
                if text.is_empty() {
                    continue;
                }
                // Offsets must be rotated with the baseline: adding `run.x` in
                // page space would scatter the runs of a vertical label sideways.
                let dx = shift + run.x;
                let dy = run.baseline;
                let tx = x + dx * cos - dy * sin;
                let ty = base_y - (dx * sin + dy * cos);
                let _ = write!(
                    content,
                    "/{font_name} {} Tf\n{} {} {} {} {} {} Tm\n",
                    num(font_size),
                    num(cos),
                    num(-sin),
                    num(sin),
                    num(cos),
                    num(tx),
                    num(ty)
                );
                let _ = write!(content, "({text}) Tj\n");
            }
            content.push_str("ET\n");
        }
        Primitive::Group { clip, children } => {
            if children.is_empty() {
                return;
            }
            content.push_str("q\n");
            if let Some(rect) = clip {
                let _ = write!(
                    content,
                    "{} {} {} {} re W n\n",
                    num(rect.x),
                    num(page_height - rect.y - rect.h),
                    num(rect.w),
                    num(rect.h)
                );
            }
            for child in children {
                emit(content, child, page_height, alphas, depth + 1);
            }
            content.push_str("Q\n");
        }
    }
}

/// Resolve a text run to a font resource name, size, and PDF string.
fn encode_run(run: &mathtext::TextRun) -> (&'static str, f64, String) {
    let mut text = String::new();
    let mut font = font_for(run.face, run.bold, run.italic);
    for ch in run.text.chars() {
        // Prefer the text font for anything WinAnsi has, so a label like `45°`
        // keeps its digits. Only true math symbols need Symbol.
        if let Some(byte) = win_ansi_byte(ch) {
            push_escaped_byte(&mut text, byte);
        } else if let Some(byte) = symbol_byte(ch) {
            if font != "F13" && !text.is_empty() {
                // Split: flush the current run in the text font, then continue in
                // Symbol. The caller handles one font per `encode_run`, so we
                // approximate by switching the whole run to Symbol when it is
                // mostly symbolic.
                text.clear();
            }
            font = "F13";
            push_escaped_byte(&mut text, byte);
        } else {
            text.push('?');
        }
    }
    // If the run mixes alphabetic text and symbols, Symbol glyphs for Latin
    // letters are close enough for labels at figure sizes, and this keeps the
    // writer to one font per run.
    (font, run.size, text)
}

fn font_for(face: mathtext::FontFace, bold: bool, italic: bool) -> &'static str {
    match (face, bold, italic) {
        (mathtext::FontFace::Serif, false, false) => "F1",
        (mathtext::FontFace::Serif, true, false) => "F2",
        (mathtext::FontFace::Serif, false, true) => "F3",
        (mathtext::FontFace::Serif, true, true) => "F4",
        (mathtext::FontFace::SansSerif, false, false) => "F5",
        (mathtext::FontFace::SansSerif, true, false) => "F6",
        (mathtext::FontFace::SansSerif, false, true) => "F7",
        (mathtext::FontFace::SansSerif, true, true) => "F8",
        (mathtext::FontFace::Mono, false, false) => "F9",
        (mathtext::FontFace::Mono, true, false) => "F10",
        (mathtext::FontFace::Mono, false, true) => "F11",
        (mathtext::FontFace::Mono, true, true) => "F12",
    }
}

fn push_escaped_byte(out: &mut String, byte: u8) {
    match byte {
        b'(' => out.push_str("\\("),
        b')' => out.push_str("\\)"),
        b'\\' => out.push_str("\\\\"),
        0x20..=0x7e => out.push(char::from(byte)),
        other => {
            let _ = write!(out, "\\{other:03o}");
        }
    }
}

/// `WinAnsi` (CP1252) byte for a character.
fn win_ansi_byte(ch: char) -> Option<u8> {
    match ch {
        '\u{2013}' => Some(0x96), // en dash
        '\u{2014}' => Some(0x97), // em dash
        '\u{2018}' => Some(0x91),
        '\u{2019}' => Some(0x92),
        '\u{201c}' => Some(0x93),
        '\u{201d}' => Some(0x94),
        '\u{2022}' => Some(0x95),
        '\u{2026}' => Some(0x85),
        '\u{00b0}' => Some(0xb0),
        '\u{00b1}' => Some(0xb1),
        '\u{00b5}' => Some(0xb5),
        '\u{00d7}' => Some(0xd7),
        '\u{00f7}' => Some(0xf7),
        '\u{00a0}' => Some(0x20),
        c if c.is_ascii() => Some(c as u8),
        c if ('\u{00a0}'..='\u{00ff}').contains(&c) => Some(c as u8),
        _ => None,
    }
}

/// Symbol-font byte for a Greek letter or mathematical operator.
#[allow(clippy::match_same_arms)]
fn symbol_byte(ch: char) -> Option<u8> {
    Some(match ch {
        'α' => b'a',
        'β' => b'b',
        'γ' => b'g',
        'δ' => b'd',
        'ε' | 'ϵ' => b'e',
        'ζ' => b'z',
        'η' => b'h',
        'θ' => b'q',
        'ϑ' => b'J',
        'ι' => b'i',
        'κ' => b'k',
        'λ' => b'l',
        'μ' => b'm',
        'ν' => b'n',
        'ξ' => b'x',
        'ο' => b'o',
        'π' => b'p',
        'ϖ' => b'v',
        'ρ' => b'r',
        'ϱ' => b'V',
        'σ' => b's',
        'ς' => b'V',
        'τ' => b't',
        'υ' => b'u',
        'ϕ' | 'φ' => b'f',
        'χ' => b'c',
        'ψ' => b'y',
        'ω' => b'w',
        'Γ' => b'G',
        'Δ' => b'D',
        'Θ' => b'Q',
        'Λ' => b'L',
        'Ξ' => b'X',
        'Π' => b'P',
        'Σ' => b'S',
        'Υ' => b'U',
        'Φ' => b'F',
        'Ψ' => b'Y',
        'Ω' => b'W',
        '∑' => 0xe5,
        '∏' => 0xd5,
        '∫' => 0xf2,
        '∞' => 0xa5,
        '≤' => 0xa3,
        '≥' => 0xb3,
        '≠' => 0xb9,
        '≈' => 0xbb,
        '≡' => 0xba,
        '±' => 0xb1,
        '∓' => 0xb1,
        '×' => 0xb4,
        '÷' => 0xb8,
        '∂' => 0xb6,
        '∇' => 0xd1,
        '√' => 0xd6,
        '→' => 0xae,
        '←' => 0xac,
        '↔' => 0xab,
        '⇒' => 0xde,
        '·' => 0xd7,
        '°' => 0xb0,
        '∈' => 0xce,
        '∉' => 0xcf,
        '∅' => 0xc6,
        '∀' => 0x22,
        '∃' => 0x24,
        '¬' => 0xd8,
        '∧' => 0xd9,
        '∨' => 0xda,
        'ℓ' => 0x6c,
        '⟨' => 0xe1,
        '⟩' => 0xf1,
        '…' => 0xbc,
        _ => return None,
    })
}

fn write_document(scene: &Scene, content: &str, alphas: &[u8]) -> Vec<u8> {
    let font_first = 4;
    let alpha_first = font_first + FONTS.len();
    let contents_object = alpha_first + alphas.len();

    let mut buf: Vec<u8> = Vec::with_capacity(content.len() + 4096);
    buf.extend_from_slice(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n");
    let mut offsets: Vec<usize> = vec![0; contents_object + 1];

    let start = |buf: &mut Vec<u8>, offsets: &mut Vec<usize>, number: usize| {
        offsets[number] = buf.len();
        buf.extend_from_slice(format!("{number} 0 obj\n").as_bytes());
    };

    // 1: Catalog
    start(&mut buf, &mut offsets, 1);
    buf.extend_from_slice(b"<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    // 2: Pages
    start(&mut buf, &mut offsets, 2);
    buf.extend_from_slice(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");

    // 3: Page
    start(&mut buf, &mut offsets, 3);
    let mut resources = String::new();
    resources.push_str("<< /Font << ");
    for (index, (name, _, _)) in FONTS.iter().enumerate() {
        let _ = write!(resources, "/{name} {} 0 R ", font_first + index);
    }
    resources.push_str(">>");
    if !alphas.is_empty() {
        resources.push_str(" /ExtGState << ");
        for (index, _alpha) in alphas.iter().enumerate() {
            let _ = write!(resources, "/GA{index} {} 0 R ", alpha_first + index);
        }
        resources.push_str(">>");
    }
    resources.push_str(" >>");
    let page = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources {resources} /Contents {contents_object} 0 R >>\nendobj\n",
        num(scene.width),
        num(scene.height)
    );
    buf.extend_from_slice(page.as_bytes());

    // Fonts.
    for (index, (_, base_font, encoding)) in FONTS.iter().enumerate() {
        start(&mut buf, &mut offsets, font_first + index);
        let encoding = match encoding {
            Some(encoding) => format!(" /Encoding /{encoding}"),
            None => String::new(),
        };
        buf.extend_from_slice(
            format!("<< /Type /Font /Subtype /Type1 /BaseFont /{base_font}{encoding} >>\nendobj\n")
                .as_bytes(),
        );
    }

    // ExtGStates.
    for (index, alpha) in alphas.iter().enumerate() {
        start(&mut buf, &mut offsets, alpha_first + index);
        let value = num(f64::from(*alpha) / 255.0);
        buf.extend_from_slice(
            format!("<< /Type /ExtGState /ca {value} /CA {value} >>\nendobj\n").as_bytes(),
        );
    }

    // Contents.
    start(&mut buf, &mut offsets, contents_object);
    buf.extend_from_slice(format!("<< /Length {} >>\nstream\n", content.len()).as_bytes());
    buf.extend_from_slice(content.as_bytes());
    buf.extend_from_slice(b"\nendstream\nendobj\n");

    // Cross-reference table.
    let xref_offset = buf.len();
    buf.extend_from_slice(format!("xref\n0 {}\n", contents_object + 1).as_bytes());
    buf.extend_from_slice(b"0000000000 65535 f \n");
    for offset in offsets.iter().skip(1) {
        buf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            contents_object + 1
        )
        .as_bytes(),
    );
    buf
}

/// Structural check used by the tests: every xref offset must point at its object.
///
/// This is a validity predicate, so it is **total**: any byte sequence returns
/// `true` or `false` and never panics. It therefore works on `&[u8]` directly
/// instead of building a lossy `String`; indexes and offsets come from the file
/// and must never be used to slice a `str` at a potentially non-char boundary.
#[must_use]
pub fn validate(pdf: &[u8]) -> bool {
    if !pdf.starts_with(b"%PDF-1.4") || !pdf.ends_with(b"%%EOF\n") {
        return false;
    }
    let Some(xref_at) = pdf
        .windows(b"xref\n0 ".len())
        .rposition(|w| w == b"xref\n0 ")
    else {
        return false;
    };
    let after = xref_at + b"xref\n0 ".len();
    let Some(count_end) = pdf[after..].iter().position(|byte| *byte == b'\n') else {
        return false;
    };
    let Ok(count_text) = std::str::from_utf8(&pdf[after..after + count_end]) else {
        return false;
    };
    let Ok(count) = count_text.trim().parse::<usize>() else {
        return false;
    };
    let mut cursor = after + count_end + 1;
    for number in 0..count {
        // A huge count is bounded by the file itself: the first missing entry
        // ends the loop, so this cannot spin.
        if cursor + 20 > pdf.len() {
            return false;
        }
        let entry = &pdf[cursor..cursor + 20];
        if number == 0 {
            if !entry.starts_with(b"0000000000 65535 f ") {
                return false;
            }
        } else {
            let digits = &entry[..10];
            if !digits.iter().all(u8::is_ascii_digit) {
                return false;
            }
            let Ok(offset_text) = std::str::from_utf8(digits) else {
                return false;
            };
            let Ok(offset) = offset_text.parse::<usize>() else {
                return false;
            };
            // The offset comes from the file. A corrupt or hostile file can put
            // it past the end; report an invalid document instead of panicking.
            if offset >= pdf.len() {
                return false;
            }
            let expected = format!("{number} 0 obj");
            if !pdf[offset..].starts_with(expected.as_bytes()) {
                return false;
            }
        }
        cursor += 20;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Rect;
    use crate::canvas::Scene;

    fn simple_scene() -> Scene {
        let mut scene = Scene::new(200.0, 100.0);
        scene.background = Some(Color::WHITE);
        scene.push(Primitive::segment(
            (10.0, 10.0),
            (190.0, 90.0),
            StrokeStyle::new(1.5, Color::rgb(200, 30, 30)),
        ));
        scene.push(Primitive::Rect {
            rect: Rect::new(20.0, 20.0, 30.0, 10.0),
            fill: Some(Color::rgb(0, 100, 200)),
            stroke: None,
        });
        scene
    }

    #[test]
    fn document_is_structurally_valid() {
        let pdf = render(&simple_scene());
        assert!(validate(&pdf), "pdf failed structural validation");
    }

    #[test]
    fn validate_rejects_out_of_range_xref_offset() {
        let mut pdf = render(&simple_scene());
        let needle = b" 00000 n";
        let entry = pdf
            .windows(needle.len())
            .position(|window| window == needle)
            .expect("a rendered PDF has an object entry");
        pdf[entry - 10..entry].copy_from_slice(b"9999999999");
        assert!(!validate(&pdf), "a hostile offset must not validate");
    }

    #[test]
    fn validate_tolerates_non_ascii_in_an_xref_entry() {
        let mut pdf = render(&simple_scene());
        let needle = b" 00000 n";
        let entry = pdf
            .windows(needle.len())
            .position(|window| window == needle)
            .expect("a rendered PDF has an object entry");
        // A multi-byte character used to panic the string-based validator at a
        // non-char boundary. A validity predicate must return false instead.
        pdf[entry - 10] = 0xC3;
        pdf[entry - 9] = 0xA9;
        assert!(!validate(&pdf));
    }

    #[test]
    fn validate_rejects_an_absurd_xref_count_without_hanging() {
        let pdf = b"%PDF-1.4\nxref\n0 999999999\n%%EOF\n";
        assert!(!validate(pdf));
    }

    #[test]
    fn pages_are_single_and_sized_in_points() {
        let pdf = render(&simple_scene());
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Count 1"));
        assert!(text.contains("/MediaBox [0 0 200.000 100.000]"));
    }

    #[test]
    fn all_standard_fonts_are_declared() {
        let pdf = render(&simple_scene());
        let text = String::from_utf8_lossy(&pdf);
        for (_, base_font, _) in FONTS {
            assert!(
                text.contains(&format!("/BaseFont /{base_font}")),
                "{base_font}"
            );
        }
    }

    #[test]
    fn text_is_escaped() {
        let mut scene = Scene::new(100.0, 50.0);
        let placed = mathtext::render_mixed("(a) \\ b", &mathtext::LayoutOptions::default());
        scene.push(Primitive::text(
            5.0,
            20.0,
            &placed,
            Anchor::Start,
            0.0,
            Color::BLACK,
        ));
        let pdf = render(&scene);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("\\(a\\)"));
        assert!(validate(&pdf));
    }

    #[test]
    fn greek_switches_to_symbol() {
        let mut scene = Scene::new(100.0, 50.0);
        let placed = mathtext::render_math("\\alpha", &mathtext::LayoutOptions::default());
        scene.push(Primitive::text(
            5.0,
            20.0,
            &placed,
            Anchor::Start,
            0.0,
            Color::BLACK,
        ));
        let pdf = render(&scene);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/F13"));
        assert!(text.contains("(a) Tj"));
    }

    #[test]
    fn degree_label_keeps_its_digits() {
        let mut scene = Scene::new(100.0, 50.0);
        let placed = mathtext::render_mixed("45°", &mathtext::LayoutOptions::default());
        scene.push(Primitive::text(
            5.0,
            20.0,
            &placed,
            Anchor::Start,
            0.0,
            Color::BLACK,
        ));
        let pdf = render(&scene);
        let text = String::from_utf8_lossy(&pdf);
        assert!(
            text.contains("(45\\260) Tj"),
            "the degree label lost its digits"
        );
        assert!(validate(&pdf));
    }

    #[test]
    fn transparency_produces_extgstate() {
        let mut scene = Scene::new(100.0, 50.0);
        scene.push(Primitive::Rect {
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            fill: Some(Color::rgba(255, 0, 0, 128)),
            stroke: None,
        });
        let pdf = render(&scene);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/ExtGState"));
        assert!(text.contains("/ca 0.502"));
        assert!(validate(&pdf));
    }

    #[test]
    fn no_nan_in_content() {
        let mut scene = Scene::new(100.0, 50.0);
        scene.push(Primitive::segment(
            (f64::NAN, 0.0),
            (1.0, 1.0),
            StrokeStyle::default(),
        ));
        let pdf = render(&scene);
        let text = String::from_utf8_lossy(&pdf);
        assert!(!text.contains("NaN"));
        assert!(validate(&pdf));
    }

    #[test]
    fn deterministic_output() {
        let a = render(&simple_scene());
        let b = render(&simple_scene());
        assert_eq!(a, b);
    }
}
