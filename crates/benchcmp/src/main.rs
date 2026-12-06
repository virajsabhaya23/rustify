//! Reproducible timing harness for the rustify crates.
//!
//! Each workload mirrors the corresponding Python baseline in
//! `scripts/python_baseline.py` so the numbers in `docs/benchmarks.md` compare
//! like with like. Run with:
//!
//! ```text
//! cargo run --release -p benchcmp
//! ```
//!
//! Output is two columns on stdout — `name<TAB>nanoseconds_per_operation` — plus
//! a human table on stderr.

// This is a timing harness, not library code: `u64` nanos are far inside f64's
// exact-integer range, and every other cast is a sample index fed to a uniform
// distribution. A checked conversion would add noise without adding safety.
// See docs/lints.md for the rationale behind each exception.
#![allow(clippy::cast_precision_loss)]

use std::fmt::Write as _;
use std::hint::black_box;
use std::time::Instant;

use learnforge::prelude::*;
use learnforge::table::Table;

/// One measured workload.
struct Measurement {
    name: &'static str,
    ns_per_op: f64,
}

/// Time `iters` repetitions and return the best (minimum) mean over `samples`.
fn time<F: FnMut()>(iters: usize, samples: usize, mut f: F) -> f64 {
    let mut best = f64::INFINITY;
    for _ in 0..samples {
        let start = Instant::now();
        for _ in 0..iters {
            f();
        }
        let ns = start.elapsed().as_secs_f64() * 1e9 / iters as f64;
        if ns < best {
            best = ns;
        }
    }
    best
}

fn lcg(seed: u64) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        ((state >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

fn csv_regression(rows: usize, cols: usize) -> String {
    let mut rng = lcg(7);
    let mut out = String::with_capacity(rows * cols * 8);
    out.push('y');
    for c in 0..cols {
        write!(out, ",x{c}").expect("writing to a String cannot fail");
    }
    out.push('\n');
    for _ in 0..rows {
        let mut xs = Vec::with_capacity(cols);
        for _ in 0..cols {
            xs.push(rng() * 10.0);
        }
        let y: f64 = xs
            .iter()
            .enumerate()
            .map(|(i, x)| (i as f64 + 1.0) * 0.1 * x)
            .sum();
        write!(out, "{y:.6}").expect("writing to a String cannot fail");
        for x in &xs {
            write!(out, ",{x:.6}").expect("writing to a String cannot fail");
        }
        out.push('\n');
    }
    out
}

// One linear script is clearer than a dozen mutually-dependent helpers: the
// order of measurements is the point, and several of them share one expensive
// fixture (the 100k-row CSV is built once and reused by OLS and HC3).
#[allow(clippy::too_many_lines)]
fn main() {
    let mut results = Vec::new();

    // ---------- plotforge vs matplotlib ----------
    let n: usize = 100_000;
    let xs: Vec<f64> = (0..n).map(|i| i as f64 * 0.001).collect();
    let ys: Vec<f64> = xs
        .iter()
        .map(|x| (x * 7.0).sin() * x.sqrt() + 0.1 * (x * 40.0).cos())
        .collect();
    let line_ns = time(3, 3, || {
        let mut fig = plotforge::Figure::new(6.0, 4.0);
        fig.axes(0)
            .line(black_box(&xs), black_box(&ys))
            .width(1.0)
            .label("signal");
        black_box(fig.svg());
    });
    results.push(Measurement {
        name: "plotforge.svg_100k_line",
        ns_per_op: line_ns,
    });

    let pdf_ns = time(3, 3, || {
        let mut fig = plotforge::Figure::new(6.0, 4.0);
        fig.axes(0).line(black_box(&xs), black_box(&ys)).width(1.0);
        black_box(fig.pdf());
    });
    results.push(Measurement {
        name: "plotforge.pdf_100k_line",
        ns_per_op: pdf_ns,
    });

    let sn: usize = 10_000;
    let sx: Vec<f64> = (0..sn).map(|i| i as f64 * 0.01).collect();
    let sy: Vec<f64> = sx.iter().map(|x| x.sin()).collect();
    let scatter_ns = time(3, 3, || {
        let mut fig = plotforge::Figure::new(6.0, 4.0);
        fig.axes(0).scatter(black_box(&sx), black_box(&sy));
        black_box(fig.svg());
    });
    results.push(Measurement {
        name: "plotforge.svg_10k_scatter",
        ns_per_op: scatter_ns,
    });

    // ---------- numforge vs scipy ----------
    let quad_ns = time(200, 3, || {
        black_box(
            numforge::quad::integrate(
                |x| (-x * x).exp(),
                0.0,
                f64::INFINITY,
                &numforge::quad::QuadOptions::default(),
            )
            .unwrap()
            .value,
        );
    });
    results.push(Measurement {
        name: "numforge.quad_gaussian",
        ns_per_op: quad_ns,
    });

    let sn: usize = 1_000;
    let sx: Vec<f64> = (0..sn).map(|i| i as f64 / (sn - 1) as f64).collect();
    let sy: Vec<f64> = sx.iter().map(|x| x.sin()).collect();
    let spline_build_ns = time(20, 3, || {
        let s = numforge::interp::CubicSpline::natural(black_box(&sx), black_box(&sy)).unwrap();
        black_box(s);
    });
    results.push(Measurement {
        name: "numforge.spline_build_1k",
        ns_per_op: spline_build_ns,
    });

    let spline = numforge::interp::CubicSpline::natural(&sx, &sy).unwrap();
    let qs: Vec<f64> = (0..10_000usize).map(|i| i as f64 / 10_000.0).collect();
    // One operation is one vector call, mirroring `spline(qs)` in SciPy.
    let spline_eval_ns = time(50, 3, || {
        let values = spline.eval_many(black_box(&qs)).unwrap();
        black_box(values);
    });
    results.push(Measurement {
        name: "numforge.spline_eval_10k",
        ns_per_op: spline_eval_ns,
    });

    let gamma_vals: Vec<f64> = (1..=1_000_000usize)
        .map(|i| i as f64 * 0.001 + 0.5)
        .collect();
    let lg_ns = time(3, 3, || {
        let mut acc = 0.0;
        for v in &gamma_vals {
            acc += numforge::special::ln_gamma(black_box(*v)).unwrap();
        }
        black_box(acc);
    });
    results.push(Measurement {
        name: "numforge.ln_gamma_1m_scalar",
        ns_per_op: lg_ns / 1_000_000.0,
    });

    let ode_ns = time(50, 3, || {
        let sol = numforge::ode::solve_ivp(
            |_t, y| vec![-0.5 * y[0]],
            (0.0, 10.0),
            &[1.0],
            &numforge::ode::OdeOptions::default(),
        )
        .unwrap();
        black_box(sol);
    });
    results.push(Measurement {
        name: "numforge.solve_ivp",
        ns_per_op: ode_ns,
    });

    // ---------- statforge vs statsmodels ----------
    let csv = csv_regression(100_000, 10);
    let df = statforge::DataFrame::from_csv_str(&csv).unwrap();
    let formula = "y ~ x0 + x1 + x2 + x3 + x4 + x5 + x6 + x7 + x8 + x9";
    let ols_ns = time(1, 3, || {
        let model = statforge::ols(black_box(&df), formula).unwrap();
        black_box(model.params.len());
    });
    results.push(Measurement {
        name: "statforge.ols_100k_x10",
        ns_per_op: ols_ns,
    });

    let model = statforge::ols(&df, formula).unwrap();
    let hc3_ns = time(1, 3, || {
        black_box(model.robust_se(statforge::CovKind::Hc3).unwrap());
    });
    results.push(Measurement {
        name: "statforge.hc3_100k_x10",
        ns_per_op: hc3_ns,
    });

    let mut logit_csv = String::from("y");
    for c in 0..10 {
        write!(logit_csv, ",x{c}").expect("writing to a String cannot fail");
    }
    logit_csv.push('\n');
    let mut rng = lcg(11);
    for _ in 0..100_000 {
        let mut xs = Vec::with_capacity(10);
        for _ in 0..10 {
            xs.push(rng() * 4.0 - 2.0);
        }
        let score: f64 = xs
            .iter()
            .enumerate()
            .map(|(i, x)| (i as f64 * 0.3) * x)
            .sum::<f64>()
            + 0.4;
        let p = 1.0 / (1.0 + (-score).exp());
        let y = usize::from(rng() < p);
        write!(logit_csv, "{y}").expect("writing to a String cannot fail");
        for x in &xs {
            write!(logit_csv, ",{x:.6}").expect("writing to a String cannot fail");
        }
        logit_csv.push('\n');
    }
    // Write the fixture where `scripts/python_baseline.py` reads it, so the
    // statsmodels side fits exactly these bytes. Separate generators would make
    // the two sides fit different datasets, and the ratio would then measure
    // the data (iteration counts differ) rather than the implementation.
    std::fs::write(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../target/benchcmp-logit.csv"
        ),
        &logit_csv,
    )
    .expect("writing the shared GLM fixture");
    let logit_df = statforge::DataFrame::from_csv_str(&logit_csv).unwrap();
    let logit_ns = time(1, 3, || {
        let g = statforge::glm(black_box(&logit_df), formula, statforge::Family::Binomial).unwrap();
        black_box(g.deviance);
    });
    results.push(Measurement {
        name: "statforge.logit_100k_x10",
        ns_per_op: logit_ns,
    });

    // ---------- learnforge vs scikit-learn ----------
    let rows = 100_000;
    let cols = 20;
    let mut rng = lcg(19);
    let mut columns: Vec<Vec<f64>> = (0..cols).map(|_| Vec::with_capacity(rows)).collect();
    for _ in 0..rows {
        for column in &mut columns {
            column.push(rng() * 10.0);
        }
    }
    let names: Vec<String> = (0..cols).map(|i| format!("f{i}")).collect();
    let table = Table::new(names, columns).unwrap();
    let scaler_ns = time(1, 3, || {
        let mut scaler = StandardScaler::default();
        scaler.fit(black_box(&table)).unwrap();
        black_box(scaler.transform(black_box(&table)).unwrap());
    });
    results.push(Measurement {
        name: "learnforge.scaler_100k_x20",
        ns_per_op: scaler_ns,
    });

    let mut rng = lcg(23);
    let y: Vec<usize> = (0..1_000_000).map(|_| usize::from(rng() < 0.3)).collect();
    let scores: Vec<f64> = y
        .iter()
        .map(|label| {
            if *label == 1 {
                0.6 + 0.4 * rng()
            } else {
                0.4 * rng()
            }
        })
        .collect();
    let auc_ns = time(3, 3, || {
        black_box(learnforge::metrics::roc_auc(black_box(&y), black_box(&scores)).unwrap());
    });
    results.push(Measurement {
        name: "learnforge.roc_auc_1m",
        ns_per_op: auc_ns,
    });

    let rf_rows = 5_000;
    let rf_cols = 20;
    let mut rng = lcg(29);
    let mut rf_columns: Vec<Vec<f64>> = (0..rf_cols).map(|_| Vec::with_capacity(rf_rows)).collect();
    for row in 0..rf_rows {
        let mut signal = 0.0;
        for (index, column) in rf_columns.iter_mut().enumerate() {
            let v = rng() * 4.0 - 2.0;
            if index < 5 {
                signal += v * (index as f64 + 1.0);
            }
            column.push(v);
        }
        let _ = row;
        let _ = signal;
    }
    // Build labels from a deterministic function of the features.
    let labels: Vec<usize> = (0..rf_rows)
        .map(|row| {
            let score: f64 = (0..5).map(|c| rf_columns[c][row] * (c as f64 + 1.0)).sum();
            usize::from(score > 0.0)
        })
        .collect();
    let rf_names: Vec<String> = (0..rf_cols).map(|i| format!("f{i}")).collect();
    let rf_table = Table::new(rf_names, rf_columns).unwrap();
    let rf_ns = time(2, 3, || {
        let mut forest = RandomForestClassifier::default();
        forest
            .fit(black_box(&rf_table), black_box(&labels))
            .unwrap();
        black_box(forest);
    });
    results.push(Measurement {
        name: "learnforge.rf50_5k_x20",
        ns_per_op: rf_ns,
    });

    for r in &results {
        println!("{}\t{:.1}", r.name, r.ns_per_op);
    }
    eprintln!(
        "\nwrote target/benchcmp-logit.csv (the shared GLM fixture; \
         scripts/python_baseline.py fits the same bytes)"
    );
    eprintln!("\n{:<34} {:>14}", "workload", "time/op");
    eprintln!("{}", "-".repeat(50));
    for r in &results {
        eprintln!("{:<34} {:>11.3} ms", r.name, r.ns_per_op / 1e6);
    }
}
