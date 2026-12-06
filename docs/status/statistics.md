# Status — Statistics agent (`statforge`)

Updated 2026-12-06.

## Landed

`crates/statforge` (13 modules): `DataFrame` (numeric + categorical,
CSV with quotes), Wilkinson formula parser (`+ - * : ~`, `C()`, `poly()`, `log()`,
`sqrt()`, `x**k`, intercept control), treatment-coded design matrices with
deterministic sorted levels and re-application on new data, OLS/WLS via
hand-written Householder QR with full inference, HC0–HC3 + cluster robust SEs,
GLM by IRLS (Gaussian/Binomial/Poisson/Gamma), diagnostics (studentised
residuals, leverage, Cook's D, Durbin–Watson, Jarque–Bera, Breusch–Pagan, VIF),
sequential ANOVA, t-tests and chi-square contingency, and `ts` (ACF, PACF, ADF,
CSS-ARIMA with Nelder–Mead and undifferenced forecasts).

## Verification

82 tests: 68 unit + 13 integration + 1 doc, all passing. Pedantic clippy, fmt
and `RUSTDOCFLAGS=-D warnings cargo doc` clean. Golden reference is independent:
exact `Fraction` arithmetic for coefficients/SSR and adaptive Simpson quadrature
for t-distribution p-values; OLS matches to 1e-11, p-values to 1e-9.

Criterion (1e5×10, release): OLS 16.2 ms, WLS 16.8 ms, HC3 3.5 ms (9.0 ms before
rank-one accumulation), design matrix
(11 terms incl. interaction) 2.58 ms, logit IRLS 169 ms.

## Bugs found and fixed

1. `nalgebra 0.35`'s `QR::solve` **panics** on rectangular systems (and allocates
   an n×n Q). Replaced with an owned Householder QR least-squares solver.
2. `y ~ 1` produced an empty token stream that the parser rejected.

## Deviations from the contract

* `robust_se` returns `Result<Vec<f64>>` (a bad cluster vector must not panic).
* `CovKind::Cluster(Vec<usize>)` instead of `&[usize]` (lifetime-free enum).
* t-tests live in `hypothesis`, re-exported at the root as `ttest_*`.
* ADF reports MacKinnon critical values with `p_value: None` rather than a
  fabricated p-value.

## Limitations

Treatment coding only; `poly()` uses raw powers (reports rank deficiency instead
of returning garbage); ARIMA is conditional sum of squares, not exact MLE; no
mixed-effects/GEE/state-space/survival. The p-value kernels are internal in 0.1
and will delegate to `numforge::dist` in 0.2.

## Outstanding

statsmodels parity fixtures were not produced in this environment (statsmodels
was installed only after the crate landed). The exact-arithmetic reference is a
stronger check of the algebra but does not prove numeric identity with
statsmodels; the fixture pass is the first 0.2 task.
