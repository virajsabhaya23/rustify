//! Special functions: error function, gamma family, incomplete beta/gamma,
//! Bessel functions, the Riemann zeta function and the Lambert W branches.
//!
//! ```
//! use numforge::special;
//!
//! assert!((special::ln_gamma(0.5)? - 0.572_364_942_924_700_1).abs() < 1e-14);
//! assert!((special::erfc(2.0)? - 0.004_677_734_981_047_266).abs() < 5e-15);
//! // Identities are checked in the test-suite, not just point values.
//! let x = 0.7;
//! assert!((special::gammainc_p(2.5, x)? + special::gammainc_q(2.5, x)? - 1.0).abs() < 1e-15);
//! # Ok::<(), numforge::Error>(())
//! ```
//!
//! Sources: the Stirling series for `ln_gamma`, Lentz's continued fractions for
//! the incomplete beta and gamma functions,
//! Abramowitz & Stegun 9.4 for Bessel `J`/`Y`, Euler–Maclaurin for `zeta`, and
//! safeguarded Newton for Lambert `W`.

use crate::util::{bisect, finite};
use crate::{Error, Result};

/// Euler–Mascheroni constant.
pub const EULER_GAMMA: f64 = 0.577_215_664_901_532_9;

const PI: f64 = core::f64::consts::PI;

// ---------------------------------------------------------------------------
// ln_gamma
// ---------------------------------------------------------------------------

/// Shift threshold for the Stirling series. Above it the asymptotic expansion
/// reaches machine precision with the Bernoulli terms below.
const STIRLING_SHIFT: f64 = 8.0;

/// `ln Γ(x)` for `x > 0`, without validation.
///
/// Small arguments are shifted up with the exact recurrence `Γ(x+1) = x·Γ(x)`
/// and then evaluated with the Stirling series, whose relative error at
/// `x = 8` is below `1e-16`. This is slower than a 9-term Lanczos
/// approximation (which is only good to ~`1e-10`) but roughly six orders of
/// magnitude more accurate, which is what the crate's accuracy contract needs.
fn ln_gamma_pos(x: f64) -> f64 {
    if x < STIRLING_SHIFT {
        let mut prod = 1.0;
        let mut y = x;
        while y < STIRLING_SHIFT {
            prod *= y;
            y += 1.0;
        }
        return stirling(y) - prod.ln();
    }
    stirling(x)
}

/// Stirling series for `ln Γ(x)` with Bernoulli terms through `B16`.
fn stirling(x: f64) -> f64 {
    let inv = 1.0 / x;
    let u = inv * inv;
    (x - 0.5) * x.ln() - x
        + 0.5 * (2.0 * PI).ln()
        + inv
            * (1.0 / 12.0
                + u * (-1.0 / 360.0
                    + u * (1.0 / 1260.0
                        + u * (-1.0 / 1680.0
                            + u * (1.0 / 1188.0
                                + u * (-691.0 / 360_360.0
                                    + u * (1.0 / 156.0 + u * (-3617.0 / 122_400.0))))))))
}

/// Natural logarithm of the gamma function.
///
/// For negative non-integer `x`, `Γ(x)` is negative, so this returns
/// `ln|Γ(x)|` (the analytic continuation of `lgamma` used by C and `SciPy`);
/// combine it with [`gamma`] when the sign matters.
///
/// # Errors
///
/// Returns [`Error::NonFinite`] for non-finite input and [`Error::Domain`] at
/// the poles `0, -1, -2, …`.
///
/// ```
/// use numforge::special;
/// assert!((special::ln_gamma(10.0)? - 12.801_827_480_081_469).abs() < 1e-13);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn ln_gamma(x: f64) -> Result<f64> {
    finite(x, "ln_gamma")?;
    if x <= 0.0 && x.fract() == 0.0 {
        return Err(Error::Domain {
            what: "ln_gamma",
            value: x,
        });
    }
    if x < 0.5 {
        let s = (PI * x).sin().abs();
        if s == 0.0 {
            return Err(Error::Domain {
                what: "ln_gamma",
                value: x,
            });
        }
        return Ok((PI / s).ln() - ln_gamma_pos(1.0 - x));
    }
    Ok(ln_gamma_pos(x))
}

/// Gamma function.
///
/// Values overflow to `±∞` beyond `|x| ≈ 171.6` (as in `SciPy`) rather than
/// yielding `NaN`.
///
/// # Errors
///
/// Same domain rules as [`ln_gamma`].
///
/// ```
/// use numforge::special;
/// assert!((special::gamma(0.5)? - std::f64::consts::PI.sqrt()).abs() < 1e-14);
/// assert!(special::gamma(-0.5)? < 0.0); // Γ(-1/2) = -2√π
/// assert!(special::gamma(0.0).is_err());
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn gamma(x: f64) -> Result<f64> {
    let l = ln_gamma(x)?;
    if x < 0.0 {
        // Reflection was taken with |sin|, so restore the sign here.  For
        // -1 < x < 0 the true value is negative; the general rule is that the
        // sign of Γ(x) is the sign of sin(πx) * sign of Γ(1-x) = sign(sin πx).
        let s = (PI * x).sin();
        Ok(if s < 0.0 { -l.exp() } else { l.exp() })
    } else {
        Ok(l.exp())
    }
}

/// Digamma function `ψ(x) = d/dx ln Γ(x)`.
///
/// # Errors
///
/// Returns [`Error::Domain`] at the poles `0, -1, -2, …`.
///
/// ```
/// use numforge::special;
/// assert!((special::digamma(1.0)? + 0.577_215_664_901_532_9).abs() < 1e-14);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn digamma(x: f64) -> Result<f64> {
    finite(x, "digamma")?;
    if x <= 0.0 && x.fract() == 0.0 {
        return Err(Error::Domain {
            what: "digamma",
            value: x,
        });
    }
    if x < 0.5 {
        // Reflection: ψ(x) = ψ(1-x) - π cot(πx).
        let cot = (PI * x).cos() / (PI * x).sin();
        return Ok(digamma(1.0 - x)? - PI * cot);
    }
    let mut y = x;
    let mut result = 0.0;
    // ψ's asymptotic series loses accuracy much faster than ln Γ's; shifting to
    // 20 makes the first omitted term ~5e-18.
    while y < 20.0 {
        result -= 1.0 / y;
        y += 1.0;
    }
    // Asymptotic expansion for y >= 10.
    let inv = 1.0 / y;
    let inv2 = inv * inv;
    Ok(result + y.ln()
        - 0.5 * inv
        - inv2
            * (1.0 / 12.0
                - inv2
                    * (1.0 / 120.0
                        - inv2 * (1.0 / 252.0 - inv2 * (1.0 / 240.0 - inv2 * (5.0 / 660.0))))))
}

/// Logarithm of the beta function, `ln B(a, b)`.
///
/// # Errors
///
/// Returns [`Error::Domain`] unless `a > 0` and `b > 0`.
///
/// ```
/// use numforge::special;
/// assert!((special::ln_beta(1.0, 2.0)? - (0.5f64).ln()).abs() < 1e-14);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn ln_beta(a: f64, b: f64) -> Result<f64> {
    finite(a, "ln_beta.a")?;
    finite(b, "ln_beta.b")?;
    if a <= 0.0 || b <= 0.0 {
        return Err(Error::Domain {
            what: "ln_beta",
            value: if a <= 0.0 { a } else { b },
        });
    }
    Ok(ln_beta_pos(a, b))
}

/// `ln B(a, b)` without validation.
///
/// The direct difference `ln Γ(a) + ln Γ(b) - ln Γ(a + b)` loses about
/// `1e-9` absolute once the logs reach `1e6` (a Student-t tail at one million
/// degrees of freedom is the practical case). When one shape is at most 1 and
/// the other at least `1e4`, the asymptotic difference below avoids forming
/// the large logs at all and stays at machine precision.
fn ln_beta_pos(a: f64, b: f64) -> f64 {
    if a >= 1.0e4 && b <= 1.0 {
        return ln_beta_large_small(a, b);
    }
    if b >= 1.0e4 && a <= 1.0 {
        return ln_beta_large_small(b, a);
    }
    ln_gamma_pos(a) + ln_gamma_pos(b) - ln_gamma_pos(a + b)
}

/// `ln B(x, s)` for large `x` and `s <= 1`.
///
/// From Stirling's series:
///
/// ```text
/// ln Γ(x+s) - ln Γ(x) = s ln x + (x+s-1/2) ln(1+s/x) - s
///   + 1/(12(x+s)) - 1/(12x) - 1/(360(x+s)^3) + 1/(360x^3) + ...
/// ```
///
/// and `ln B = ln Γ(s) - (ln Γ(x+s) - ln Γ(x))`.
fn ln_beta_large_small(x: f64, s: f64) -> f64 {
    let correction = 1.0 / (12.0 * x) - 1.0 / (12.0 * (x + s)) + 1.0 / (360.0 * (x + s).powi(3))
        - 1.0 / (360.0 * x.powi(3));
    ln_gamma_pos(s) - s * x.ln() - (x + s - 0.5) * (s / x).ln_1p() + s + correction
}

/// Beta function `B(a, b)`.
///
/// # Errors
///
/// Returns [`Error::Domain`] unless `a > 0` and `b > 0`.
///
/// ```
/// use numforge::special;
/// assert!((special::beta(2.0, 3.0)? - 1.0 / 12.0).abs() < 1e-15);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn beta(a: f64, b: f64) -> Result<f64> {
    Ok(ln_beta(a, b)?.exp())
}

// ---------------------------------------------------------------------------
// Incomplete beta / gamma
// ---------------------------------------------------------------------------

/// Continued fraction for the incomplete beta function (modified Lentz).
fn betacf(a: f64, b: f64, x: f64) -> f64 {
    const MAX_IT: usize = 500;
    const TINY: f64 = 1e-300;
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
    for m in 1..=MAX_IT {
        let m_f = m as f64;
        let m2 = 2.0 * m_f;
        // Even step.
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
        // Odd step.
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
        if (del - 1.0).abs() < 1e-16 {
            break;
        }
    }
    h
}

/// Regularised incomplete beta function `I_x(a, b)`.
///
/// # Errors
///
/// Returns [`Error::Domain`] unless `a > 0`, `b > 0` and `0 ≤ x ≤ 1`.
///
/// ```
/// use numforge::special;
/// // I_x(1, 1) is the identity on [0, 1].
/// assert!((special::betainc(1.0, 1.0, 0.37)? - 0.37).abs() < 1e-15);
/// assert!(special::betainc(1.0, 1.0, 1.5).is_err());
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn betainc(a: f64, b: f64, x: f64) -> Result<f64> {
    validate_beta(a, b, x)?;
    if x == 0.0 {
        return Ok(0.0);
    }
    if x == 1.0 {
        return Ok(1.0);
    }
    let front = beta_front(a, b, x);
    let value = if x < beta_branch_point(a, b) {
        front * betacf(a, b, x) / a
    } else {
        1.0 - front * betacf(b, a, 1.0 - x) / b
    };
    Ok(value.clamp(0.0, 1.0))
}

/// Upper regularised incomplete beta function `1 - I_x(a, b)`.
///
/// The branch that makes the requested tail the **direct** continued fraction
/// is selected, so a tail near zero is not the difference of two nearly equal
/// numbers. `betainc(2, 10, 0.99)` rounds to `1` because its complement is
/// `1.09e-19`; this function returns the complement.
///
/// # Errors
///
/// Returns [`Error::Domain`] unless `a > 0`, `b > 0` and `0 ≤ x ≤ 1`.
///
/// ```
/// use numforge::special;
/// assert!((special::betainc_q(2.0, 3.0, 0.5)? - 0.3125).abs() < 1e-15);
/// assert!((special::betainc(2.0, 3.0, 0.5)? + special::betainc_q(2.0, 3.0, 0.5)? - 1.0).abs() < 1e-15);
/// assert!(special::betainc(2.0, 10.0, 0.99)? == 1.0);
/// assert!(special::betainc_q(2.0, 10.0, 0.99)? > 0.0);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn betainc_q(a: f64, b: f64, x: f64) -> Result<f64> {
    validate_beta(a, b, x)?;
    if x == 0.0 {
        return Ok(1.0);
    }
    if x == 1.0 {
        return Ok(0.0);
    }
    let front = beta_front(a, b, x);
    let value = if x < beta_branch_point(a, b) {
        1.0 - front * betacf(a, b, x) / a
    } else {
        front * betacf(b, a, 1.0 - x) / b
    };
    Ok(value.clamp(0.0, 1.0))
}

fn validate_beta(a: f64, b: f64, x: f64) -> Result<()> {
    finite(a, "beta.a")?;
    finite(b, "beta.b")?;
    finite(x, "beta.x")?;
    if a <= 0.0 || b <= 0.0 {
        return Err(Error::Domain {
            what: "beta shape",
            value: if a <= 0.0 { a } else { b },
        });
    }
    if !(0.0..=1.0).contains(&x) {
        return Err(Error::Domain {
            what: "beta.x",
            value: x,
        });
    }
    Ok(())
}

/// Branch point shared by [`betainc`] and [`betainc_q`]: below it the lower
/// tail is the direct continued fraction, above it the upper tail is.
///
/// `StudentT::tail` selects the same side, so the two modules cannot drift
/// apart on which argument is safe to form.
pub(crate) fn beta_branch_point(a: f64, b: f64) -> f64 {
    (a + 1.0) / (a + b + 2.0)
}

fn beta_front(a: f64, b: f64, x: f64) -> f64 {
    (a * x.ln() + b * (1.0 - x).ln() - ln_beta_pos(a, b)).exp()
}

/// Series representation of the lower regularised incomplete gamma `P(a, x)`.
fn gser(a: f64, x: f64) -> f64 {
    let ln_pref = -x + a * x.ln() - ln_gamma_pos(a);
    let mut ap = a;
    let mut del = 1.0 / a;
    let mut sum = del;
    for _ in 0..1000 {
        ap += 1.0;
        del *= x / ap;
        sum += del;
        if del.abs() < sum.abs() * 1e-17 {
            break;
        }
    }
    sum * ln_pref.exp()
}

/// Continued fraction for the upper regularised incomplete gamma `Q(a, x)`.
fn gcf(a: f64, x: f64) -> f64 {
    const TINY: f64 = 1e-300;
    let ln_pref = -x + a * x.ln() - ln_gamma_pos(a);
    let mut b = x + 1.0 - a;
    let mut c = 1.0 / TINY;
    let mut d = 1.0 / b;
    let mut h = d;
    for i in 1..1000 {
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
        if (del - 1.0).abs() < 1e-16 {
            break;
        }
    }
    h * ln_pref.exp()
}

/// Lower regularised incomplete gamma function `P(a, x) = γ(a, x)/Γ(a)`.
///
/// # Errors
///
/// Returns [`Error::Domain`] unless `a > 0` and `x ≥ 0`.
///
/// ```
/// use numforge::special;
/// // P(1, x) = 1 - e^{-x}.
/// assert!((special::gammainc_p(1.0, 2.0)? - (1.0 - (-2.0f64).exp())).abs() < 1e-14);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn gammainc_p(a: f64, x: f64) -> Result<f64> {
    finite(a, "gammainc_p.a")?;
    finite(x, "gammainc_p.x")?;
    if a <= 0.0 || x < 0.0 {
        return Err(Error::Domain {
            what: "gammainc_p",
            value: if a <= 0.0 { a } else { x },
        });
    }
    if x == 0.0 {
        return Ok(0.0);
    }
    let p = if x < a + 1.0 {
        gser(a, x)
    } else {
        1.0 - gcf(a, x)
    };
    Ok(p.clamp(0.0, 1.0))
}

/// Upper regularised incomplete gamma function `Q(a, x) = Γ(a, x)/Γ(a)`.
///
/// # Errors
///
/// Returns [`Error::Domain`] unless `a > 0` and `x ≥ 0`.
///
/// ```
/// use numforge::special;
/// for x in [0.1, 1.0, 5.0] {
///     assert!((special::gammainc_p(3.0, x)? + special::gammainc_q(3.0, x)? - 1.0).abs() < 1e-15);
/// }
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn gammainc_q(a: f64, x: f64) -> Result<f64> {
    finite(a, "gammainc_q.a")?;
    finite(x, "gammainc_q.x")?;
    if a <= 0.0 || x < 0.0 {
        return Err(Error::Domain {
            what: "gammainc_q",
            value: if a <= 0.0 { a } else { x },
        });
    }
    if x == 0.0 {
        return Ok(1.0);
    }
    let q = if x < a + 1.0 {
        1.0 - gser(a, x)
    } else {
        gcf(a, x)
    };
    Ok(q.clamp(0.0, 1.0))
}

// ---------------------------------------------------------------------------
// Error function
// ---------------------------------------------------------------------------

/// Maclaurin series for `erf(x)` on `|x| < 2`.
fn erf_series(x: f64) -> f64 {
    let x2 = x * x;
    let mut term = x;
    let mut sum = x;
    for n in 1..80 {
        term *= -x2 / n as f64;
        let add = term / (2 * n + 1) as f64;
        sum += add;
        if add.abs() < 1e-18 * sum.abs() {
            break;
        }
    }
    core::f64::consts::FRAC_2_SQRT_PI * sum
}

/// Error function.
///
/// Accuracy is `1e-15` relative across the range; `erf` saturates to `±1` for
/// `|x| > 6`.
///
/// # Errors
///
/// Fails with [`Error::NonFinite`] when `x` is NaN; infinities saturate to
/// `±1`.
///
/// ```
/// use numforge::special;
/// assert!(special::erf(1.0)? - 1.0 < 1e-15);
/// assert!((special::erf(-0.5)? + special::erf(0.5)?).abs() < 1e-16);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn erf(x: f64) -> Result<f64> {
    if x.is_nan() {
        return Err(Error::NonFinite { what: "erf" });
    }
    if x.is_infinite() {
        return Ok(if x > 0.0 { 1.0 } else { -1.0 });
    }
    if x == 0.0 {
        return Ok(x);
    }
    let ax = x.abs();
    let v = if ax < 2.0 {
        erf_series(ax)
    } else {
        1.0 - gammainc_q(0.5, ax * ax)?
    };
    Ok(if x < 0.0 { -v } else { v })
}

/// Complementary error function `1 - erf(x)`, computed without cancellation.
///
/// # Errors
///
/// Fails with [`Error::NonFinite`] when `x` is NaN; infinities are handled and
/// return `0` or `2`.
///
/// ```
/// use numforge::special;
/// // The far tail keeps full relative precision.
/// assert!((special::erfc(10.0)? / 2.088_487_583_762_545e-45 - 1.0).abs() < 1e-11);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn erfc(x: f64) -> Result<f64> {
    if x.is_nan() {
        return Err(Error::NonFinite { what: "erfc" });
    }
    if x.is_infinite() {
        return Ok(if x > 0.0 { 0.0 } else { 2.0 });
    }
    if x >= 0.0 {
        if x < 2.0 {
            Ok(1.0 - erf_series(x))
        } else {
            gammainc_q(0.5, x * x)
        }
    } else if x > -2.0 {
        Ok(2.0 - erfc(-x)?)
    } else {
        Ok(2.0 - gammainc_q(0.5, x * x)?)
    }
}

// ---------------------------------------------------------------------------
// Bessel functions
// ---------------------------------------------------------------------------

/// Exact power series for `J0`; for `|x| < 8` the largest term is ~113, so
/// the cancellation costs at most a few ulps.
fn j0_series(x: f64) -> f64 {
    let t = -0.25 * x * x;
    let mut term = 1.0;
    let mut sum = 1.0;
    let mut comp = 0.0;
    for k in 1..400 {
        let kf = k as f64;
        term *= t / (kf * kf);
        // Neumaier compensation: the alternating series loses up to ~1e4 ulps
        // near x = 12, and this recovers most of them.
        let s = sum + term;
        if sum.abs() >= term.abs() {
            comp += (sum - s) + term;
        } else {
            comp += (term - s) + sum;
        }
        sum = s;
        if term.abs() < 1e-18 * sum.abs() {
            break;
        }
    }
    sum + comp
}

/// Exact power series for `J1`.
fn j1_series(x: f64) -> f64 {
    let t = -0.25 * x * x;
    let mut term = 0.5 * x;
    let mut sum = term;
    let mut comp = 0.0;
    for k in 1..400 {
        let kf = k as f64;
        term *= t / (kf * (kf + 1.0));
        let s = sum + term;
        if sum.abs() >= term.abs() {
            comp += (sum - s) + term;
        } else {
            comp += (term - s) + sum;
        }
        sum = s;
        if term.abs() < 1e-18 * sum.abs() {
            break;
        }
    }
    sum + comp
}

/// Asymptotic expansion of `J_ν` / `Y_ν` (DLMF 10.17.3).
///
/// Returns `(P, Q)` with
/// `J_ν(z) ≈ sqrt(2/(πz)) (P cos ω − Q sin ω)` and
/// `Y_ν(z) ≈ sqrt(2/(πz)) (P sin ω + Q cos ω)`, where
/// `ω = z − (ν/2 + 1/4)π`.
///
/// The coefficients follow the recurrence
/// `a_k = a_{k−1}·(4ν² − (2k−1)²)/(8k)` (DLMF 10.17.4), so no coefficient
/// table has to be trusted from memory.
fn hankel_pq(nu: f64, z: f64) -> (f64, f64) {
    let mut a = 1.0;
    let mut p = 1.0;
    let mut q = 0.0;
    let mut zpow = 1.0;
    for k in 1..=13 {
        let kf = k as f64;
        a *= (4.0 * nu * nu - (2.0 * kf - 1.0).powi(2)) / (8.0 * kf);
        zpow /= z;
        // The alternating factor is (−1)^floor(k/2): both a_{2j} and a_{2j+1}
        // carry the same sign, and it flips once per *pair*.
        let sign = if (k / 2) % 2 == 0 { 1.0 } else { -1.0 };
        if k % 2 == 0 {
            p += sign * a * zpow;
        } else {
            q += sign * a * zpow;
        }
    }
    (p, q)
}

/// `J_ν(z)` from the Hankel expansion; intended for `z ≥ 12`.
fn bessel_j_asym(nu: f64, z: f64) -> f64 {
    let (p, q) = hankel_pq(nu, z);
    let omega = z - (0.5 * nu + 0.25) * PI;
    (2.0 / (PI * z)).sqrt() * (p * omega.cos() - q * omega.sin())
}

/// `Y_ν(z)` from the Hankel expansion; intended for `z ≥ 12`.
fn bessel_y_asym(nu: f64, z: f64) -> f64 {
    let (p, q) = hankel_pq(nu, z);
    let omega = z - (0.5 * nu + 0.25) * PI;
    (2.0 / (PI * z)).sqrt() * (p * omega.sin() + q * omega.cos())
}

/// Bessel function of the first kind, order 0.
///
/// # Accuracy
///
/// `1e-12` relative for `|x| < 12` (exact, compensated power series) and `2e-8` above
/// (Abramowitz & Stegun 9.4 asymptotic form). Full double precision at large
/// arguments needs the Cephes coefficient tables or a dedicated
/// special-function library; that is a 0.2 item (see `ROADMAP.md`).
///
/// # Errors
///
/// Fails with [`Error::NonFinite`] when `x` is NaN or infinite.
///
/// ```
/// use numforge::special;
/// assert!((special::bessel_j0(1.0)? - 0.765_197_686_557_966_6).abs() < 1e-12);
/// assert!((special::bessel_j0(0.0)? - 1.0).abs() < 1e-15);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn bessel_j0(x: f64) -> Result<f64> {
    finite(x, "bessel_j0")?;
    let ax = x.abs();
    if ax < 12.0 {
        return Ok(j0_series(x));
    }
    if ax > 1e8 {
        return Ok(0.0);
    }
    Ok(bessel_j_asym(0.0, ax))
}

/// Bessel function of the first kind, order 1.
///
/// # Accuracy
///
/// `1e-12` relative for `|x| < 12`, `2e-8` above; same caveat as [`bessel_j0`].
///
/// # Errors
///
/// Fails with [`Error::NonFinite`] when `x` is NaN or infinite.
///
/// ```
/// use numforge::special;
/// assert!((special::bessel_j1(1.0)? - 0.440_050_585_744_933_5).abs() < 1e-12);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn bessel_j1(x: f64) -> Result<f64> {
    finite(x, "bessel_j1")?;
    let ax = x.abs();
    let v = if ax < 12.0 {
        j1_series(ax)
    } else if ax > 1e8 {
        0.0
    } else {
        bessel_j_asym(1.0, ax)
    };
    Ok(if x < 0.0 { -v } else { v })
}

/// Bessel function of the first kind of integer order `n`.
///
/// Uses upward recurrence when `|x| > n` (stable in that regime) and Miller's
/// normalised downward recurrence otherwise, which is stable for every order.
///
/// # Errors
///
/// [`Error::NonFinite`] for non-finite `x`.
///
/// ```
/// use numforge::special;
/// assert!((special::bessel_jn(2, 1.0)? - 0.114_903_484_931_900_47).abs() < 1e-12);
/// assert!((special::bessel_jn(-1, 1.0)? + 0.440_050_585_744_933_5).abs() < 1e-12);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn bessel_jn(n: i32, x: f64) -> Result<f64> {
    finite(x, "bessel_jn")?;
    let order = n.unsigned_abs() as usize;
    let ax = x.abs();
    let value = match order {
        0 => bessel_j0(ax)?,
        1 => bessel_j1(ax)?,
        _ => {
            if ax == 0.0 {
                0.0
            } else if ax > order as f64 {
                let mut jm = bessel_j0(ax)?;
                let mut j = bessel_j1(ax)?;
                for k in 1..order {
                    let jp = (2.0 * k as f64 / ax) * j - jm;
                    jm = j;
                    j = jp;
                }
                j
            } else {
                let m = order + 20 + (2.0 * (order as f64).sqrt()) as usize;
                let mut b = vec![0.0f64; m + 2];
                b[m] = 1.0;
                for k in (1..=m).rev() {
                    b[k - 1] = (2.0 * k as f64 / ax) * b[k] - b[k + 1];
                }
                // J0 + 2(J2 + J4 + ...) = 1 fixes the arbitrary scale.
                let mut norm = b[0];
                let mut k = 2;
                while k <= m {
                    norm += 2.0 * b[k];
                    k += 2;
                }
                b[order] / norm
            }
        }
    };
    let signed = if n < 0 && order % 2 == 1 {
        -value
    } else {
        value
    };
    Ok(if x < 0.0 && order % 2 == 1 {
        -signed
    } else {
        signed
    })
}

/// Bessel function of the second kind, order 0 (Neumann function).
///
/// # Errors
///
/// Returns [`Error::Domain`] for `x ≤ 0`.
///
/// # Accuracy
///
/// `1e-12` relative for `x < 12` (exact series), `2e-8` above (asymptotic).
///
/// ```
/// use numforge::special;
/// assert!((special::bessel_y0(1.0)? - 0.088_256_964_215_676_96).abs() < 1e-12);
/// assert!(special::bessel_y0(0.0).is_err());
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn bessel_y0(x: f64) -> Result<f64> {
    finite(x, "bessel_y0")?;
    if x <= 0.0 {
        return Err(Error::Domain {
            what: "bessel_y0",
            value: x,
        });
    }
    if x < 12.0 {
        // DLMF 10.8.1 for n = 0, with H_k harmonic numbers.
        let t = (x / 2.0) * (x / 2.0);
        let mut h = 0.0;
        let mut fact = 1.0; // k!
        let mut pow = t; // (x/2)^{2k}
        let mut series = 0.0;
        for k in 1..=60 {
            h += 1.0 / k as f64;
            if k > 1 {
                fact *= k as f64;
                pow *= t;
            }
            let term = h * pow / (fact * fact);
            series += if k % 2 == 1 { term } else { -term };
            if term < 1e-17 * series.abs().max(1e-300) {
                break;
            }
        }
        let j0 = j0_series(x);
        Ok((2.0 / PI) * ((x / 2.0).ln() + EULER_GAMMA) * j0 + (2.0 / PI) * series)
    } else {
        Ok(bessel_y_asym(0.0, x))
    }
}

/// Bessel function of the second kind, order 1.
///
/// Computed from the Wronskian `Y1 = (Y0·J1 - 2/(πx)) / J0`, falling back to
/// the asymptotic form near the zeros of `J0`.
///
/// # Errors
///
/// Returns [`Error::Domain`] for `x ≤ 0`.
///
/// ```
/// use numforge::special;
/// assert!((special::bessel_y1(1.0)? + 0.781_212_821_300_288_7).abs() < 1e-11);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn bessel_y1(x: f64) -> Result<f64> {
    finite(x, "bessel_y1")?;
    if x <= 0.0 {
        return Err(Error::Domain {
            what: "bessel_y1",
            value: x,
        });
    }
    if x >= 12.0 {
        return Ok(bessel_y_asym(1.0, x));
    }
    let j0 = j0_series(x);
    if j0.abs() < 1e-3 {
        // Near a zero of J0 the Wronskian quotient is ill-conditioned.
        return Ok(bessel_y_asym(1.0, x));
    }
    let j1 = j1_series(x);
    let y0 = bessel_y0(x)?;
    Ok((y0 * j1 - 2.0 / (PI * x)) / j0)
}

// ---------------------------------------------------------------------------
// Zeta
// ---------------------------------------------------------------------------

/// Bernoulli numbers `B_2 … B_16`.
const BERNOULLI: [f64; 8] = [
    1.0 / 6.0,
    -1.0 / 30.0,
    1.0 / 42.0,
    -1.0 / 30.0,
    5.0 / 66.0,
    -691.0 / 2730.0,
    7.0 / 6.0,
    -3617.0 / 510.0,
];

/// Euler–Maclaurin evaluation of `ζ(s)` for `s > 0`, `s ≠ 1`.
fn zeta_em(s: f64) -> f64 {
    const N: usize = 24;
    let mut sum = 0.0;
    for k in 1..N {
        sum += (k as f64).powf(-s);
    }
    let n = N as f64;
    sum += n.powf(1.0 - s) / (s - 1.0);
    sum += 0.5 * n.powf(-s);
    let mut fact = 2.0; // (2j)!
    for j in 1..=8usize {
        if j > 1 {
            fact *= ((2 * j - 1) * (2 * j)) as f64;
        }
        let mut rising = 1.0;
        for m in 0..(2 * j - 1) {
            rising *= s + m as f64;
        }
        sum += BERNOULLI[j - 1] / fact * rising * n.powf(-s - (2 * j) as f64 + 1.0);
    }
    sum
}

/// Riemann zeta function.
///
/// # Errors
///
/// Returns [`Error::Domain`] at the pole `s = 1` and for non-finite input.
///
/// ```
/// use numforge::special;
/// assert!((special::zeta(2.0)? - std::f64::consts::PI.powi(2) / 6.0).abs() < 1e-14);
/// assert!((special::zeta(-1.0)? + 1.0 / 12.0).abs() < 1e-14);
/// assert!(special::zeta(1.0).is_err());
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn zeta(s: f64) -> Result<f64> {
    finite(s, "zeta")?;
    if s == 1.0 {
        return Err(Error::Domain {
            what: "zeta",
            value: s,
        });
    }
    // ζ(0) = -1/2 is the removable limit of the functional equation, where
    // sin(πs/2) and the pole of ζ(1-s) cancel; evaluate it directly.
    if s == 0.0 {
        return Ok(-0.5);
    }
    if s > 0.0 {
        return Ok(zeta_em(s));
    }
    // Functional equation: ζ(s) = 2^s π^{s-1} sin(πs/2) Γ(1-s) ζ(1-s).
    let one_minus = 1.0 - s;
    let g = ln_gamma_pos(one_minus);
    Ok(2.0f64.powf(s) * PI.powf(s - 1.0) * (PI * s / 2.0).sin() * g.exp() * zeta_em(one_minus))
}

// ---------------------------------------------------------------------------
// Lambert W
// ---------------------------------------------------------------------------

/// Lambert `W` on the principal branch, solving `w·e^w = x`.
///
/// # Errors
///
/// Returns [`Error::Domain`] for `x < -1/e`.
///
/// ```
/// use numforge::special;
/// let w = special::lambert_w0(1.0)?;
/// assert!((w * w.exp() - 1.0).abs() < 1e-15);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn lambert_w0(x: f64) -> Result<f64> {
    finite(x, "lambert_w0")?;
    let min = -1.0 / core::f64::consts::E;
    if x < min {
        return Err(Error::Domain {
            what: "lambert_w0",
            value: x,
        });
    }
    if x == min {
        return Ok(-1.0);
    }
    if x == 0.0 {
        return Ok(0.0);
    }
    // W0 is increasing on [-1, ∞), with W0(x) < ln(x + 1) for x > 0 and
    // W0(x) < 0 for x < 0.  Start from the midpoint and safeguard with the
    // bracket so Newton can never leave it.
    let (mut lo, mut hi) = if x > 0.0 {
        (-1.0, (x + 1.0).ln())
    } else {
        (-1.0, 0.0)
    };
    let mut w = 0.5 * (lo + hi);
    for _ in 0..200 {
        let ew = w.exp();
        let f = w * ew - x;
        if f > 0.0 {
            hi = hi.min(w);
        } else {
            lo = lo.max(w);
        }
        let d = ew * (w + 1.0);
        let mut next = if d.abs() > 1e-300 {
            w - f / d
        } else {
            0.5 * (lo + hi)
        };
        if !(lo..=hi).contains(&next) {
            next = 0.5 * (lo + hi);
        }
        if (next - w).abs() <= 4.0 * f64::EPSILON * (1.0 + w.abs()) {
            return Ok(next);
        }
        w = next;
    }
    Ok(w)
}

/// Lambert `W` on the `-1` branch, solving `w·e^w = x` with `w ≤ -1`.
///
/// Returns `-∞` at `x = 0`, matching the limit of the branch.
///
/// # Errors
///
/// Returns [`Error::Domain`] outside `[-1/e, 0)`.
///
/// ```
/// use numforge::special;
/// let w = special::lambert_wm1(-0.1)?;
/// assert!(w <= -1.0);
/// assert!((w * w.exp() + 0.1).abs() < 1e-15);
/// # Ok::<(), numforge::Error>(())
/// ```
pub fn lambert_wm1(x: f64) -> Result<f64> {
    finite(x, "lambert_wm1")?;
    let min = -1.0 / core::f64::consts::E;
    if x >= 0.0 {
        return Err(Error::Domain {
            what: "lambert_wm1",
            value: x,
        });
    }
    if x < min {
        return Err(Error::Domain {
            what: "lambert_wm1",
            value: x,
        });
    }
    if x == min {
        return Ok(-1.0);
    }
    // On this branch g(w) = w e^w - x is *decreasing* in w, with g > 0 far to
    // the left and g(-1) < 0.  Bracket first, then safeguarded Newton.
    let mut lo: f64 = -2.0;
    while lo * lo.exp() - x <= 0.0 && lo > -1e300 {
        lo *= 2.0;
    }
    let mut hi = -1.0;
    let mut w = 0.5 * (lo + hi);
    for _ in 0..300 {
        let ew = w.exp();
        let f = w * ew - x;
        if f > 0.0 {
            lo = lo.max(w);
        } else {
            hi = hi.min(w);
        }
        let d = ew * (w + 1.0);
        let mut next = if d.abs() > 1e-300 {
            w - f / d
        } else {
            0.5 * (lo + hi)
        };
        if !(lo..=hi).contains(&next) || next >= -1.0 {
            next = 0.5 * (lo + hi);
        }
        if (next - w).abs() <= 4.0 * f64::EPSILON * (1.0 + w.abs()) {
            return Ok(next);
        }
        w = next;
    }
    // Fall back to pure bisection, which is guaranteed to converge here.
    Ok(bisect(&|v: f64| v * v.exp() - x, lo, hi, 1e-15, 300).map_or(w, |(root, _)| root))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(a: f64, b: f64) -> f64 {
        ((a - b) / b.abs().max(f64::MIN_POSITIVE)).abs()
    }

    #[test]
    fn ln_gamma_reference_values() {
        assert!(rel(ln_gamma(0.5).unwrap(), 0.572_364_942_924_700_1) < 1e-14);
        assert!(ln_gamma(1.0).unwrap().abs() < 1e-14);
        assert!(rel(ln_gamma(10.0).unwrap(), 12.801_827_480_081_469) < 1e-14);
        assert!(rel(ln_gamma(171.0).unwrap(), 706.573_062_245_787_4) < 1e-13);
        assert!(rel(ln_gamma(-0.5).unwrap(), 1.265_512_123_484_645_4) < 1e-13);
    }

    #[test]
    fn ln_gamma_is_continuous_at_the_shift_boundary() {
        for x in [7.5, 7.999_999, 8.0, 8.000_001, 15.0, 15.5, 100.0] {
            let a = ln_gamma(x).unwrap();
            let b = ln_gamma(x + 1e-9).unwrap();
            assert!((a - b).abs() < 1e-7, "discontinuity near {x}: {a} vs {b}");
        }
    }

    #[test]
    fn ln_gamma_rejects_poles() {
        assert_eq!(
            ln_gamma(0.0),
            Err(Error::Domain {
                what: "ln_gamma",
                value: 0.0
            })
        );
        assert!(ln_gamma(-3.0).is_err());
        assert_eq!(
            ln_gamma(f64::NAN),
            Err(Error::NonFinite { what: "ln_gamma" })
        );
    }

    #[test]
    fn gamma_signs_and_values() {
        assert!(rel(gamma(0.5).unwrap(), PI.sqrt()) < 1e-14);
        assert!(rel(gamma(5.0).unwrap(), 24.0) < 1e-14);
        assert!(rel(gamma(-0.5).unwrap(), -2.0 * PI.sqrt()) < 1e-13);
        assert!(gamma(200.0).unwrap().is_infinite());
    }

    #[test]
    fn digamma_values() {
        assert!(rel(digamma(1.0).unwrap(), -EULER_GAMMA) < 1e-15);
        assert!(rel(digamma(0.5).unwrap(), -1.963_510_026_021_423_5) < 1e-14);
        assert!(rel(digamma(10.0).unwrap(), 2.251_752_589_066_721) < 1e-14);
        assert!(digamma(-0.5).is_ok());
        assert!(digamma(0.0).is_err());
    }

    #[test]
    fn incomplete_beta_identities() {
        for (a, b) in [(0.5, 0.5), (2.0, 3.0), (10.0, 0.7), (1.0, 1.0)] {
            assert!(betainc(a, b, 0.0).unwrap().abs() < 1e-16);
            assert!((betainc(a, b, 1.0).unwrap() - 1.0).abs() < 1e-16);
            let x = 0.3;
            let sum = betainc(a, b, x).unwrap() + betainc(b, a, 1.0 - x).unwrap();
            assert!((sum - 1.0).abs() < 1e-14, "symmetry failed for {a},{b}");
        }
        assert!((betainc(2.0, 2.0, 0.5).unwrap() - 0.5).abs() < 1e-15);
        // I_x(2,3) = 6x^2 - 8x^3 + 3x^4
        let x = 0.37f64;
        let closed = 6.0 * x * x - 8.0 * x * x * x + 3.0 * x.powi(4);
        assert!(rel(betainc(2.0, 3.0, x).unwrap(), closed) < 1e-14);
    }

    #[test]
    fn incomplete_gamma_identities() {
        for (a, x) in [(1.0, 0.5), (2.5, 1.0), (10.0, 3.0), (0.5, 5.0)] {
            let p = gammainc_p(a, x).unwrap();
            let q = gammainc_q(a, x).unwrap();
            assert!((p + q - 1.0).abs() < 1e-15, "P+Q != 1 at {a},{x}");
        }
        let x = 1.3;
        assert!(rel(gammainc_p(1.0, x).unwrap(), 1.0 - (-x).exp()) < 1e-14);
        assert!(rel(gammainc_p(2.0, x).unwrap(), 1.0 - (-x).exp() * (1.0 + x)) < 1e-14);
        assert_eq!(
            gammainc_p(-1.0, 1.0),
            Err(Error::Domain {
                what: "gammainc_p",
                value: -1.0
            })
        );
    }

    #[test]
    fn erf_reference_values() {
        assert!(rel(erf(1.0).unwrap(), 0.842_700_792_949_714_9) < 1e-15);
        assert!(rel(erf(0.5).unwrap(), 0.520_499_877_813_046_5) < 1e-15);
        assert!(rel(erf(2.0).unwrap(), 0.995_322_265_018_952_7) < 1e-15);
        assert!(rel(erf(3.0).unwrap(), 0.999_977_909_503_001_4) < 1e-15);
        assert!(rel(erf(-1.0).unwrap(), -0.842_700_792_949_714_9) < 1e-15);
        assert!(rel(erfc(2.0).unwrap(), 0.004_677_734_981_047_266) < 5e-15);
        assert!(rel(erfc(0.25).unwrap(), 0.723_673_609_831_763_1) < 5e-15);
        assert!(rel(erfc(10.0).unwrap(), 2.088_487_583_762_545e-45) < 1e-11);
    }

    #[test]
    fn erf_small_argument_keeps_relative_accuracy() {
        // 1 - erfc(x) would lose all digits here; the series does not.
        let v = erf(1e-10).unwrap();
        assert!(rel(v, 1.128_379_167_095_512_6e-10) < 1e-14);
    }

    #[test]
    fn bessel_j_reference_values() {
        assert!((bessel_j0(1.0).unwrap() - 0.765_197_686_557_966_6).abs() < 1e-13);
        assert!((bessel_j0(2.0).unwrap() - 0.223_890_779_141_235_7).abs() < 1e-13);
        assert!((bessel_j0(5.0).unwrap() + 0.177_596_771_314_338_3).abs() < 1e-12);
        assert!((bessel_j0(-2.0).unwrap() - bessel_j0(2.0).unwrap()).abs() < 1e-15);
        assert!((bessel_j1(1.0).unwrap() - 0.440_050_585_744_933_5).abs() < 1e-13);
        assert!((bessel_j1(2.5).unwrap() - 0.497_094_102_464_274_05).abs() < 1e-12);
        assert!((bessel_j1(5.0).unwrap() + 0.327_579_137_591_465_2).abs() < 1e-12);
        assert!((bessel_jn(2, 1.0).unwrap() - 0.114_903_484_931_900_47).abs() < 1e-12);
        assert!((bessel_jn(3, 4.0).unwrap() - 0.430_171_473_875_621_93).abs() < 1e-12);
        assert!((bessel_jn(-2, 1.0).unwrap() - bessel_jn(2, 1.0).unwrap()).abs() < 1e-14);
        // Asymptotic branch above 8: documented 2e-8 bound.
        assert!((bessel_j0(10.0).unwrap() + 0.245_935_764_451_348_35).abs() < 1e-11);
        assert!((bessel_j0(11.9).unwrap() - 0.025_049_441_699_589_562).abs() < 1e-9);
        // Asymptotic branch at and above 12: documented 2e-8 bound.
        assert!((bessel_j0(20.0).unwrap() - 0.167_024_664_340_583_16).abs() < 1e-10);
        assert!((bessel_j1(20.0).unwrap() - 0.066_833_124_175_850_05).abs() < 1e-10);
    }

    #[test]
    fn bessel_y_reference_values() {
        assert!((bessel_y0(1.0).unwrap() - 0.088_256_964_215_676_96).abs() < 1e-12);
        assert!((bessel_y0(2.5).unwrap() - 0.498_070_359_615_231_9).abs() < 1e-12);
        assert!((bessel_y0(5.0).unwrap() + 0.308_517_625_249_033_76).abs() < 1e-11);
        assert!((bessel_y1(1.0).unwrap() + 0.781_212_821_300_288_7).abs() < 1e-11);
        assert!((bessel_y1(5.0).unwrap() - 0.147_863_143_391_226_83).abs() < 1e-11);
        assert!((bessel_y0(10.0).unwrap() - 0.055_671_167_283_599_395).abs() < 1e-10);
        assert!((bessel_y1(10.0).unwrap() - 0.249_015_424_206_953_88).abs() < 1e-10);
        assert!((bessel_y0(20.0).unwrap() - 0.062_640_596_809_383_83).abs() < 1e-10);
        assert!((bessel_y1(20.0).unwrap() + 0.165_511_614_362_521_3).abs() < 1e-10);
        assert!(bessel_y0(-1.0).is_err());
        assert!(bessel_y1(0.0).is_err());
    }

    #[test]
    fn zeta_reference_values() {
        assert!(rel(zeta(2.0).unwrap(), PI * PI / 6.0) < 1e-14);
        assert!(rel(zeta(4.0).unwrap(), PI.powi(4) / 90.0) < 1e-14);
        assert!((zeta(-1.0).unwrap() + 1.0 / 12.0).abs() < 1e-14);
        assert!((zeta(0.5).unwrap() + 1.460_354_508_809_586_8).abs() < 1e-12);
        assert!((zeta(3.0).unwrap() - 1.202_056_903_159_594_2).abs() < 1e-14);
        assert!((zeta(0.0).unwrap() + 0.5).abs() < 1e-15);
        assert!(zeta(1.0).is_err());
        for n in [-2.0, -4.0, -6.0] {
            assert!(zeta(n).unwrap().abs() < 1e-12, "zeta({n}) != 0");
        }
    }

    #[test]
    fn lambert_w_identities() {
        for x in [-0.3, -0.1, 0.0, 0.5, 1.0, 10.0, 1e6] {
            let w = lambert_w0(x).unwrap();
            assert!(rel(w * w.exp(), x) < 1e-12 || x == 0.0, "W0({x}) -> {w}");
        }
        let w = lambert_w0(1.0).unwrap();
        assert!((w - 0.567_143_290_409_783_8).abs() < 1e-14);
        for x in [-0.05, -0.1, -0.2, -0.3] {
            let w = lambert_wm1(x).unwrap();
            assert!(rel(w * w.exp(), x) < 1e-12, "Wm1({x}) -> {w}");
        }
        assert!(lambert_w0(-1.0).is_err());
        assert!(lambert_wm1(0.5).is_err());
    }
}
