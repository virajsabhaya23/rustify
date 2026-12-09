//! Tail probabilities for the t, F and chi-square distributions.
//!
//! The incomplete beta and gamma kernels live in [`numforge::dist`]. This
//! module only maps the statistics `statforge` reports onto the distributions'
//! survival functions, so a tail probability has one implementation and one
//! reference test suite across both crates. `t_crit_975` stays here because it
//! is a bisection on the t tail, not a distribution of its own.

use numforge::dist::{ChiSquared, Continuous, FisherF, Normal, StudentT};

/// Two-sided p-value of a t statistic.
pub(crate) fn t_pvalue(t: f64, df: f64) -> f64 {
    if df <= 0.0 || df.is_nan() || !t.is_finite() {
        return f64::NAN;
    }
    if df > 1.0e7 {
        return norm_two_sided(t.abs());
    }
    match StudentT::new(df) {
        Ok(dist) => (2.0 * dist.sf(t.abs())).clamp(0.0, 1.0),
        Err(_) => f64::NAN,
    }
}

/// Upper-tail p-value of an F statistic.
pub(crate) fn f_pvalue(f: f64, d1: f64, d2: f64) -> f64 {
    if d1 <= 0.0 || d2 <= 0.0 || d1.is_nan() || d2.is_nan() || !f.is_finite() || f < 0.0 {
        return f64::NAN;
    }
    match FisherF::new(d1, d2) {
        Ok(dist) => dist.sf(f).clamp(0.0, 1.0),
        Err(_) => f64::NAN,
    }
}

/// Upper-tail p-value of a chi-square statistic.
pub(crate) fn chi2_pvalue(chi2: f64, df: f64) -> f64 {
    if df <= 0.0 || df.is_nan() || chi2 < 0.0 || !chi2.is_finite() {
        return f64::NAN;
    }
    match ChiSquared::new(df) {
        Ok(dist) => dist.sf(chi2).clamp(0.0, 1.0),
        Err(_) => f64::NAN,
    }
}

/// Two-sided normal tail probability, used as the `df → ∞` limit.
pub(crate) fn norm_two_sided(z: f64) -> f64 {
    (2.0 * Normal::standard().sf(z.abs())).clamp(0.0, 1.0)
}

/// The 97.5th percentile of Student's t, for confidence intervals.
///
/// Bisection on the (monotone) two-sided tail; `1e-10` tolerance is far below
/// the precision any printed table needs.
pub(crate) fn t_crit_975(df: f64) -> f64 {
    if df <= 0.0 || df.is_nan() {
        return f64::NAN;
    }
    let mut lo = 0.0_f64;
    let mut hi = 200.0_f64;
    for _ in 0..200 {
        let mid = f64::midpoint(lo, hi);
        if t_pvalue(mid, df) > 0.05 {
            lo = mid;
        } else {
            hi = mid;
        }
        if hi - lo < 1e-10 {
            break;
        }
    }
    f64::midpoint(lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() < tol, "{a} != {b} (tol {tol})");
    }

    #[test]
    fn t_chi2_and_f_published_critical_values() {
        // Two-sided t(10) at 2.228 is 0.05.
        close(t_pvalue(2.228, 10.0), 0.05, 1e-4);
        // chi2(1) at 3.841 is 0.05.
        close(chi2_pvalue(3.841, 1.0), 0.05, 1e-4);
        // F(1, 10) at 4.965 is 0.05.
        close(f_pvalue(4.965, 1.0, 10.0), 0.05, 1e-4);
        // t(1) has heavy tails; at 12.706 the two-sided p is 0.05.
        close(t_pvalue(12.706, 1.0), 0.05, 1e-4);
    }

    #[test]
    fn pvalues_stay_in_range() {
        for df in [1.0, 2.5, 10.0, 500.0] {
            for t in [0.0, 0.1, 1.0, 3.0, 10.0, 100.0] {
                let p = t_pvalue(t, df);
                assert!((0.0..=1.0).contains(&p), "p={p} for t={t} df={df}");
            }
        }
        for k in [1.0, 2.0, 5.0] {
            for x in [0.0, 0.5, 5.0, 50.0] {
                let p = chi2_pvalue(x, k);
                assert!((0.0..=1.0).contains(&p));
            }
        }
    }

    #[test]
    fn far_tails_stay_positive() {
        // A p-value computed as `1 - cdf` would hit zero here; the direct
        // survival functions keep the upper tail measurable.
        assert!(t_pvalue(100.0, 10.0) > 0.0);
        assert!(chi2_pvalue(1000.0, 1.0) > 0.0);
        assert!(f_pvalue(1000.0, 3.0, 10.0) > 0.0);
        assert!(norm_two_sided(37.0) > 0.0);
    }

    #[test]
    fn critical_value_inverts_the_tail() {
        close(t_crit_975(10.0), 2.228_138_851_0, 1e-6);
        close(t_crit_975(1.0), 12.706_204_762, 1e-6);
    }

    #[test]
    fn symmetric_normal_tails() {
        close(norm_two_sided(0.0), 1.0, 1e-12);
        close(norm_two_sided(1.959_963_984_54), 0.05, 1e-8);
        // The t tail converges to the normal tail as the degrees of freedom grow.
        close(t_pvalue(1.959_963_984_54, 1.0e9), 0.05, 1e-8);
    }

    #[test]
    fn pvalues_match_the_statsmodels_reference() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../tests/golden/pvalue_reference.json"))
                .expect("p-value fixture is valid JSON");
        let fixture = fixture.as_object().expect("p-value fixture is an object");
        let mut checked = 0;
        let mut worst = 0.0_f64;
        let mut worst_key = "";
        for (key, value) in fixture {
            let expected = value.as_f64().expect("reference p-value is a number");
            let parts: Vec<&str> = key.split('|').collect();
            let arg = |index: usize| {
                parts[index]
                    .parse::<f64>()
                    .expect("fixture argument is numeric")
            };
            let actual = match parts[0] {
                "t" | "sm_t" => t_pvalue(arg(2), arg(1)),
                "f" | "sm_f" => f_pvalue(arg(3), arg(1), arg(2)),
                "chi2" | "sm_chi2" => chi2_pvalue(arg(2), arg(1)),
                "norm" => norm_two_sided(arg(1)),
                "tcrit" => t_crit_975(arg(1)),
                other => panic!("unknown fixture kind `{other}`"),
            };
            assert!(actual.is_finite(), "{key}: {actual} is not finite");
            // Relative error: the far tails are the reason this kernel exists,
            // and an absolute tolerance would not see them.
            let relative = (actual - expected).abs() / expected.abs().max(1e-300);
            if relative > worst {
                worst = relative;
                worst_key = key;
            }
            assert!(
                relative <= 1e-10,
                "{key}: {actual:.17e} vs {expected:.17e} (relative {relative:.3e})"
            );
            checked += 1;
        }
        assert_eq!(checked, 145, "p-value fixture count changed");
        for prefix in ["sm_t|", "sm_chi2|", "sm_f|"] {
            assert!(
                fixture.keys().any(|key| key.starts_with(prefix)),
                "missing statsmodels cross-check {prefix}"
            );
        }
        println!(
            "p-values: {checked} references (142 SciPy distributions + 3 statsmodels tests), \
             worst relative error {worst:.1e} at {worst_key}"
        );
    }
}
