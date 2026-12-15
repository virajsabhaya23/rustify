//! Colour norms and per-layer colour maps against matplotlib's `LogNorm`.
//!
//! The reference values in `tests/golden/colornorm_reference.json` were
//! produced by `scripts/colornorm_reference.py`. It records `LogNorm` colour
//! coordinates and the visible major ticks on matplotlib 3.11.2's default
//! vertical colour bar with a log norm. This is an independent witness: it
//! shares no arithmetic with `plotforge`.
//!
//! Regenerate the fixture with
//! `uv run --with matplotlib==3.11.2 --with numpy scripts/colornorm_reference.py`.

use plotforge::canvas::Primitive;
use plotforge::scale::log_ticks;
use plotforge::stats;
use plotforge::{Anchor, Color, ColorMap, ColorNorm, Figure, Theme};

fn fixture() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/colornorm_reference.json"
    );
    let text = std::fs::read_to_string(path).expect("read colour-norm reference");
    serde_json::from_str(&text).expect("parse colour-norm reference")
}

fn numbers(value: &serde_json::Value) -> Vec<f64> {
    value
        .as_array()
        .expect("array")
        .iter()
        .map(|item| item.as_f64().expect("number"))
        .collect()
}

fn assert_same(label: &str, actual: &[f64], expected: &[f64]) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "{label}: length {} != {} ({actual:?} vs {expected:?})",
        actual.len(),
        expected.len()
    );
    for (index, (got, want)) in actual.iter().zip(expected).enumerate() {
        let error = (got - want).abs();
        assert!(
            error <= 1e-12 * want.abs().max(1.0),
            "{label}[{index}]: {got} != {want} (error {error:e})"
        );
    }
}

fn collect_fills(primitives: &[Primitive], out: &mut Vec<Color>) {
    for primitive in primitives {
        match primitive {
            Primitive::Rect {
                fill: Some(color), ..
            }
            | Primitive::Path {
                fill: Some(color), ..
            } => out.push(*color),
            Primitive::Group { children, .. } => collect_fills(children, out),
            _ => {}
        }
    }
}

fn count_filled_rects(primitives: &[Primitive]) -> usize {
    primitives
        .iter()
        .map(|primitive| match primitive {
            Primitive::Rect { fill: Some(_), .. } => 1,
            Primitive::Group { children, .. } => count_filled_rects(children),
            _ => 0,
        })
        .sum()
}

fn count_filled_paths(primitives: &[Primitive]) -> usize {
    primitives
        .iter()
        .map(|primitive| match primitive {
            Primitive::Path { fill: Some(_), .. } => 1,
            Primitive::Group { children, .. } => count_filled_paths(children),
            _ => 0,
        })
        .sum()
}

fn collect_text(primitives: &[Primitive], out: &mut Vec<(Anchor, String)>) {
    for primitive in primitives {
        match primitive {
            Primitive::Text { anchor, runs, .. } => {
                out.push((*anchor, runs.iter().map(|run| run.text.as_str()).collect()));
            }
            Primitive::Group { children, .. } => collect_text(children, out),
            _ => {}
        }
    }
}

#[test]
fn log_norm_matches_matplotlib() {
    let reference = fixture();
    let cases = reference["log_norm"].as_array().expect("log_norm cases");
    assert!(cases.len() >= 4, "the reference lost mapping cases");
    let mut total = 0usize;
    for case in cases {
        let name = case["name"].as_str().expect("name");
        let low = case["vmin"].as_f64().expect("vmin");
        let high = case["vmax"].as_f64().expect("vmax");
        let values = numbers(&case["values"]);
        let mapped = case["mapped"].as_array().expect("mapped");
        assert_eq!(values.len(), mapped.len());
        for (index, (value, expected)) in values.iter().zip(mapped).enumerate() {
            let actual = ColorNorm::Log.normalize(*value, low, high);
            if expected.is_null() {
                assert!(
                    actual.is_none(),
                    "{name}[{index}]: {value} must have no colour"
                );
            } else {
                let want = expected.as_f64().expect("number");
                let got = actual.unwrap_or_else(|| panic!("{name}[{index}]: {value} must map"));
                let error = (got - want).abs();
                assert!(
                    error <= 1e-12,
                    "{name}[{index}]: {got} != {want} (error {error:e})"
                );
            }
            total += 1;
        }
    }
    assert!(total >= 20, "only {total} log-norm values checked");
}

#[test]
fn log_colorbar_ticks_match_matplotlib() {
    let reference = fixture();
    let cases = reference["log_colorbars"]
        .as_array()
        .expect("log_colorbars cases");
    assert!(cases.len() >= 10, "the reference lost colour-bar cases");
    let mut total = 0usize;
    for case in cases {
        let low = case["vmin"].as_f64().expect("vmin");
        let high = case["vmax"].as_f64().expect("vmax");
        let (major, _) = log_ticks(low, high);
        let actual: Vec<f64> = major
            .values
            .iter()
            .copied()
            .filter(|value| *value >= low * (1.0 - 1e-9) && *value <= high * (1.0 + 1e-9))
            .collect();
        let expected = numbers(&case["ticks"]);
        assert_same(
            &format!("log colour-bar ticks {low}..{high}"),
            &actual,
            &expected,
        );
        let positions: Vec<f64> = actual
            .iter()
            .map(|value| (value.log10() - low.log10()) / (high.log10() - low.log10()))
            .collect();
        assert_same(
            &format!("log colour-bar positions {low}..{high}"),
            &positions,
            &numbers(&case["positions"]),
        );
        total += actual.len();
    }
    assert!(total >= 25, "only {total} log colour-bar ticks checked");
}

#[test]
fn log_autoscale_matches_matplotlib() {
    let reference = fixture();
    let cases = reference["autoscale"].as_array().expect("autoscale cases");
    assert!(cases.len() >= 4, "the reference lost autoscale cases");
    for case in cases {
        let name = case["name"].as_str().expect("name");
        let grid: Vec<Vec<f64>> = case["grid"]
            .as_array()
            .expect("grid")
            .iter()
            .map(numbers)
            .collect();
        let cols = grid.first().map_or(0, Vec::len);
        let x: Vec<f64> = (0..cols)
            .map(|index| f64::from(u32::try_from(index).expect("column fits")))
            .collect();
        let y: Vec<f64> = (0..grid.len())
            .map(|index| f64::from(u32::try_from(index).expect("row fits")))
            .collect();
        let mut figure = Figure::new(4.0, 3.0);
        figure
            .axes(0)
            .heatmap(&x, &y, &grid)
            .color_norm(ColorNorm::Log);
        let expected = (
            case["vmin"].as_f64().expect("vmin"),
            case["vmax"].as_f64().expect("vmax"),
        );
        let layer = &figure.axes(0).layers()[0];
        assert_eq!(
            layer.color_range(),
            Some(expected),
            "{name}: log autoscale range"
        );
    }
}

#[test]
fn wide_log_colorbars_thin_labels_to_the_tick_budget() {
    let reference = fixture();
    let cases = reference["wide_log_colorbars"]
        .as_array()
        .expect("wide_log_colorbars cases");
    assert!(cases.len() >= 6, "the reference lost wide-range cases");
    for case in cases {
        let low = case["vmin"].as_f64().expect("vmin");
        let high = case["vmax"].as_f64().expect("vmax");
        let matplotlib_ticks = numbers(&case["ticks"]);
        assert!(
            !matplotlib_ticks.is_empty(),
            "matplotlib must show thinned ticks for {low}..{high}"
        );
        let mut figure = Figure::new(5.0, 3.0).theme(Theme::paper());
        figure
            .axes(0)
            .heatmap(
                &[0.0, 1.0],
                &[0.0, 1.0],
                &[vec![low, high], vec![low, high]],
            )
            .color_norm(ColorNorm::Log)
            .colorbar();
        figure.axes(0).legend(false);
        let mut texts = Vec::new();
        collect_text(&figure.scene().primitives, &mut texts);
        let labels: Vec<String> = texts
            .into_iter()
            .filter_map(|(anchor, text)| (anchor == Anchor::Start).then_some(text))
            .collect();
        assert!(!labels.is_empty(), "{low}..{high}: no log tick labels");
        assert!(labels.len() <= 8, "{low}..{high}: {labels:?}");
        assert!(
            labels.len() <= matplotlib_ticks.len(),
            "{low}..{high}: {} plotforge labels vs {} matplotlib ticks",
            labels.len(),
            matplotlib_ticks.len()
        );
        let values: Vec<f64> = labels
            .iter()
            .map(|label| label.parse::<f64>().expect("numeric tick label"))
            .collect();
        for pair in values.windows(2) {
            let gap = (pair[1] / pair[0]).log10().round();
            assert!(
                gap >= 2.0,
                "{low}..{high}: labels {labels:?} are not thinned"
            );
        }
        assert!(*values.first().unwrap() >= low * (1.0 - 1e-9));
        assert!(*values.last().unwrap() <= high * (1.0 + 1e-9));
        assert!(!figure.svg().contains("NaN"));
        assert!(plotforge::pdf::validate(&figure.pdf()));
    }
}

#[test]
fn log_heatmap_skips_non_positive_cells_and_maps_colour() {
    let mut figure = Figure::new(4.0, 3.0);
    figure
        .axes(0)
        .heatmap(
            &[0.0, 1.0, 2.0, 3.0],
            &[0.0],
            &[vec![0.0, 1.0, 10.0, 100.0]],
        )
        .cmap(ColorMap::Greys)
        .color_norm(ColorNorm::Log);
    let map = ColorMap::Greys;
    let mut fills = Vec::new();
    collect_fills(&figure.scene().primitives, &mut fills);
    let expected = [map.sample(0.0), map.sample(0.5), map.sample(1.0)];
    let painted = fills
        .iter()
        .filter(|color| expected.contains(color))
        .count();
    assert_eq!(painted, 3, "the zero cell must be left blank");
    assert!(fills.contains(&map.sample(0.0)));
    assert!(fills.contains(&map.sample(0.5)));
    assert!(fills.contains(&map.sample(1.0)));
    assert!(!figure.svg().contains("NaN"));
    assert!(plotforge::pdf::validate(&figure.pdf()));
}

#[test]
fn log_hist2d_and_hexbin_omit_empty_cells() {
    let x = [0.0, 0.0, 0.0, 1.0];
    let y = [0.0, 0.0, 0.0, 1.0];

    let hist = stats::histogram2d(&x, &y, 2, 2);
    let zero_cells = hist
        .counts
        .iter()
        .flatten()
        .filter(|count| **count == 0.0)
        .count();
    assert!(zero_cells > 0);
    let mut linear = Figure::new(4.0, 3.0);
    linear.axes(0).hist2d(&x, &y, 2, 2);
    let mut log = Figure::new(4.0, 3.0);
    log.axes(0)
        .hist2d(&x, &y, 2, 2)
        .cmap(ColorMap::Greys)
        .color_norm(ColorNorm::Log);
    assert_eq!(
        count_filled_rects(&log.scene().primitives) + zero_cells,
        count_filled_rects(&linear.scene().primitives)
    );
    let mut fills = Vec::new();
    collect_fills(&log.scene().primitives, &mut fills);
    assert_eq!(
        fills
            .iter()
            .filter(|color| **color == ColorMap::Greys.sample(0.0))
            .count(),
        1
    );
    assert_eq!(
        fills
            .iter()
            .filter(|color| **color == ColorMap::Greys.sample(1.0))
            .count(),
        1
    );

    let bins = stats::hexbin(&x, &y, 6);
    let zero_cells = bins.counts.iter().filter(|count| **count == 0.0).count();
    assert!(zero_cells > 0);
    let mut linear = Figure::new(4.0, 3.0);
    linear.axes(0).hexbin(&x, &y, 6);
    let mut log = Figure::new(4.0, 3.0);
    log.axes(0)
        .hexbin(&x, &y, 6)
        .cmap(ColorMap::Greys)
        .color_norm(ColorNorm::Log);
    assert_eq!(
        count_filled_paths(&log.scene().primitives) + zero_cells,
        count_filled_paths(&linear.scene().primitives)
    );
    assert!(!log.svg().contains("NaN"));
    assert!(plotforge::pdf::validate(&log.pdf()));
}

#[test]
fn log_contour_skips_non_positive_levels() {
    let x = [0.0, 1.0, 2.0];
    let y = [0.0, 1.0];
    let z = vec![vec![0.5, 1.0, 2.0], vec![10.0, 100.0, 1000.0]];
    let mut with_non_positive = Figure::new(4.0, 3.0);
    with_non_positive
        .axes(0)
        .contour(&x, &y, &z, &[-5.0, 0.0, 1.0, 10.0, 100.0, 1000.0])
        .cmap(ColorMap::Plasma)
        .color_norm(ColorNorm::Log);
    let mut positive = Figure::new(4.0, 3.0);
    positive
        .axes(0)
        .contour(&x, &y, &z, &[1.0, 10.0, 100.0, 1000.0])
        .cmap(ColorMap::Plasma)
        .color_norm(ColorNorm::Log);
    assert_eq!(with_non_positive.svg(), positive.svg());
    assert!(with_non_positive.svg().contains("<path"));
    assert!(
        with_non_positive
            .svg()
            .contains(&ColorMap::Plasma.sample(0.0).to_css())
    );
    assert!(!with_non_positive.svg().contains("NaN"));
    assert!(plotforge::pdf::validate(&with_non_positive.pdf()));
}

#[test]
fn per_layer_cmap_and_norm_reach_the_colourbar() {
    let x = [0.0, 1.0, 2.0];
    let y = [0.0, 1.0];
    let z = vec![vec![1.0, 10.0, 100.0], vec![10.0, 100.0, 1000.0]];
    let mut figure = Figure::new(5.0, 3.0).theme(Theme::paper());
    figure
        .axes(0)
        .heatmap(&x, &y, &z)
        .cmap(ColorMap::Magma)
        .color_norm(ColorNorm::Log)
        .colorbar_label("Level");
    let svg = figure.svg();
    assert!(svg.contains("Level"));
    assert!(svg.contains("1000"));
    assert!(svg.contains(&ColorMap::Magma.sample(0.0).to_css()));
    assert!(!svg.contains("NaN"));
    assert!(plotforge::pdf::validate(&figure.pdf()));
}

#[test]
fn all_four_marks_render_with_log_norm_and_custom_map() {
    let x = [0.0, 0.5, 1.0];
    let y = [0.0, 0.5, 1.0];
    let z = vec![vec![1.0, 10.0, 100.0], vec![10.0, 100.0, 1000.0]];

    let mut heatmap = Figure::new(5.0, 3.0).theme(Theme::paper());
    heatmap
        .axes(0)
        .heatmap(&x, &y, &z)
        .cmap(ColorMap::Magma)
        .color_norm(ColorNorm::Log)
        .colorbar();
    let mut hist2d = Figure::new(5.0, 3.0).theme(Theme::paper());
    hist2d
        .axes(0)
        .hist2d(&[0.0, 0.0, 0.0, 1.0], &[0.0, 0.0, 0.0, 1.0], 2, 2)
        .cmap(ColorMap::Plasma)
        .color_norm(ColorNorm::Log)
        .colorbar();
    let mut hexbin = Figure::new(5.0, 3.0).theme(Theme::paper());
    hexbin
        .axes(0)
        .hexbin(&[0.0, 0.0, 0.0, 1.0], &[0.0, 0.0, 0.0, 1.0], 6)
        .cmap(ColorMap::Inferno)
        .color_norm(ColorNorm::Log)
        .colorbar();
    let mut contour = Figure::new(5.0, 3.0).theme(Theme::paper());
    contour
        .axes(0)
        .contour(&x, &y, &z, &[1.0, 10.0, 100.0])
        .cmap(ColorMap::RdBu)
        .color_norm(ColorNorm::Log)
        .colorbar();

    for (name, figure) in [
        ("heatmap", heatmap),
        ("hist2d", hist2d),
        ("hexbin", hexbin),
        ("contour", contour),
    ] {
        let svg = figure.svg();
        assert!(!svg.contains("NaN"), "{name}: NaN in SVG");
        assert!(!svg.contains("inf"), "{name}: infinity in SVG");
        assert!(plotforge::pdf::validate(&figure.pdf()), "{name}: PDF");
    }
}
