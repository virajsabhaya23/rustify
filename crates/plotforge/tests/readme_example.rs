//! Compile-and-render check for the README's opening example.
//!
//! The README is the first code a user copies. `Figure::theme` and
//! `Figure::title` consume `self` (they return a configured figure), while
//! `Axes` setters borrow `&mut self`; that mismatch is easy to get wrong, and
//! prose examples are not doctests. This test mirrors the snippet exactly, so a
//! future API change breaks CI instead of the README.

use plotforge::{Color, Figure, Theme};

#[test]
fn readme_example_compiles_and_renders() {
    let x: Vec<f64> = (0..200).map(|i| f64::from(i) / 20.0).collect();
    let y: Vec<f64> = x.iter().map(|v| v.sin() * (-v / 6.0).exp()).collect();

    let mut fig = Figure::new(6.0, 3.6)
        .theme(Theme::paper())
        .title("Damped response $y = e^{-t/6}\\sin t$");
    fig.axes(0)
        .line(&x, &y)
        .color(Color::hex("#0072B2"))
        .width(1.6)
        .label("response");
    fig.axes(0)
        .set_xlabel("time $t$ (s)")
        .set_ylabel("amplitude")
        .legend(true)
        .grid(true);

    let svg = fig.svg();
    let pdf = fig.pdf();
    assert!(svg.contains("<svg") || svg.contains("<?xml"));
    assert!(svg.contains("Damped response"));
    assert!(pdf.starts_with(b"%PDF-1."));
    assert_eq!(svg, fig.svg(), "rendering must be deterministic");
}
