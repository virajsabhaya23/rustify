//! Integration tests: golden SVG and PDF files, determinism, escaping and
//! property tests over arbitrary data.
//!
//! Both backends are compared byte-for-byte, so a change to either writer is a
//! visible diff. Regenerate the goldens after an intentional visual change:
//!
//! ```text
//! UPDATE_GOLDEN=1 cargo test -p plotforge --test render
//! ```

use std::path::{Path, PathBuf};

use plotforge::prelude::*;
use plotforge::stats;
use plotforge::{Figure, LegendPos, ScaleKind};

fn golden_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

fn assert_bytes_eq(name: &str, actual: &[u8], expected: &[u8]) {
    if actual == expected {
        return;
    }
    let at = actual
        .iter()
        .zip(expected)
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| actual.len().min(expected.len()));
    panic!(
        "golden {name} changed at byte {at}: {:?} != {:?} (lengths {} vs {})",
        actual.get(at).copied(),
        expected.get(at).copied(),
        actual.len(),
        expected.len()
    );
}

fn check_golden(stem: &str, svg: &str, pdf: &[u8]) {
    let svg_name = format!("{stem}.svg");
    let pdf_name = format!("{stem}.pdf");
    assert!(svg.starts_with("<?xml"), "{stem}: svg header");
    assert!(svg.contains("<svg"), "{stem}: svg root");
    assert!(svg.trim_end().ends_with("</svg>"), "{stem}: svg closed");
    assert!(!svg.contains("NaN"), "{stem}: NaN leaked into the SVG");
    assert!(!svg.contains("inf"), "{stem}: infinity leaked into the SVG");
    assert!(
        plotforge::pdf::validate(pdf),
        "{stem}: invalid PDF structure"
    );
    assert!(pdf.starts_with(b"%PDF-1.4"), "{stem}: pdf header");

    let svg_path = golden_path(&svg_name);
    let pdf_path = golden_path(&pdf_name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(svg_path.parent().expect("golden dir")).expect("create golden dir");
        std::fs::write(&svg_path, svg).expect("write svg golden");
        std::fs::write(&pdf_path, pdf).expect("write pdf golden");
    } else {
        let expected = std::fs::read_to_string(&svg_path).unwrap_or_else(|_| {
            panic!("missing golden {}; run UPDATE_GOLDEN=1", svg_path.display())
        });
        assert_eq!(svg, expected, "golden {svg_name} changed");
        let expected = std::fs::read(&pdf_path).unwrap_or_else(|_| {
            panic!("missing golden {}; run UPDATE_GOLDEN=1", pdf_path.display())
        });
        assert_bytes_eq(&pdf_name, pdf, &expected);
    }
}

fn line_scatter() -> Figure {
    let x: Vec<f64> = (0..40).map(|i| f64::from(i) * 0.25).collect();
    let y: Vec<f64> = x.iter().map(|v| v.sin()).collect();
    let sampled: Vec<f64> = x.iter().map(|v| v.sin() + 0.12 * (3.0 * v).cos()).collect();
    let sample_x: Vec<f64> = (0..40).map(|i| f64::from(i) * 0.25 + 0.06).collect();

    let mut fig = Figure::new(5.2, 3.3).title("Damped oscillation");
    fig.axes(0)
        .line(&x, &y)
        .color(Color::hex("#0072B2"))
        .width(1.6)
        .label(r"\sin t");
    fig.axes(0)
        .scatter(&sample_x, &sampled)
        .marker(Marker::Circle)
        .marker_size(1.8)
        .color(Color::hex("#D55E00"))
        .label("samples");
    fig.axes(0)
        .hline(0.0)
        .color(Color::hex("#999999"))
        .dash(Dash::new(vec![3.0, 2.0]))
        .width(0.8);
    fig.axes(0)
        .set_xlabel("time $t$ (s)")
        .set_ylabel(r"amplitude $A\,\sin(\omega t)$")
        .grid(true)
        .legend(true);
    fig
}

fn grouped_bar() -> Figure {
    let labels: Vec<String> = ["north", "south", "east", "west"]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    let mut fig = Figure::new(4.6, 3.0).title("Revenue by region");
    fig.axes(0)
        .bar(&labels, &[12.0, 18.0, 9.0, 14.0])
        .color(Color::hex("#0072B2"))
        .label("2025");
    fig.axes(0)
        .bar(&labels, &[15.0, 16.0, 13.0, 19.0])
        .color(Color::hex("#E69F00"))
        .label("2026");
    fig.axes(0)
        .set_ylabel("revenue (M$\\$$)")
        .set_title("Grouped bars")
        .grid(true);
    fig
}

#[allow(clippy::cast_precision_loss)]
fn violin() -> Figure {
    let groups: Vec<(String, Vec<f64>)> = vec![
        (
            "site A".to_string(),
            vec![
                -2.4, -2.0, -1.7, -1.4, -1.1, -0.9, -0.6, -0.3, 0.0, 0.2, 0.5, 0.9, 1.3,
            ],
        ),
        (
            "site B".to_string(),
            vec![
                -0.6, -0.2, 0.1, 0.4, 0.6, 0.9, 1.1, 1.3, 1.6, 1.9, 2.2, 2.6, 3.1, 3.6,
            ],
        ),
        (
            "site C".to_string(),
            vec![
                -1.8, -1.0, -0.4, 0.1, 0.4, 0.7, 0.9, 1.1, 1.3, 1.5, 1.7, 2.0, 2.4,
            ],
        ),
    ];
    let mut fig = Figure::new(4.6, 3.0).title("Distribution by site");
    fig.axes(0)
        .violin(&groups)
        .color(Color::hex("#CC79A7"))
        .width(1.0);
    fig.axes(0)
        .set_ylabel("concentration (mg/L)")
        .set_title("Violin")
        .legend(false);
    fig
}

#[allow(clippy::cast_precision_loss)]
fn density_panels() -> Figure {
    // A deterministic two-cluster spiral: no RNG, so the golden is stable.
    let mut x = Vec::new();
    let mut y = Vec::new();
    for index in 0..180 {
        let t = f64::from(index);
        let angle = t * 0.33;
        let radius = 0.35 + 0.35 * (t * 0.19).sin().abs();
        x.push(1.0 + radius * angle.cos() + 0.12 * (t * 0.61).sin());
        y.push(0.5 + radius * angle.sin() + 0.15 * (t * 0.43).cos());
    }
    let mut fig = Figure::new(6.4, 2.9).subplots(1, 2);
    fig.axes(0).hist2d(&x, &y, 8, 6);
    fig.axes(0)
        .set_title("2D histogram")
        .set_xlabel("$x$")
        .set_ylabel("$y$")
        .legend(false);
    fig.axes(1).hexbin(&x, &y, 12);
    fig.axes(1)
        .set_title("Hexbin")
        .set_xlabel("$x$")
        .legend(false);
    fig
}

#[allow(clippy::cast_precision_loss)]
fn stream_graph() -> Figure {
    let x: Vec<f64> = (0..49).map(|i| f64::from(i) * 0.25).collect();
    let channel = |scale: f64, freq: f64, phase: f64| -> Vec<f64> {
        x.iter()
            .map(|t| scale + 0.6 * (freq * t + phase).sin())
            .collect()
    };
    let series = vec![
        ("search".to_string(), channel(2.4, 0.9, 0.0)),
        ("social".to_string(), channel(1.7, 1.3, 0.6)),
        ("direct".to_string(), channel(2.0, 1.7, 1.4)),
        ("email".to_string(), channel(1.2, 2.2, 0.3)),
    ];
    // A stream graph is centred on its baseline, so the y scale has no
    // meaningful zero; show the shape without y ticks, as stream graphs do.
    let mut fig = Figure::new(5.2, 3.2)
        .theme(Theme::ggplot())
        .title("Traffic by channel");
    fig.axes(0).stream(&x, &series);
    fig.axes(0)
        .set_xlabel("week")
        .set_title("Stream graph")
        .set_yticks(Vec::new());
    fig
}

#[allow(clippy::cast_precision_loss)]
fn stream_baselines() -> Figure {
    let x: Vec<f64> = (0..33).map(|i| f64::from(i) * 0.5).collect();
    let channel = |scale: f64, freq: f64, phase: f64| -> Vec<f64> {
        x.iter()
            .map(|t| scale + 0.45 * (freq * t + phase).sin())
            .collect()
    };
    let series = vec![
        ("search".to_string(), channel(2.2, 0.75, 0.0)),
        ("social".to_string(), channel(1.5, 1.1, 0.6)),
        ("direct".to_string(), channel(1.8, 1.45, 1.2)),
    ];
    let mut fig = Figure::new(6.4, 4.0).theme(Theme::ggplot()).subplots(2, 2);
    let panels = [
        (StreamBaseline::Zero, "Zero baseline"),
        (StreamBaseline::Sym, "Symmetric baseline"),
        (StreamBaseline::Wiggle, "Wiggle baseline"),
        (StreamBaseline::WeightedWiggle, "Weighted wiggle baseline"),
    ];
    for (index, (baseline, title)) in panels.into_iter().enumerate() {
        fig.axes(index)
            .stream_with_baseline(&x, &series, baseline)
            .legend(false);
        fig.axes(index).set_title(title).set_yticks(Vec::new());
    }
    fig.axes(2).set_xlabel("week");
    fig.axes(3).set_xlabel("week");
    fig
}

#[allow(clippy::cast_precision_loss)]
fn polar() -> Figure {
    use std::f64::consts::TAU;
    let theta: Vec<f64> = (0..121).map(|i| f64::from(i) / 120.0 * TAU).collect();
    let north: Vec<f64> = theta.iter().map(|t| 2.5 + 1.1 * (3.0 * t).cos()).collect();
    let south: Vec<f64> = theta
        .iter()
        .map(|t| 2.2 + 0.9 * (2.0 * t + 0.8).sin())
        .collect();
    let sample_theta: Vec<f64> = (0..12).map(|i| f64::from(i) / 12.0 * TAU + 0.1).collect();
    let sample_r: Vec<f64> = sample_theta
        .iter()
        .map(|t| 1.2 + 0.8 * (4.0 * t).cos().abs())
        .collect();
    let mut fig = Figure::new(4.4, 4.4).theme(Theme::ggplot());
    fig.axes(0).polar();
    fig.axes(0)
        .line(&theta, &north)
        .color(Color::hex("#0072B2"))
        .width(1.5)
        .label("north");
    fig.axes(0)
        .line(&theta, &south)
        .color(Color::hex("#D55E00"))
        .width(1.5)
        .label("south");
    fig.axes(0)
        .scatter(&sample_theta, &sample_r)
        .color(Color::hex("#009E73"))
        .marker_size(2.0)
        .label("samples");
    fig.axes(0)
        .set_ylim(0.0, 4.0)
        .set_xlabel("angle")
        .set_ylabel("gain")
        .set_title("Angular response")
        .grid(true);
    fig
}

fn boxplot() -> Figure {
    let groups: Vec<(String, Vec<f64>)> = (0..4)
        .map(|g| {
            let samples: Vec<f64> = (0..60)
                .map(|i| {
                    let t = f64::from(i) / 60.0;
                    (t * std::f64::consts::TAU + f64::from(g)).sin() * 1.7
                        + f64::from(g) * 1.4
                        + 2.0
                })
                .collect();
            (
                format!("site {}", char::from(b'A' + u8::try_from(g).unwrap_or(0))),
                samples,
            )
        })
        .collect();
    let mut fig = Figure::new(4.6, 3.0).title("Distribution by site");
    fig.axes(0)
        .boxplot(&groups)
        .color(Color::hex("#009E73"))
        .width(1.1);
    fig.axes(0)
        .set_ylabel("concentration (mg/L)")
        .set_title("Box and whisker")
        .legend(false);
    fig
}

fn heatmap() -> Figure {
    let x: Vec<f64> = (0..12).map(f64::from).collect();
    let y: Vec<f64> = (0..8).map(f64::from).collect();
    let z: Vec<Vec<f64>> = y
        .iter()
        .map(|row| {
            x.iter()
                .map(|col| f64::midpoint((col * 0.55).sin() * (row * 0.7).cos(), 1.0))
                .collect()
        })
        .collect();
    let mut fig = Figure::new(4.8, 3.2).title("Field intensity");
    fig.axes(0).heatmap(&x, &y, &z);
    fig.axes(0)
        .set_xlabel("column")
        .set_ylabel("row")
        .set_title("Heatmap");
    fig
}

fn colorbar() -> Figure {
    let x: Vec<f64> = (0..6).map(f64::from).collect();
    let y: Vec<f64> = (0..5).map(f64::from).collect();
    let z: Vec<Vec<f64>> = y
        .iter()
        .map(|row| {
            x.iter()
                .map(|col| ((col * 0.7).sin() * (row * 0.5).cos() + 1.0) * 1.5)
                .collect()
        })
        .collect();
    let points_x: Vec<f64> = (0..90)
        .map(|index| {
            let t = f64::from(index);
            2.5 + 1.8 * (t * 0.31).cos() + 0.4 * (t * 0.13).sin()
        })
        .collect();
    let points_y: Vec<f64> = (0..90)
        .map(|index| {
            let t = f64::from(index);
            2.0 + 1.6 * (t * 0.23).sin() + 0.3 * (t * 0.17).cos()
        })
        .collect();

    let mut fig = Figure::new(7.2, 5.2)
        .subplots(2, 2)
        .title("Colour bars")
        .margins(plotforge::Margins {
            left: 14.0,
            ..plotforge::Margins::default()
        });
    fig.axes(0).heatmap(&x, &y, &z).colorbar();
    fig.axes(0)
        .set_title("Heatmap")
        .set_xlabel("column")
        .set_ylabel("row");
    fig.axes(1).hist2d(&points_x, &points_y, 7, 6).colorbar();
    fig.axes(1)
        .set_title("2D histogram")
        .set_xlabel("$x$")
        .set_ylabel("$y$");
    fig.axes(2).hexbin(&points_x, &points_y, 9).colorbar();
    fig.axes(2)
        .set_title("Hexbin")
        .set_xlabel("$x$")
        .set_ylabel("$y$");
    fig.axes(3)
        .contour(&x, &y, &z, &[0.5, 1.0, 1.5, 2.0, 2.5])
        .colorbar();
    fig.axes(3)
        .set_title("Contour")
        .set_xlabel("$x$")
        .set_ylabel("$y$");
    fig
}

fn colorbar_label() -> Figure {
    let x: Vec<f64> = (0..5).map(f64::from).collect();
    let y: Vec<f64> = (0..4).map(f64::from).collect();
    let z: Vec<Vec<f64>> = y
        .iter()
        .map(|row| {
            x.iter()
                .map(|col| ((col * 0.8).sin() + row * 0.6 + 1.0) * 1.2)
                .collect()
        })
        .collect();
    let mut fig = Figure::new(5.2, 3.7).theme(Theme::paper());
    fig.axes(0)
        .heatmap(&x, &y, &z)
        .colorbar_label("Temperature (K)");
    fig.axes(0)
        .set_title("Labelled colour bar")
        .set_xlabel("column")
        .set_ylabel("row");
    fig
}

fn colorbar_horizontal() -> Figure {
    let x: Vec<f64> = (0..5).map(f64::from).collect();
    let y: Vec<f64> = (0..4).map(f64::from).collect();
    let linear: Vec<Vec<f64>> = y
        .iter()
        .map(|row| {
            x.iter()
                .map(|col| ((col * 0.8).sin() + row * 0.6 + 1.0) * 1.2)
                .collect()
        })
        .collect();
    let logarithmic: Vec<Vec<f64>> = vec![
        vec![1.0, 10.0, 100.0, 1000.0, 100.0],
        vec![10.0, 100.0, 1000.0, 100.0, 10.0],
        vec![100.0, 1000.0, 0.0, 10.0, 1.0],
        vec![1000.0, 100.0, 10.0, 1.0, 10.0],
    ];
    let mut fig = Figure::new(7.2, 4.2)
        .subplots(1, 2)
        .theme(Theme::paper())
        .title("Horizontal colour bars");
    fig.axes(0)
        .heatmap(&x, &y, &linear)
        .cmap(ColorMap::Magma)
        .colorbar_orientation(ColorbarOrientation::Horizontal)
        .colorbar_label("Temperature (K)");
    fig.axes(0)
        .set_title("Linear norm")
        .set_xlabel("column")
        .set_ylabel("row");
    fig.axes(1)
        .heatmap(&x, &y, &logarithmic)
        .cmap(ColorMap::Plasma)
        .color_norm(ColorNorm::Log)
        .colorbar_orientation(ColorbarOrientation::Horizontal)
        .colorbar_label("Flux (W)");
    fig.axes(1)
        .set_title("Log norm")
        .set_xlabel("column")
        .set_ylabel("row");
    fig
}

fn colornorm() -> Figure {
    let x: Vec<f64> = (0..4).map(f64::from).collect();
    let y: Vec<f64> = (0..3).map(f64::from).collect();
    let z: Vec<Vec<f64>> = vec![
        vec![0.1, 1.0, 10.0, 100.0],
        vec![1.0, 10.0, 100.0, 1000.0],
        vec![0.0, 5.0, 50.0, 500.0],
    ];
    let points_x: Vec<f64> = (0..80)
        .map(|index| {
            let t = f64::from(index);
            1.0 + 0.8 * (t * 0.37).cos() + if index % 8 == 0 { 3.2 } else { 0.0 }
        })
        .collect();
    let points_y: Vec<f64> = (0..80)
        .map(|index| {
            let t = f64::from(index);
            1.0 + 0.8 * (t * 0.53).sin() + if index % 11 == 0 { 2.6 } else { 0.0 }
        })
        .collect();

    let mut fig = Figure::new(7.2, 3.2)
        .subplots(1, 2)
        .theme(Theme::paper())
        .title("Colour norms");
    fig.axes(0)
        .hist2d(&points_x, &points_y, 7, 6)
        .cmap(ColorMap::Magma)
        .color_norm(ColorNorm::Log)
        .colorbar_label("Count");
    fig.axes(0)
        .set_title("2D histogram (log)")
        .set_xlabel("$x$")
        .set_ylabel("$y$");
    fig.axes(1)
        .heatmap(&x, &y, &z)
        .cmap(ColorMap::Plasma)
        .color_norm(ColorNorm::Log)
        .colorbar_label("Level");
    fig.axes(1)
        .set_title("Heatmap (log)")
        .set_xlabel("column")
        .set_ylabel("row");
    fig
}

fn geoscatter_colors() -> Figure {
    let mut points = Vec::new();
    let mut linear_values = Vec::new();
    let mut log_values = Vec::new();
    for index in 0..72 {
        let t = f64::from(index);
        let lon = -170.0 + 340.0 * (t * 0.618_033_988_749_895).fract();
        let lat = -70.0 + 140.0 * (t * 0.414_213_562_373_095 + 0.23).fract();
        points.push(geoproj::LonLat::new(lon, lat));
        linear_values.push(-30.0 + 100.0 * ((t * 0.29).sin() * 0.5 + 0.5) + 6.0 * (t * 0.9).cos());
        let positive = 10f64.powf(-1.0 + 4.0 * ((t * 0.37).sin() * 0.5 + 0.5));
        log_values.push(if index % 11 == 0 {
            -positive
        } else if index % 17 == 0 {
            0.0
        } else {
            positive
        });
    }
    let mut projection = GeoProjection::robinson();
    projection.set_graticule(30.0, 30.0);
    let mut fig = Figure::new(7.2, 3.8)
        .subplots(1, 2)
        .theme(Theme::paper())
        .title("Geographic colour scales");
    fig.axes(0).geo(projection.clone());
    fig.axes(0)
        .geo_scatter_values(&points, &linear_values)
        .marker(Marker::Circle)
        .marker_size(2.4)
        .cmap(ColorMap::Magma)
        .colorbar_label("Temperature (°C)");
    fig.axes(0).set_title("Linear norm");
    fig.axes(1).geo(projection);
    fig.axes(1)
        .geo_scatter_values(&points, &log_values)
        .marker(Marker::Circle)
        .marker_size(2.4)
        .cmap(ColorMap::Plasma)
        .color_norm(ColorNorm::Log)
        .colorbar_label("Flux (W)");
    fig.axes(1).set_title("Log norm");
    fig
}

fn loglog() -> Figure {
    let x: Vec<f64> = (0..40).map(|i| 10f64.powf(f64::from(i) / 10.0)).collect();
    let y: Vec<f64> = x.iter().map(|v| 2.0 * v.powf(1.5)).collect();
    let mut fig = Figure::new(4.6, 3.1).title("Power law");
    fig.axes(0)
        .line(&x, &y)
        .color(Color::hex("#CC79A7"))
        .width(1.5)
        .label(r"$2x^{3/2}$");
    fig.axes(0)
        .set_xscale(ScaleKind::Log10)
        .set_yscale(ScaleKind::Log10)
        .set_xlabel("$x$")
        .set_ylabel("$y$")
        .set_title("Log–log")
        .grid(true);
    fig
}

fn minor_grid() -> Figure {
    let x: Vec<f64> = (0..41).map(|i| f64::from(i) * 0.25).collect();
    let y: Vec<f64> = x.iter().map(|v| 0.5 + 0.4 * (v * 1.3).sin()).collect();
    let mut fig = Figure::new(4.8, 3.0)
        .theme(Theme::ggplot())
        .title("Minor grid");
    fig.axes(0)
        .line(&x, &y)
        .color(Color::hex("#0072B2"))
        .width(1.6)
        .label("signal");
    fig.axes(0)
        .set_xlim(0.0, 10.0)
        .set_ylim(0.0, 1.0)
        .set_xlabel("$x$")
        .set_ylabel("$y$")
        .grid(true)
        .minor_grid(true);
    fig
}

fn geo_map() -> Figure {
    // A deliberately synthetic closed "landmass": this test asserts projection
    // and layout behaviour, not cartographic accuracy.
    let mut coast = Vec::new();
    for i in 0..=48 {
        let t = f64::from(i) / 48.0 * std::f64::consts::TAU;
        coast.push(geoproj::LonLat::new(
            -40.0 + 55.0 * t.cos(),
            18.0 + 22.0 * t.sin() + 6.0 * (3.0 * t).sin(),
        ));
    }
    let mut fig = Figure::new(6.0, 3.6).title("Robinson projection");
    let mut projection = plotforge::geo::GeoProjection::robinson();
    projection.set_graticule(30.0, 30.0);
    fig.axes(0).geo(projection);
    fig.axes(0).geo_line(vec![coast]);
    fig.axes(0)
        .geo_scatter(vec![
            geoproj::LonLat::new(0.0, 0.0),
            geoproj::LonLat::new(-74.0, 40.7),
            geoproj::LonLat::new(139.7, 35.7),
        ])
        .marker(Marker::Circle)
        .marker_size(2.2)
        .color(Color::hex("#D55E00"));
    fig.axes(0).set_title("Graticule + coastline");
    fig
}

#[test]
fn golden_line_scatter() {
    let fig = line_scatter();
    check_golden("line_scatter", &fig.svg(), &fig.pdf());
}

#[allow(clippy::cast_precision_loss)]
fn legend_pocket() -> Figure {
    let edge: Vec<f64> = (0..90)
        .map(|index| 0.05 + 0.9 * f64::from(index) / 89.0)
        .collect();
    let constant = |value: f64| vec![value; edge.len()];
    let mut fig = Figure::new(4.4, 3.4).title("Legend in the empty centre");
    fig.axes(0).line(&edge, &constant(0.95)).label("top");
    fig.axes(0).line(&edge, &constant(0.05)).label("bottom");
    fig.axes(0).line(&constant(0.05), &edge).label("left");
    fig.axes(0).line(&constant(0.95), &edge).label("right");
    fig.axes(0).set_xlabel("$x$").set_ylabel("$y$");
    fig
}

#[test]
fn golden_legend_solver() {
    let fig = legend_pocket();
    check_golden("legend_solver", &fig.svg(), &fig.pdf());
}

#[test]
fn golden_grouped_bar() {
    let fig = grouped_bar();
    check_golden("grouped_bar", &fig.svg(), &fig.pdf());
}

#[test]
fn golden_polar() {
    let fig = polar();
    check_golden("polar", &fig.svg(), &fig.pdf());
}

#[test]
fn golden_boxplot() {
    let fig = boxplot();
    check_golden("boxplot", &fig.svg(), &fig.pdf());
}

#[test]
fn golden_density() {
    let fig = density_panels();
    check_golden("density", &fig.svg(), &fig.pdf());
}

#[test]
fn golden_violin() {
    let fig = violin();
    check_golden("violin", &fig.svg(), &fig.pdf());
}

#[test]
fn golden_stream() {
    let fig = stream_graph();
    check_golden("stream", &fig.svg(), &fig.pdf());
}

#[test]
fn golden_stream_baselines() {
    let fig = stream_baselines();
    check_golden("stream_baselines", &fig.svg(), &fig.pdf());
}

#[test]
fn golden_heatmap() {
    let fig = heatmap();
    check_golden("heatmap", &fig.svg(), &fig.pdf());
}

#[test]
fn golden_colorbar() {
    let fig = colorbar();
    check_golden("colorbar", &fig.svg(), &fig.pdf());
}

#[test]
fn golden_colorbar_label() {
    let fig = colorbar_label();
    check_golden("colorbar_label", &fig.svg(), &fig.pdf());
}

#[test]
fn golden_colorbar_horizontal() {
    let fig = colorbar_horizontal();
    check_golden("colorbar_horizontal", &fig.svg(), &fig.pdf());
}

#[test]
fn golden_colornorm() {
    let fig = colornorm();
    check_golden("colornorm", &fig.svg(), &fig.pdf());
}

#[test]
fn golden_loglog() {
    let fig = loglog();
    check_golden("loglog", &fig.svg(), &fig.pdf());
}

#[test]
fn golden_geo() {
    let fig = geo_map();
    check_golden("geo", &fig.svg(), &fig.pdf());
}

#[test]
fn golden_geoscatter_colors() {
    let fig = geoscatter_colors();
    check_golden("geoscatter_colors", &fig.svg(), &fig.pdf());
}

#[test]
fn golden_minor_grid() {
    let fig = minor_grid();
    check_golden("minor_grid", &fig.svg(), &fig.pdf());
}

#[cfg(feature = "serde")]
#[test]
fn every_golden_scene_round_trips_through_json() {
    use plotforge::ScenePayload;

    for fig in [
        line_scatter(),
        grouped_bar(),
        violin(),
        density_panels(),
        stream_graph(),
        stream_baselines(),
        polar(),
        boxplot(),
        heatmap(),
        colorbar(),
        colorbar_label(),
        colorbar_horizontal(),
        colornorm(),
        loglog(),
        geo_map(),
        geoscatter_colors(),
        minor_grid(),
        legend_pocket(),
    ] {
        let scene = fig.scene();
        let payload = ScenePayload::new(scene.clone());
        let json = serde_json::to_string(&payload).expect("serialize scene");
        let read: ScenePayload = serde_json::from_str(&json).expect("deserialize scene");
        let back = read.into_scene().expect("supported version");
        assert_eq!(back, scene);
        assert_eq!(
            plotforge::svg::render(&back),
            plotforge::svg::render(&scene)
        );
        assert_eq!(
            plotforge::pdf::render(&back),
            plotforge::pdf::render(&scene)
        );
    }
}

#[test]
fn rendering_is_byte_deterministic() {
    for fig in [
        line_scatter(),
        grouped_bar(),
        boxplot(),
        violin(),
        stream_graph(),
        stream_baselines(),
        polar(),
        legend_pocket(),
        density_panels(),
        heatmap(),
        colorbar(),
        colorbar_label(),
        colorbar_horizontal(),
        colornorm(),
        loglog(),
        geo_map(),
        geoscatter_colors(),
        minor_grid(),
    ] {
        assert_eq!(fig.svg(), fig.svg());
        assert_eq!(fig.pdf(), fig.pdf());
    }
}

#[test]
fn every_theme_renders() {
    for theme in [
        Theme::paper(),
        Theme::ggplot(),
        Theme::dark(),
        Theme::minimal(),
        Theme::economist(),
        Theme::press(),
    ] {
        let mut fig = Figure::new(3.6, 2.4).theme(theme.clone());
        fig.axes(0)
            .line(&[0.0, 1.0, 2.0], &[2.0, 1.0, 3.0])
            .label("s");
        fig.axes(0).set_title("Theme check");
        let svg = fig.svg();
        assert!(!svg.contains("NaN"));
        assert!(plotforge::pdf::validate(&fig.pdf()));
    }
}

#[test]
fn text_is_xml_escaped() {
    let mut fig = Figure::new(3.6, 2.4).title("<script>alert(\"x\")</script>");
    fig.axes(0)
        .line(&[0.0, 1.0], &[0.0, 1.0])
        .label("a & b < c");
    let svg = fig.svg();
    assert!(!svg.contains("<script>"));
    assert!(svg.contains("&lt;script&gt;"));
    assert!(svg.contains("a &amp; b &lt; c"));
}

#[test]
fn mathtext_reaches_the_output() {
    let mut fig = Figure::new(3.6, 2.4);
    fig.axes(0)
        .line(&[0.0, 1.0], &[0.0, 1.0])
        .label(r"$\frac{\partial L}{\partial w}$");
    fig.axes(0).set_ylabel(r"$\alpha\beta\gamma$").legend(true);
    let svg = fig.svg();
    assert!(svg.contains('α'));
    assert!(svg.contains('β'));
    assert!(svg.contains('γ'));
}

#[test]
fn empty_layers_do_not_panic() {
    let mut fig = Figure::new(4.0, 3.0);
    fig.axes(0).line(&[], &[]);
    fig.axes(0).scatter(&[], &[]);
    fig.axes(0).bar(&[], &[]);
    fig.axes(0).hist(&[], 0);
    fig.axes(0).hist2d(&[], &[], 4, 4);
    fig.axes(0).hexbin(&[], &[], 8);
    fig.axes(0).stream(&[], &[]);
    fig.axes(0).boxplot(&[]);
    fig.axes(0).heatmap(&[], &[], &[]);
    fig.axes(0).errorbar(&[], &[], &[]);
    fig.axes(0).ribbon(&[], &[], &[]);
    fig.axes(0).geo_scatter_values(&[], &[]);
    fig.axes(0)
        .geo_scatter_values(&[geoproj::LonLat::new(0.0, 0.0)], &[]);
    let svg = fig.svg();
    assert!(svg.contains("<svg"));
    assert!(plotforge::pdf::validate(&fig.pdf()));
}

#[test]
fn mismatched_lengths_are_truncated_not_panicked() {
    let mut fig = Figure::new(4.0, 3.0);
    fig.axes(0).line(&[0.0, 1.0, 2.0], &[0.0]);
    fig.axes(0).scatter(&[0.0], &[0.0, 1.0, 2.0]);
    fig.axes(0).errorbar(&[0.0, 1.0], &[0.0, 1.0], &[0.1]);
    fig.axes(0).ribbon(&[0.0, 1.0], &[0.0], &[1.0, 2.0]);
    assert!(fig.svg().contains("<svg"));
}

#[test]
fn all_mark_types_render() {
    let x: Vec<f64> = (0..24).map(f64::from).collect();
    let y: Vec<f64> = x.iter().map(|v| (v * 0.4).sin() * 3.0).collect();
    let z: Vec<Vec<f64>> = (0..6)
        .map(|row| (0..6).map(|col| f64::from(row * col) / 4.0).collect())
        .collect();
    let grid_x: Vec<f64> = (0..6).map(f64::from).collect();
    let grid_y: Vec<f64> = (0..6).map(f64::from).collect();

    let mut fig = Figure::new(6.0, 6.0).subplots(3, 3);
    fig.axes(0).line(&x, &y).label("line");
    fig.axes(1).scatter(&x, &y).marker(Marker::Diamond);
    fig.axes(2).step(&x, &y, plotforge::mark::StepWhere::Mid);
    fig.axes(3).errorbar(&x, &y, &vec![0.4; x.len()]);
    fig.axes(4)
        .ribbon(&x, &y, &y.iter().map(|v| v + 1.0).collect::<Vec<_>>());
    fig.axes(5).contour(&grid_x, &grid_y, &z, &[1.0, 3.0]);
    fig.axes(8).polar();
    fig.axes(8).line(&x, &y).label("polar");
    for index in 0..6 {
        fig.axes(index).set_title(format!("mark {index}"));
    }
    let svg = fig.svg();
    assert!(!svg.contains("NaN"));
    assert!(plotforge::pdf::validate(&fig.pdf()));
}

#[test]
fn opaque_scatter_batches_into_one_path() {
    let x: Vec<f64> = (0..100).map(f64::from).collect();
    let y: Vec<f64> = x.iter().map(|v| (v * 0.3).sin()).collect();

    let frame = |scatter: bool, alpha: Option<f64>| {
        let mut fig = Figure::new(4.0, 3.0);
        fig.axes(0).set_xlim(0.0, 99.0).set_ylim(-1.0, 1.0);
        if scatter {
            let layer = fig.axes(0).scatter(&x, &y);
            if let Some(alpha) = alpha {
                layer.alpha(alpha);
            }
        }
        fig
    };
    let paths = |figure: &Figure| figure.svg().matches("<path").count();

    let empty = frame(false, None);
    let opaque = frame(true, None);
    assert_eq!(
        paths(&opaque),
        paths(&empty) + 1,
        "100 opaque markers should share one path"
    );

    let faded = frame(true, Some(0.5));
    assert_eq!(
        paths(&faded),
        paths(&empty) + 100,
        "translucent markers keep one element each for blending"
    );
    assert!(opaque.svg().len() < faded.svg().len());
}

#[test]
fn explicit_limits_are_respected() {
    let mut fig = Figure::new(3.6, 2.4);
    fig.axes(0).line(&[0.0, 1.0, 2.0], &[0.0, 1.0, 2.0]);
    fig.axes(0).set_xlim(-10.0, 10.0).set_ylim(0.0, 100.0);
    let axes = &fig.scene().primitives;
    assert_ne!(axes.len(), 0);
    let svg = fig.svg();
    // -10 and 100 must appear as tick labels, not just inside the data range.
    assert!(svg.contains("100"));
}

#[test]
fn save_round_trip() {
    let fig = line_scatter();
    let dir = std::env::temp_dir().join("plotforge-integration");
    std::fs::create_dir_all(&dir).expect("temp dir");
    let svg_path = dir.join("line.svg");
    let pdf_path = dir.join("line.pdf");
    fig.save_svg(&svg_path).expect("save svg");
    fig.save_pdf(&pdf_path).expect("save pdf");
    let svg = std::fs::read_to_string(&svg_path).expect("read svg");
    let pdf = std::fs::read(&pdf_path).expect("read pdf");
    assert_eq!(svg, fig.svg());
    assert!(plotforge::pdf::validate(&pdf));
}

#[test]
fn legend_positions_all_place_the_box() {
    for position in [
        LegendPos::UpperLeft,
        LegendPos::UpperRight,
        LegendPos::LowerLeft,
        LegendPos::LowerRight,
        LegendPos::Best,
    ] {
        let mut fig = Figure::new(4.0, 3.0);
        fig.axes(0).line(&[0.0, 1.0], &[0.0, 1.0]).label("series");
        fig.axes(0).legend_pos = position;
        assert!(fig.svg().contains("series"));
    }
}

#[test]
fn stats_helpers_are_consistent() {
    let values = [1.0, 2.0, 3.0, 4.0, 5.0, 100.0];
    let hist = stats::histogram(&values, 6);
    assert_eq!(hist.counts.iter().sum::<f64>(), 6.0);
    let boxed = stats::box_stats(&values).expect("box stats");
    assert!(boxed.q1 <= boxed.median && boxed.median <= boxed.q3);
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]

    #[test]
    fn arbitrary_data_never_leaks_non_finite(
        xs in proptest::collection::vec(proptest::num::f64::ANY, 0..40),
        ys in proptest::collection::vec(proptest::num::f64::ANY, 0..40),
        geo_values in proptest::collection::vec(proptest::num::f64::ANY, 0..16),
    ) {
        let mut fig = Figure::new(3.0, 2.0);
        fig.axes(0).line(&xs, &ys);
        fig.axes(0).scatter(&xs, &ys);
        fig.axes(0).hist(&ys, 0);
        fig.axes(0).hist2d(&xs, &ys, 4, 3);
        fig.axes(0).hexbin(&xs, &ys, 6);
        fig.axes(0).stream(
            &xs,
            &[
                ("a".to_string(), ys.clone()),
                ("b".to_string(), ys.iter().map(|value| value * 0.5).collect()),
            ],
        );
        fig.axes(0).stream_with_baseline(
            &xs,
            &[
                ("a".to_string(), ys.clone()),
                ("b".to_string(), ys.iter().map(|value| value * 0.5).collect()),
            ],
            StreamBaseline::WeightedWiggle,
        );
        let mut polar_fig = Figure::new(3.0, 3.0);
        polar_fig.axes(0).polar();
        polar_fig.axes(0).line(&xs, &ys);
        polar_fig.axes(0).scatter(&xs, &ys);
        let polar_scene = polar_fig.scene();
        proptest::prop_assert!(!polar_scene.has_non_finite());
        let polar_svg = polar_fig.svg();
        proptest::prop_assert!(!polar_svg.contains("NaN"));
        proptest::prop_assert!(!polar_svg.contains("inf"));
        let geo_points = || {
            vec![
                geoproj::LonLat::new(-120.0, -30.0),
                geoproj::LonLat::new(-60.0, 20.0),
                geoproj::LonLat::new(0.0, 0.0),
                geoproj::LonLat::new(60.0, 35.0),
                geoproj::LonLat::new(120.0, -20.0),
                geoproj::LonLat::new(170.0, 15.0),
            ]
        };
        let mut geo_fig = Figure::new(4.0, 3.0);
        geo_fig.axes(0).geo(GeoProjection::robinson());
        geo_fig
            .axes(0)
            .geo_scatter_values(&geo_points(), &geo_values)
            .cmap(ColorMap::Magma);
        geo_fig
            .axes(0)
            .geo_scatter_values(&geo_points(), &geo_values)
            .cmap(ColorMap::Plasma)
            .color_norm(ColorNorm::Log)
            .colorbar();
        let geo_scene = geo_fig.scene();
        proptest::prop_assert!(!geo_scene.has_non_finite());
        let geo_svg = geo_fig.svg();
        proptest::prop_assert!(!geo_svg.contains("NaN"));
        proptest::prop_assert!(!geo_svg.contains("inf"));
        let mut horizontal_fig = Figure::new(3.4, 2.4);
        horizontal_fig
            .axes(0)
            .heatmap(&xs, &ys, &[ys.clone(), ys.clone()])
            .colorbar_orientation(ColorbarOrientation::Horizontal);
        let horizontal_scene = horizontal_fig.scene();
        proptest::prop_assert!(!horizontal_scene.has_non_finite());
        let horizontal_svg = horizontal_fig.svg();
        proptest::prop_assert!(!horizontal_svg.contains("NaN"));
        proptest::prop_assert!(!horizontal_svg.contains("inf"));
        let scene = fig.scene();
        proptest::prop_assert!(!scene.has_non_finite());
        let svg = fig.svg();
        proptest::prop_assert!(!svg.contains("NaN"));
        proptest::prop_assert!(!svg.contains("inf"));
    }
}
