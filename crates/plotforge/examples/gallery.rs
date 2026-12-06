//! Render the six gallery figures as SVG and PDF.
//!
//! ```text
//! cargo run -p plotforge --example gallery [output-directory]
//! ```
//!
//! Defaults to `target/gallery`. Prints one line per figure with the byte size
//! of each format, so a regression in output size is visible at a glance.

use std::path::{Path, PathBuf};
use std::time::Instant;

use plotforge::mark::StepWhere;
use plotforge::prelude::*;
use plotforge::{Figure, ScaleKind};

fn main() {
    let out = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("target/gallery"), PathBuf::from);
    if let Err(error) = std::fs::create_dir_all(&out) {
        eprintln!("cannot create {}: {error}", out.display());
        std::process::exit(1);
    }

    let figures: Vec<(&str, Figure)> = vec![
        ("line_scatter", line_scatter()),
        ("grouped_bar", grouped_bar()),
        ("boxplot", boxplot()),
        ("heatmap", heatmap()),
        ("loglog", loglog()),
        ("geo_robinson", geo_map()),
        ("annotated", annotated()),
        ("themes", theme_grid()),
        ("steps", steps()),
        ("contours", contours()),
    ];

    let started = Instant::now();
    let mut total_svg = 0usize;
    let mut total_pdf = 0usize;
    for (name, figure) in &figures {
        let svg = figure.svg();
        let pdf = figure.pdf();
        let svg_path = out.join(format!("{name}.svg"));
        let pdf_path = out.join(format!("{name}.pdf"));
        if let Err(error) = std::fs::write(&svg_path, &svg) {
            eprintln!("cannot write {}: {error}", svg_path.display());
            std::process::exit(1);
        }
        if let Err(error) = std::fs::write(&pdf_path, &pdf) {
            eprintln!("cannot write {}: {error}", pdf_path.display());
            std::process::exit(1);
        }
        total_svg += svg.len();
        total_pdf += pdf.len();
        println!(
            "{name:14} svg {:>8} B   pdf {:>8} B   {}",
            svg.len(),
            pdf.len(),
            display(&svg_path)
        );
    }
    println!(
        "{} figures in {:?} (svg {} B, pdf {} B) -> {}",
        figures.len(),
        started.elapsed(),
        total_svg,
        total_pdf,
        out.display()
    );
}

fn display(path: &Path) -> String {
    path.display().to_string()
}

#[allow(clippy::cast_precision_loss)]
fn wave(n: usize, f: impl Fn(f64) -> f64) -> (Vec<f64>, Vec<f64>) {
    let x: Vec<f64> = (0..n).map(|i| i as f64 * 0.2).collect();
    let y: Vec<f64> = x.iter().map(|v| f(*v)).collect();
    (x, y)
}

fn line_scatter() -> Figure {
    let (x, y) = wave(60, |t| (t * 0.7).sin() * (-t * 0.05).exp());
    let (sx, sy) = wave(24, |t| {
        (t * 0.7).sin() * (-t * 0.05).exp() + 0.08 * (t * 3.0).cos()
    });
    let mut fig = Figure::new(5.2, 3.3).title("Damped oscillation");
    fig.axes(0)
        .line(&x, &y)
        .color(Color::hex("#0072B2"))
        .width(1.6)
        .label(r"$e^{-t/20}\sin t$");
    fig.axes(0)
        .scatter(&sx, &sy)
        .marker(Marker::Circle)
        .marker_size(2.0)
        .color(Color::hex("#D55E00"))
        .label("samples");
    fig.axes(0)
        .hline(0.0)
        .color(Color::hex("#888888"))
        .dash(Dash::new(vec![3.0, 2.0]))
        .width(0.7);
    fig.axes(0)
        .set_xlabel("time $t$ (s)")
        .set_ylabel(r"amplitude $A$")
        .grid(true)
        .legend(true);
    fig
}

fn grouped_bar() -> Figure {
    let labels: Vec<String> = ["north", "south", "east", "west"]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    let mut fig = Figure::new(4.8, 3.0).title("Revenue by region");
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
        .grid(true)
        .legend(true);
    fig
}

#[allow(clippy::cast_precision_loss)]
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
    let mut fig = Figure::new(4.8, 3.0).title("Distribution by site");
    fig.axes(0)
        .boxplot(&groups)
        .color(Color::hex("#009E73"))
        .width(1.1);
    fig.axes(0).set_ylabel("concentration (mg/L)").legend(false);
    fig
}

fn heatmap() -> Figure {
    let x: Vec<f64> = (0..16).map(f64::from).collect();
    let y: Vec<f64> = (0..10).map(f64::from).collect();
    let z: Vec<Vec<f64>> = y
        .iter()
        .map(|row| {
            x.iter()
                .map(|col| f64::midpoint((col * 0.5).sin() * (row * 0.6).cos(), 1.0))
                .collect()
        })
        .collect();
    let mut fig = Figure::new(4.8, 3.2).title("Field intensity");
    fig.axes(0).heatmap(&x, &y, &z);
    fig.axes(0).set_xlabel("column").set_ylabel("row");
    fig
}

fn loglog() -> Figure {
    let x: Vec<f64> = (0..40).map(|i| 10f64.powf(f64::from(i) / 10.0)).collect();
    let y: Vec<f64> = x.iter().map(|v| 2.0 * v.powf(1.5)).collect();
    let mut fig = Figure::new(4.8, 3.1).title("Power law");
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
        .grid(true)
        .legend(true);
    fig
}

fn geo_map() -> Figure {
    let mut coast = Vec::new();
    for i in 0..=64 {
        let t = f64::from(i) / 64.0 * std::f64::consts::TAU;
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
        .marker_size(2.4)
        .color(Color::hex("#D55E00"));
    fig
}

fn annotated() -> Figure {
    let (x, y) = wave(80, |t| (t * 0.4).sin());
    let mut fig = Figure::new(5.0, 3.0).title("Annotations");
    fig.axes(0)
        .line(&x, &y)
        .color(Color::hex("#0072B2"))
        .width(1.3);
    fig.axes(0).annotate(5.0, 1.05, "peak");
    fig.axes(0)
        .vline(5.0)
        .color(Color::hex("#999999"))
        .width(0.7);
    fig.axes(0)
        .set_xlabel("$t$")
        .set_ylabel(r"$\sin(0.4t)$")
        .grid(true);
    fig
}

fn theme_grid() -> Figure {
    let (x, y) = wave(40, |t| (t * 0.6).cos());
    let mut fig = Figure::new(6.0, 2.4)
        .theme(Theme::dark())
        .title("Dark theme")
        .subplots(1, 2);
    fig.axes(0)
        .line(&x, &y)
        .color(Theme::dark().series_color(0));
    fig.axes(0).set_title("signal");
    fig.axes(1)
        .bar(&["a".into(), "b".into(), "c".into()], &[3.0, 5.0, 2.0]);
    fig.axes(1).set_title("counts");
    fig
}

fn steps() -> Figure {
    let x: Vec<f64> = (0..12).map(f64::from).collect();
    let y: Vec<f64> = x.iter().map(|v| (v * 0.9).sin().round()).collect();
    let mut fig = Figure::new(4.8, 3.0).title("Step function");
    fig.axes(0)
        .step(&x, &y, StepWhere::Mid)
        .color(Color::hex("#009E73"))
        .width(1.4)
        .label("state");
    fig.axes(0)
        .set_ylim(-1.6, 1.6)
        .set_xlabel("sample")
        .set_ylabel("state")
        .legend(true);
    fig
}

fn contours() -> Figure {
    let x: Vec<f64> = (0..40).map(|i| f64::from(i) / 10.0 - 2.0).collect();
    let y: Vec<f64> = (0..40).map(|i| f64::from(i) / 10.0 - 2.0).collect();
    let z: Vec<Vec<f64>> = y
        .iter()
        .map(|row| {
            x.iter()
                .map(|col| (-(col * col + row * row) * 0.4).exp())
                .collect()
        })
        .collect();
    let mut fig = Figure::new(4.6, 3.6).title("Contours");
    fig.axes(0).contour(&x, &y, &z, &[0.1, 0.3, 0.5, 0.7, 0.9]);
    fig.axes(0).set_xlabel("$x$").set_ylabel("$y$");
    fig
}
