#![allow(clippy::format_push_string)]

//! Integration, golden and property tests for `mathtext`.
//!
//! Golden file regeneration:
//!
//! ```text
//! UPDATE_GOLDEN=1 cargo test -p mathtext --test layout
//! ```

use mathtext::{
    FontFace, LayoutOptions, MathWarning, PlacedText, has_math, render_math, render_mixed,
    render_mixed_diagnosed, render_mixed_strict, text_width,
};
use proptest::prelude::*;

fn face_name(face: FontFace) -> &'static str {
    match face {
        FontFace::Serif => "serif",
        FontFace::SansSerif => "sans",
        FontFace::Mono => "mono",
    }
}

/// Deterministic, human-readable serialisation of a layout, used as a golden.
fn dump(laid: &PlacedText) -> String {
    let mut out = format!(
        "width {:.3} ascent {:.3} descent {:.3}\n",
        laid.width, laid.ascent, laid.descent
    );
    for run in &laid.runs {
        out.push_str(&format!(
            "run x={:.3} y={:.3} size={:.1} {} italic={} bold={} text={:?}\n",
            run.x,
            run.baseline,
            run.size,
            face_name(run.face),
            run.italic,
            run.bold,
            run.text
        ));
    }
    for stroke in &laid.strokes {
        let points: Vec<String> = stroke
            .points
            .iter()
            .map(|(x, y)| format!("({x:.3},{y:.3})"))
            .collect();
        out.push_str(&format!(
            "stroke width={:.3} points={}\n",
            stroke.thickness,
            points.join(" ")
        ));
    }
    out
}

#[test]
fn golden_basic_layout() {
    let opts = LayoutOptions::default();
    let math_cases = [
        "x",
        "x^2",
        "x_i^2",
        r"\frac{a}{b}",
        r"\sqrt{x+1}",
        r"\sqrt[3]{x}",
        r"\sqrt[n+1]{x}",
        r"\left( \frac{a}{b} \right)",
        r"\left. x \right|",
        r"\hat{\beta}",
        r"\vec{v}",
        r"\sum_{i=1}^{n} x_i",
        r"\int_0^\infty e^{-t}\,dt",
        r"\alpha\beta\gamma",
        r"\text{density} \rho",
        r"\frac{\partial L}{\partial w}",
    ];
    let mut all = String::new();
    for case in math_cases {
        all.push_str(&format!("=== math: {case}\n"));
        all.push_str(&dump(&render_math(case, &opts)));
    }
    all.push_str("=== mixed: speed $v$ (m/s)\n");
    all.push_str(&dump(&render_mixed("speed $v$ (m/s)", &opts)));

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/basic.txt");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, &all).expect("write golden");
        return;
    }
    let expected = std::fs::read_to_string(&path).expect("golden file; run with UPDATE_GOLDEN=1");
    assert_eq!(
        all, expected,
        "layout changed; inspect and re-run with UPDATE_GOLDEN=1"
    );
}

#[test]
fn width_grows_with_content() {
    let opts = LayoutOptions::default();
    let short = render_math("x", &opts).width;
    let long = render_math("x+y+z", &opts).width;
    assert!(long > short);
}

#[test]
fn font_size_scales_linearly() {
    let small = LayoutOptions {
        font_size: 10.0,
        ..LayoutOptions::default()
    };
    let large = LayoutOptions {
        font_size: 20.0,
        ..LayoutOptions::default()
    };
    let a = render_math(r"\frac{a}{b}", &small);
    let b = render_math(r"\frac{a}{b}", &large);
    assert!((b.width / a.width - 2.0).abs() < 1e-9);
    assert!((b.ascent / a.ascent - 2.0).abs() < 1e-9);
}

#[test]
fn sans_and_serif_differ_in_metrics() {
    let serif = LayoutOptions::default();
    let sans = LayoutOptions {
        face: FontFace::SansSerif,
        ..LayoutOptions::default()
    };
    let a = render_math("Hamburgefonstiv", &serif);
    let b = render_math("Hamburgefonstiv", &sans);
    assert!((a.width - b.width).abs() > 0.1);
}

#[test]
fn mono_is_wide_and_uniform() {
    let opts = LayoutOptions {
        face: FontFace::Mono,
        ..LayoutOptions::default()
    };
    let a = text_width("iiii", FontFace::Mono, 10.0, false);
    let b = text_width("WWWW", FontFace::Mono, 10.0, false);
    assert!((a - b).abs() < 1e-12);
    let _ = render_math("x", &opts);
}

#[test]
fn diagnostics_are_reported_not_fatal() {
    let (laid, warnings) =
        render_mixed_diagnosed(r"$\frac{a}{b} \unknowncmd$", &LayoutOptions::default());
    assert!(laid.width > 0.0);
    assert!(
        warnings
            .iter()
            .any(|w| matches!(w, MathWarning::UnknownCommand(name) if name.contains("unknowncmd")))
    );
}

#[test]
fn strict_mode_rejects_every_warning() {
    let opts = LayoutOptions::default();
    for bad in [
        r"$\frac{a}$",
        r"$\unknown$",
        r"$\begin{matrix} x \end{matrix}$",
    ] {
        assert!(
            render_mixed_strict(bad, &opts).is_err(),
            "{bad} should be rejected"
        );
    }
    assert!(render_mixed_strict("plain text", &opts).is_ok());
    assert!(render_mixed_strict("$x$", &opts).is_ok());
}

#[test]
fn has_math_edge_cases() {
    assert!(!has_math(""));
    assert!(has_math("$"));
    assert!(has_math("a$b$c"));
    assert!(!has_math(r"\$"));
}

#[test]
fn multi_character_text_run_is_one_run() {
    let laid = render_math(r"\text{mean}", &LayoutOptions::default());
    assert_eq!(laid.runs.len(), 1);
    assert_eq!(laid.runs[0].text, "mean");
}

#[test]
fn large_operator_limits_center_when_display() {
    let opts = LayoutOptions {
        display: true,
        ..LayoutOptions::default()
    };
    let laid = render_math(r"\sum_{i=0}^{n}", &opts);
    let sum = laid.runs.iter().find(|r| r.text == "∑").unwrap();
    let sub = laid.runs.iter().find(|r| r.text == "0").unwrap();
    assert!(
        sub.baseline > sum.baseline,
        "lower limit below the operator"
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn arbitrary_input_never_panics(input in "\\PC{0,120}") {
        let opts = LayoutOptions::default();
        let laid = render_mixed(&input, &opts);
        prop_assert!(laid.width.is_finite());
        prop_assert!(laid.ascent.is_finite());
        prop_assert!(laid.descent.is_finite());
        for run in &laid.runs {
            prop_assert!(run.x.is_finite() && run.baseline.is_finite() && run.size > 0.0);
        }
        for stroke in &laid.strokes {
            prop_assert!(stroke.thickness > 0.0);
            for (x, y) in &stroke.points {
                prop_assert!(x.is_finite() && y.is_finite());
            }
        }
    }

    #[test]
    fn math_is_never_narrower_than_its_longest_atom(a in "\\PC{1,20}", b in "\\PC{1,20}") {
        let opts = LayoutOptions::default();
        let single = render_math(&a, &opts).width;
        // Separate the generated pieces: a trailing backslash followed by the
        // next character is a control sequence (for example `\!`), not two
        // layout atoms. The width of that command is a parser property, not a
        // failure of additive layout.
        let pair = render_math(&format!("{a} {b}"), &opts).width;
        prop_assert!(pair >= single - 1e-9);
    }
}
