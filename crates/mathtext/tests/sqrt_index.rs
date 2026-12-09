//! `\sqrt[n]{...}` against matplotlib's mathtext engine.
//!
//! Absolute widths are not comparable: matplotlib lays out with `DejaVu`, this
//! crate with base-14 Times/Helvetica width tables. The *ratio* of an indexed
//! radical to a plain one is dominated by the index's advance, so it is. The
//! same fixture also pins the index size, which TeX sets in scriptscript style
//! (0.7 × 0.7 of the body) and matplotlib reports as 4.9 pt on a 10 pt body.

use mathtext::{LayoutOptions, render_math};

fn fixture() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/sqrt_index_reference.json"
    );
    let text = std::fs::read_to_string(path).expect("read sqrt reference");
    serde_json::from_str(&text).expect("parse sqrt reference")
}

fn tex(case: &serde_json::Value) -> &str {
    case["tex"].as_str().expect("tex")
}

fn plain(case: &serde_json::Value) -> &str {
    tex(case).trim_matches('$')
}

#[test]
fn index_size_is_scriptscript() {
    let reference = fixture();
    let base = reference["base_size"].as_f64().expect("base size");
    let cases = reference["cases"].as_array().expect("cases");
    let indexed = cases
        .iter()
        .filter(|case| !case["index_size"].is_null())
        .collect::<Vec<_>>();
    assert_eq!(indexed.len(), 3, "three indexed cases");

    for case in indexed {
        let wanted = case["index_size"].as_f64().expect("index size");
        // matplotlib: 4.9 pt on a 10 pt body, i.e. 0.49 em.
        assert!(
            ((wanted / base) - 0.49).abs() < 1e-12,
            "matplotlib index ratio changed: {wanted} / {base}"
        );
        let laid = render_math(plain(case), &LayoutOptions::default());
        let index = laid
            .runs
            .iter()
            .find(|run| run.size < base - 1e-9)
            .unwrap_or_else(|| panic!("{}: no reduced-size index run", plain(case)));
        assert!(
            (index.size / base - 0.49).abs() < 1e-12,
            "{}: index size {} is not 0.49 em",
            plain(case),
            index.size
        );
    }
}

#[test]
fn index_widens_the_radical_like_matplotlib() {
    let reference = fixture();
    let cases = reference["cases"].as_array().expect("cases");
    let base_case = cases
        .iter()
        .find(|case| plain(case) == r"\sqrt{x}")
        .expect("plain radical case");
    let base_width = base_case["width"].as_f64().expect("width");
    let ours = render_math(r"\sqrt{x}", &LayoutOptions::default()).width;

    for case in cases {
        let other = plain(case);
        if other == r"\sqrt{x}" {
            continue;
        }
        let wanted = case["width"].as_f64().expect("width") / base_width;
        let got = render_math(other, &LayoutOptions::default()).width / ours;
        assert!(
            (got - wanted).abs() <= 0.15,
            "{other}: width ratio {got:.3} vs matplotlib {wanted:.3}"
        );
    }
}

#[test]
fn single_digit_index_does_not_move_the_radicand() {
    let plain = render_math(r"\sqrt{x}", &LayoutOptions::default());
    let indexed = render_math(r"\sqrt[3]{x}", &LayoutOptions::default());
    // matplotlib keeps both at the same advance width (15 pt at 10 pt size),
    // because a one-digit index fits the radical's left bearing.
    assert!((indexed.width - plain.width).abs() < 1e-9);

    let index = indexed
        .runs
        .iter()
        .find(|run| run.size < 9.0)
        .expect("index run");
    let body = indexed
        .runs
        .iter()
        .find(|run| run.text == "x")
        .expect("body run");
    assert_eq!(index.x, 0.0);
    assert!(index.x < body.x, "index sits to the left of the radicand");
    assert!(
        index.baseline < body.baseline,
        "index baseline is above the body baseline (y grows down)"
    );
}

#[test]
fn index_accepts_commands_and_groups() {
    let laid = render_math(r"\sqrt[n+1]{x}", &LayoutOptions::default());
    let texts: Vec<&str> = laid.runs.iter().map(|run| run.text.as_str()).collect();
    assert!(texts.contains(&"n"), "{texts:?}");
    assert!(texts.contains(&"+"), "{texts:?}");
    assert!(texts.contains(&"1"), "{texts:?}");
    assert!(texts.contains(&"x"), "{texts:?}");
    assert_eq!(laid.strokes.len(), 1);
}

#[test]
fn unterminated_index_warns_but_renders() {
    let (laid, warnings) =
        mathtext::render_math_diagnosed(r"\sqrt[3{x}", &LayoutOptions::default());
    assert!(laid.width > 0.0);
    assert!(
        warnings
            .iter()
            .any(|w| matches!(w, mathtext::MathWarning::UnbalancedBrace)),
        "unterminated index must warn: {warnings:?}"
    );
}
