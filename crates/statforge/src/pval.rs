//! Tail probabilities for the t, F and chi-square distributions.
//!
//! This is a deliberately small internal module: regularised incomplete beta and
//! gamma functions implemented with the classic continued-fraction expansions
//! (Numerical Recipes §6.2/§6.4), accurate to roughly `1e-14` relative error for
//! the degrees of freedom seen in practice.
//!
//! **Roadmap:** `numforge::dist` will own these kernels in 0.2 and `statforge`
//! will delegate to it. Until that crate is merged the duplication is explicit
//! rather than disguised behind a re-export.

/// Natural log of the gamma function (Lanczos approximation, `g = 7`).
pub(crate) fn ln_gamma(x: f64) -> f64 {
    const COEFFS: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if x < 0.5 {
        // Reflection formula keeps the approximation in its accurate range.
        let pi = std::f64::consts::PI;
        return (pi / (pi * x).sin()).ln() - ln_gamma(1.0 - x);
    }
    let x = x - 1.0;
    let mut a = COEFFS[0];
    let t = x + 7.5;
    for (i, c) in COEFFS.iter().enumerate().skip(1) {
        a += c / (x + i as f64);
    }
    0.5 * (2.0 * std::f64::consts::PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}

/// Continued fraction for the incomplete beta function (modified Lentz).
fn betacf(a: f64, b: f64, x: f64) -> f64 {
    const MAX_ITER: usize = 400;
    const EPS: f64 = 3.0e-16;
    const TINY: f64 = 1.0e-300;

    let qab = a + b;
    let qap = a + 1.0;
    let qam = a - 1.0;
    let mut c = 1.0;
    let mut d = 1.0 - qab * x / qap;
    if d.abs() < TINY {
        d = TINY;
    }
    d = 1.0 / d;
    let mut h = d;

    for m in 1..=MAX_ITER {
        let m_f = m as f64;
        let m2 = 2.0 * m_f;
        let aa = m_f * (b - m_f) * x / ((qam + m2) * (a + m2));
        d = 1.0 + aa * d;
        if d.abs() < TINY {
            d = TINY;
        }
        c = 1.0 + aa / c;
        if c.abs() < TINY {
            c = TINY;
        }
        d = 1.0 / d;
        h *= d * c;

        let aa = -(a + m_f) * (qab + m_f) * x / ((a + m2) * (qap + m2));
        d = 1.0 + aa * d;
        if d.abs() < TINY {
            d = TINY;
        }
        c = 1.0 + aa / c;
        if c.abs() < TINY {
            c = TINY;
        }
        d = 1.0 / d;
        let del = d * c;
        h *= del;
        if (del - 1.0).abs() < EPS {
            break;
        }
    }
    h
}

/// Regularised incomplete beta function `I_x(a, b)`.
pub(crate) fn betainc(a: f64, b: f64, x: f64) -> f64 {
    if !(a > 0.0 && b > 0.0) {
        return f64::NAN;
    }
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let bt = (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln()).exp();
    if x < (a + 1.0) / (a + b + 2.0) {
        bt * betacf(a, b, x) / a
    } else {
        1.0 - bt * betacf(b, a, 1.0 - x) / b
    }
}

/// Series expansion of the regularised lower incomplete gamma function.
fn gser(a: f64, x: f64) -> f64 {
    const MAX_ITER: usize = 1000;
    const EPS: f64 = 3.0e-16;
    let mut ap = a;
    let mut sum = 1.0 / a;
    let mut del = sum;
    for _ in 0..MAX_ITER {
        ap += 1.0;
        del *= x / ap;
        sum += del;
        if del.abs() < sum.abs() * EPS {
            break;
        }
    }
    sum * (-x + a * x.ln() - ln_gamma(a)).exp()
}

/// Continued fraction for the regularised upper incomplete gamma function.
fn gcf(a: f64, x: f64) -> f64 {
    const MAX_ITER: usize = 1000;
    const EPS: f64 = 3.0e-16;
    const TINY: f64 = 1.0e-300;
    let mut b = x + 1.0 - a;
    let mut c = 1.0 / TINY;
    let mut d = 1.0 / b;
    let mut h = d;
    for i in 1..=MAX_ITER {
        let an = -(i as f64) * (i as f64 - a);
        b += 2.0;
        d = an * d + b;
        if d.abs() < TINY {
            d = TINY;
        }
        c = b + an / c;
        if c.abs() < TINY {
            c = TINY;
        }
        d = 1.0 / d;
        let del = d * c;
        h *= del;
        if (del - 1.0).abs() < EPS {
            break;
        }
    }
    (-x + a * x.ln() - ln_gamma(a)).exp() * h
}

/// Regularised upper incomplete gamma function `Q(a, x) = 1 - P(a, x)`.
pub(crate) fn gammainc_q(a: f64, x: f64) -> f64 {
    if a <= 0.0 || x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return 1.0;
    }
    if x < a + 1.0 {
        1.0 - gser(a, x)
    } else {
        gcf(a, x)
    }
}

/// Two-sided p-value of a t statistic.
pub(crate) fn t_pvalue(t: f64, df: f64) -> f64 {
    if df <= 0.0 || df.is_nan() || !t.is_finite() {
        return f64::NAN;
    }
    if df > 1.0e7 {
        return norm_two_sided(t.abs());
    }
    let x = df / (df + t * t);
    betainc(0.5 * df, 0.5, x).clamp(0.0, 1.0)
}

/// Upper-tail p-value of an F statistic.
pub(crate) fn f_pvalue(f: f64, d1: f64, d2: f64) -> f64 {
    if d1 <= 0.0 || d2 <= 0.0 || d1.is_nan() || d2.is_nan() || !f.is_finite() || f < 0.0 {
        return f64::NAN;
    }
    let x = d2 / (d2 + d1 * f);
    betainc(0.5 * d2, 0.5 * d1, x).clamp(0.0, 1.0)
}

/// Upper-tail p-value of a chi-square statistic.
pub(crate) fn chi2_pvalue(chi2: f64, df: f64) -> f64 {
    if df <= 0.0 || df.is_nan() || chi2 < 0.0 || !chi2.is_finite() {
        return f64::NAN;
    }
    gammainc_q(0.5 * df, 0.5 * chi2).clamp(0.0, 1.0)
}

/// Two-sided normal tail probability, used as the `df → ∞` limit.
pub(crate) fn norm_two_sided(z: f64) -> f64 {
    gammainc_q(0.5, 0.5 * z * z).clamp(0.0, 1.0)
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
    fn gamma_matches_factorials() {
        close(ln_gamma(5.0), 24.0_f64.ln(), 1e-12);
        close(ln_gamma(0.5), std::f64::consts::PI.sqrt().ln(), 1e-12);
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
}
