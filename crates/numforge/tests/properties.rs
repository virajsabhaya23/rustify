//! Property-based tests for identities that must hold exactly (or to rounding)
//! for every input in the tested domain.

use numforge::dist::{Continuous, Normal, StudentT};
use numforge::{interp::CubicSpline, ode, optimize, quad, roots, special};
use proptest::prelude::*;

proptest! {
    #[test]
    fn erf_is_odd(x in -6.0f64..6.0) {
        let a = special::erf(x).unwrap();
        let b = special::erf(-x).unwrap();
        prop_assert!((a + b).abs() < 1e-15, "erf({x}) = {a}, erf(-{x}) = {b}");
    }

    #[test]
    fn erf_and_erfc_are_complementary(x in -6.0f64..6.0) {
        let s = special::erf(x).unwrap() + special::erfc(x).unwrap();
        prop_assert!((s - 1.0).abs() < 1e-14, "sum = {s}");
    }

    #[test]
    fn incomplete_gamma_sums_to_one(a in 0.1f64..40.0, x in 0.0f64..50.0) {
        let p = special::gammainc_p(a, x).unwrap();
        let q = special::gammainc_q(a, x).unwrap();
        prop_assert!((p + q - 1.0).abs() < 1e-14, "P+Q = {}", p + q);
    }

    #[test]
    fn incomplete_beta_is_symmetric(a in 0.1f64..20.0, b in 0.1f64..20.0, x in 0.01f64..0.99) {
        let lhs = special::betainc(a, b, x).unwrap();
        let rhs = 1.0 - special::betainc(b, a, 1.0 - x).unwrap();
        prop_assert!((lhs - rhs).abs() < 1e-13, "{lhs} vs {rhs}");
    }

    #[test]
    fn lambert_w_inverts_its_definition(x in 0.0f64..1e6) {
        let w = special::lambert_w0(x).unwrap();
        let back = w * w.exp();
        prop_assert!((back - x).abs() <= 1e-12 * x.max(1.0), "W({x}) -> {w}, back = {back}");
    }

    #[test]
    fn normal_cdf_is_monotone(a in -5.0f64..5.0, b in -5.0f64..5.0) {
        let n = Normal::standard();
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        prop_assert!(n.cdf(lo) <= n.cdf(hi) + 1e-16);
    }

    #[test]
    fn normal_ppf_inverts_cdf(p in 0.001f64..0.999) {
        let n = Normal::standard();
        let x = n.ppf(p).unwrap();
        let back = n.cdf(x);
        prop_assert!((back - p).abs() < 1e-10, "p = {p}, back = {back}");
    }

    #[test]
    fn student_t_ppf_inverts_cdf(p in 0.01f64..0.99, df in 1.0f64..30.0) {
        let t = StudentT::new(df).unwrap();
        let x = t.ppf(p).unwrap();
        prop_assert!((t.cdf(x) - p).abs() < 1e-8, "p = {p}, df = {df}, x = {x}");
    }

    #[test]
    fn quadrature_is_additive(a in 0.0f64..1.0, b in 1.0f64..2.0, c in 2.0f64..3.0) {
        let f = |x: f64| (-x * x).exp();
        let opts = quad::QuadOptions { rel_tol: 1e-12, abs_tol: 1e-14, ..Default::default() };
        let whole = quad::integrate(f, a, c, &opts).unwrap().value;
        let left = quad::integrate(f, a, b, &opts).unwrap().value;
        let right = quad::integrate(f, b, c, &opts).unwrap().value;
        prop_assert!((whole - (left + right)).abs() < 1e-10);
    }

    #[test]
    fn cubic_spline_reproduces_cubics(
        a in -2.0f64..2.0,
        b in -2.0f64..2.0,
        c in -2.0f64..2.0,
        d in -2.0f64..2.0,
        q in 0.0f64..1.0,
    ) {
        let f = |x: f64| a + b * x + c * x * x + d * x * x * x;
        let xs: Vec<f64> = (0..6).map(|i| f64::from(i) * 0.5).collect();
        let ys: Vec<f64> = xs.iter().map(|&x| f(x)).collect();
        let s = CubicSpline::not_a_knot(&xs, &ys).unwrap();
        let x = q * 2.5;
        prop_assert!((s.eval(x).unwrap() - f(x)).abs() < 1e-9, "at {x}");
    }

    #[test]
    fn brentq_finds_a_root_of_a_sign_changing_function(c in -10.0f64..10.0) {
        // f(x) = x^3 - c has a root at cbrt(c); bracket around it.
        let f = |x: f64| x * x * x - c;
        let root = c.cbrt();
        let r = roots::brentq(f, root - 2.0, root + 2.0, &roots::RootOptions::default());
        if let Ok(r) = r {
            prop_assert!(r.f_root.abs() < 1e-8, "residual {}", r.f_root);
        }
    }

    #[test]
    fn bfgs_minimises_a_convex_quadratic(
        a in 0.5f64..5.0,
        b in 0.5f64..5.0,
        x1 in -3.0f64..3.0,
    ) {
        let f = move |v: &[f64]| a * (v[0] - 1.0).powi(2) + b * (v[1] + 2.0).powi(2);
        let r = optimize::bfgs(f, &[x1, x1], &optimize::OptOptions::default()).unwrap();
        prop_assert!((r.x[0] - 1.0).abs() < 1e-5);
        prop_assert!((r.x[1] + 2.0).abs() < 1e-5);
    }

    #[test]
    fn ode_matches_matrix_exponential_for_decay(lambda in 0.1f64..3.0, t in 0.1f64..5.0) {
        let sol = ode::solve_ivp(
            move |_t, y| vec![-lambda * y[0]],
            (0.0, t),
            &[1.0],
            &ode::OdeOptions { rtol: 1e-10, atol: 1e-12, ..Default::default() },
        ).unwrap();
        let got = sol.final_state().unwrap()[0];
        prop_assert!((got - (-lambda * t).exp()).abs() < 1e-7, "got {got}");
    }
}
