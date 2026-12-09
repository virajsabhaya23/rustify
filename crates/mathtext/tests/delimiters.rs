//! `\left…\right` against matplotlib's mathtext engine and TeX's coverage rule.
//!
//! matplotlib uses pre-built delimiter variants, while this crate scales the
//! base glyph. Advance widths, font sizes and absolute heights are therefore
//! not comparable. What is comparable — and what the fixture in
//! `tests/golden/delim_reference.json` records — is the **glyph sequence** and
//! the **normalised horizontal placement**: where the body starts relative to
//! the total width, and where the closing delimiter starts. The size rules are
//! checked against TeX's rule: delimiters cover the body and a one-line body
//! keeps the text size.

use mathtext::{
    FontFace, LayoutOptions, MathWarning, PlacedText, render_math, render_math_diagnosed,
};

const DELIMITERS: [&str; 7] = ["(", ")", "[", "]", "{", "}", "|"];

fn options() -> LayoutOptions {
    LayoutOptions::default()
}

fn fixture() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/delim_reference.json"
    );
    let text = std::fs::read_to_string(path).expect("read delimiter reference");
    serde_json::from_str(&text).expect("parse delimiter reference")
}

fn reference_text(case: &serde_json::Value) -> String {
    case["glyphs"]
        .as_array()
        .expect("glyphs")
        .iter()
        .map(|glyph| glyph["ch"].as_str().expect("ch"))
        .collect()
}

fn our_text(laid: &PlacedText) -> String {
    laid.runs.iter().map(|run| run.text.as_str()).collect()
}

fn is_delimiter(text: &str) -> bool {
    DELIMITERS.contains(&text)
}

fn laid(tex: &str) -> PlacedText {
    render_math(tex, &options())
}

#[test]
fn glyph_sequence_matches_matplotlib() {
    let fixture = fixture();
    for value in fixture["cases"].as_array().expect("cases") {
        let tex = value["tex"].as_str().expect("tex").trim_matches('$');
        assert_eq!(
            our_text(&laid(tex)),
            reference_text(value),
            "{tex}: glyph sequence differs"
        );
    }
}

#[test]
fn horizontal_placement_matches_matplotlib() {
    let fixture = fixture();
    for value in fixture["cases"].as_array().expect("cases") {
        let tex = value["tex"].as_str().expect("tex").trim_matches('$');
        let glyphs = value["glyphs"].as_array().expect("glyphs");
        let width = value["width"].as_f64().expect("width");
        let expected: Vec<(String, f64)> = glyphs
            .iter()
            .map(|glyph| {
                (
                    glyph["ch"].as_str().expect("ch").to_string(),
                    glyph["ox"].as_f64().expect("ox") / width,
                )
            })
            .collect();
        let Some(first_body) = expected.iter().position(|(ch, _)| !is_delimiter(ch)) else {
            continue;
        };
        if first_body == 0 {
            // No visible opening delimiter: nothing to compare on the left.
            continue;
        }
        let expected_body = expected[first_body].1;
        let expected_close = expected
            .iter()
            .rposition(|(ch, _)| is_delimiter(ch))
            .map(|index| expected[index].1)
            .expect("closing delimiter");

        let laid = laid(tex);
        let runs = &laid.runs;
        let our_body = runs
            .iter()
            .position(|run| !is_delimiter(&run.text))
            .map(|index| runs[index].x / laid.width)
            .expect("body run");
        let our_close = runs
            .iter()
            .rposition(|run| is_delimiter(&run.text))
            .map(|index| runs[index].x / laid.width)
            .expect("closing run");

        assert!(
            (our_body - expected_body).abs() <= 0.12,
            "{tex}: body starts at {our_body:.3} of the width, matplotlib {expected_body:.3}"
        );
        assert!(
            (our_close - expected_close).abs() <= 0.12,
            "{tex}: closing delimiter starts at {our_close:.3}, matplotlib {expected_close:.3}"
        );
    }
}

#[test]
fn one_line_body_keeps_the_text_size() {
    let plain = laid(r"\left( x \right)");
    let sizes: Vec<f64> = plain
        .runs
        .iter()
        .filter(|run| is_delimiter(&run.text))
        .map(|run| run.size)
        .collect();
    assert_eq!(sizes.len(), 2);
    for size in sizes {
        assert!((size - 10.0).abs() < 1e-9, "delimiter size {size}");
    }
}

#[test]
fn taller_body_grows_the_delimiter() {
    let plain = laid(r"\left( x \right)");
    let fraction = laid(r"\left( \frac{a}{b} \right)");
    let small = plain.runs[0].size;
    let large = fraction.runs[0].size;
    assert!(
        large > small * 1.2,
        "fraction delimiter {large} did not grow from {small}"
    );
    // TeX's rule: the delimiters cover the body. The delimited expression is
    // taller than the bare body.
    let body = laid(r"\frac{a}{b}");
    assert!(
        fraction.height() > body.height(),
        "delimiters must add height: {} vs {}",
        fraction.height(),
        body.height()
    );
}

#[test]
fn invisible_delimiter_draws_one_side() {
    let laid = laid(r"\left. x \right|");
    let delimiters = laid
        .runs
        .iter()
        .filter(|run| is_delimiter(&run.text))
        .count();
    assert_eq!(delimiters, 1, "one visible delimiter");
    assert!(
        laid.runs.iter().any(|run| run.text == "x"),
        "body is present"
    );
    assert!(
        !laid.runs.iter().any(|run| run.text == "("),
        "no phantom left delimiter"
    );
}

#[test]
fn nested_delimiters_grow_outward() {
    let laid = laid(r"\left( \left[ x \right] \right)");
    let sizes: Vec<f64> = laid
        .runs
        .iter()
        .filter(|run| is_delimiter(&run.text))
        .map(|run| run.size)
        .collect();
    assert_eq!(sizes.len(), 4, "{sizes:?}");
    let outer = sizes[0].max(sizes[3]);
    let inner = sizes[1].min(sizes[2]);
    assert!(
        outer >= inner,
        "outer delimiter must not be smaller: {sizes:?}"
    );
}

#[test]
fn delimiters_accept_ascii_and_commands() {
    for tex in [
        r"\left( x \right)",
        r"\left[ x \right]",
        r"\{ x \}",
        r"\left\{ x \right\}",
        r"\left| x \right|",
        r"\left\langle x \right\rangle",
    ] {
        let laid = laid(tex);
        assert!(laid.width > 0.0, "{tex} rendered empty");
        assert!(!laid.runs.is_empty(), "{tex} has no runs");
    }
}

#[test]
fn missing_right_warns_but_renders() {
    let (laid, warnings) = render_math_diagnosed(r"\left( x", &options());
    assert!(laid.width > 0.0);
    assert!(
        warnings.contains(&MathWarning::UnbalancedDelimiter),
        "{warnings:?}"
    );
}

#[test]
fn stray_right_warns() {
    let (laid, warnings) = render_math_diagnosed(r"x \right)", &options());
    assert!(laid.width > 0.0);
    assert!(
        warnings.contains(&MathWarning::UnbalancedDelimiter),
        "{warnings:?}"
    );
}

#[test]
fn delimiter_runs_are_upright_in_every_face() {
    for face in [FontFace::Serif, FontFace::SansSerif, FontFace::Mono] {
        let laid = render_math(
            r"\left( \frac{a}{b} \right)",
            &LayoutOptions {
                face,
                ..LayoutOptions::default()
            },
        );
        for run in &laid.runs {
            if is_delimiter(&run.text) {
                assert!(!run.italic, "{face:?}: delimiter must be upright");
            }
        }
    }
}
