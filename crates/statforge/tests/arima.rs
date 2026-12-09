#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

//! ARIMA reference tests.
//!
//! `tests/golden/arima_reference.json` is produced by
//! `scripts/arima_reference.py`. It contains statsmodels 0.15.0 fits with
//! `cov_type="approx"` standard errors, and an independent dense Toeplitz
//! likelihood at fixed coefficients. The series are rebuilt here from the same
//! 64-bit LCG that the script uses; the stored checksums catch a drift.

use serde_json::Value;
use statforge::Arima;

const GOLDEN: &str = include_str!("golden/arima_reference.json");

/// The 64-bit LCG used by `scripts/glm_reference.py` and the reference script.
struct Lcg(u64);

impl Lcg {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        ((self.0 >> 11) as f64) / ((1_u64 << 53) as f64)
    }
}

fn ar1_series() -> Vec<f64> {
    let mut rng = Lcg::new(20_261_209);
    let mut out = Vec::with_capacity(300);
    let mut previous = 2.0;
    for _ in 0..300 {
        previous = 2.0 + 0.7 * (previous - 2.0) + 2.0 * (rng.next() - 0.5);
        out.push(previous);
    }
    out
}

fn ma2_series() -> Vec<f64> {
    let mut rng = Lcg::new(20_261_210);
    let mut out = Vec::with_capacity(300);
    let mut first = 0.0;
    let mut second = 0.0;
    for _ in 0..300 {
        let error = 2.0 * (rng.next() - 0.5);
        out.push(2.0 + error + 0.6 * first + 0.35 * second);
        second = first;
        first = error;
    }
    out
}

fn arma21_series() -> Vec<f64> {
    let mut rng = Lcg::new(20_261_211);
    let mut out = Vec::with_capacity(350);
    let mut lag1 = 0.0;
    let mut lag2 = 0.0;
    let mut error1 = 0.0;
    for _ in 0..350 {
        let error = 2.0 * (rng.next() - 0.5);
        let value = 0.5 + 0.6 * lag1 - 0.2 * lag2 + error + 0.4 * error1;
        out.push(value);
        error1 = error;
        lag2 = lag1;
        lag1 = value;
    }
    out
}

fn walk_series() -> Vec<f64> {
    let mut rng = Lcg::new(20_261_212);
    let mut out = Vec::with_capacity(250);
    let mut previous = 100.0;
    for _ in 0..250 {
        previous = previous + 0.3 + 2.0 * (rng.next() - 0.5);
        out.push(previous);
    }
    out
}

fn close(actual: f64, expected: f64, tolerance: f64, label: &str) {
    let scale = expected.abs().max(1.0);
    assert!(
        (actual - expected).abs() <= tolerance * scale,
        "{label}: {actual} vs {expected} (tolerance {tolerance})"
    );
}

fn numbers(value: &Value) -> Vec<f64> {
    value
        .as_array()
        .expect("array")
        .iter()
        .map(|item| item.as_f64().expect("number"))
        .collect()
}

fn check_dataset(root: &Value, name: &str, series: &[f64]) {
    let dataset = &root["datasets"][name];
    assert_eq!(
        dataset["n"].as_u64().expect("n") as usize,
        series.len(),
        "{name} length"
    );
    close(
        series[0],
        dataset["first"].as_f64().expect("first"),
        1e-12,
        &format!("{name} first"),
    );
    close(
        *series.last().expect("non-empty"),
        dataset["last"].as_f64().expect("last"),
        1e-12,
        &format!("{name} last"),
    );
    let total: f64 = series.iter().sum();
    close(
        total,
        dataset["sum"].as_f64().expect("sum"),
        1e-10,
        &format!("{name} sum"),
    );
}

#[test]
fn arima_matches_statsmodels_and_the_independent_oracle() {
    let root: Value = serde_json::from_str(GOLDEN).expect("fixture is valid JSON");
    let ar1 = ar1_series();
    let ma2 = ma2_series();
    let arma21 = arma21_series();
    let walk = walk_series();
    check_dataset(&root, "ar1", &ar1);
    check_dataset(&root, "ma2", &ma2);
    check_dataset(&root, "arma21", &arma21);
    check_dataset(&root, "walk", &walk);

    let cases: [(&str, &[f64], usize, usize, usize); 5] = [
        ("ar1", &ar1, 1, 0, 0),
        ("ma2", &ma2, 0, 0, 2),
        ("arma21", &arma21, 2, 0, 1),
        ("ari1", &walk, 1, 1, 0),
        ("ima1", &walk, 0, 1, 1),
    ];
    for (name, series, p, d, q) in cases {
        let reference = &root["fits"][name];
        let model = Arima::fit(series, p, d, q).unwrap_or_else(|error| {
            panic!("{name}: fit failed: {error}");
        });
        assert_eq!(model.order, (p, d, q), "{name} order");
        assert_eq!(model.residuals.len(), series.len() - d, "{name} residuals");

        let expected = numbers(&reference["params"]);
        let mut actual = vec![model.intercept];
        actual.extend_from_slice(&model.ar);
        actual.extend_from_slice(&model.ma);
        actual.push(model.sigma2);
        assert_eq!(actual.len(), expected.len(), "{name} parameter count");
        for (index, (got, want)) in actual.iter().zip(&expected).enumerate() {
            close(*got, *want, 1e-4, &format!("{name} parameter {index}"));
        }
        close(
            model.sigma2,
            *expected.last().expect("sigma2"),
            1e-5,
            &format!("{name} sigma2"),
        );

        close(
            model.loglik,
            reference["loglik"].as_f64().expect("loglik"),
            1e-6,
            &format!("{name} loglik"),
        );
        close(
            model.aic,
            reference["aic"].as_f64().expect("aic"),
            1e-6,
            &format!("{name} aic"),
        );

        let expected_se = numbers(&reference["se"]);
        assert_eq!(model.se.len(), expected_se.len(), "{name} se count");
        for (index, (got, want)) in model.se.iter().zip(&expected_se).enumerate() {
            close(*got, *want, 1e-3, &format!("{name} se {index}"));
        }

        let expected_forecast = numbers(&reference["forecast"]);
        let forecast = model
            .forecast(expected_forecast.len())
            .expect("forecast succeeds");
        for (index, (got, want)) in forecast.iter().zip(&expected_forecast).enumerate() {
            // The two optimizers agree on the coefficients to ~1e-4; a forecast
            // inherits that difference, so the tolerance is looser than for a
            // shared-parameter comparison.
            close(*got, *want, 1e-4, &format!("{name} forecast {index}"));
        }
        assert_eq!(model.param_names().len(), model.se.len(), "{name} names");
    }
}
