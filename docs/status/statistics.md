# Status — Statistics agent (`statforge`)

Updated 2026-12-09.

## Landed

`crates/statforge` (13 modules): `DataFrame` (numeric + categorical,
CSV with quotes), Wilkinson formula parser (`+ - * : ~`, `C()`, `poly()`, `log()`,
`sqrt()`, `x**k`, intercept control), reduced-rank contrast-coded design
matrices (treatment, sum, Helmert and orthogonal polynomial; `patsy`-compatible
names) with deterministic sorted levels and re-application on new data, OLS/WLS via
hand-written Householder QR with full inference, HC0–HC3 + cluster robust SEs,
GLM by IRLS on equilibrated normal equations with a Householder-QR fallback
(Gaussian/Binomial/Poisson/Gamma; the Cholesky factor and triangular solve come
from `numforge::linalg`, and one factor buffer serves the whole fit),
diagnostics (studentised
residuals, leverage, Cook's D, Durbin–Watson, Jarque–Bera, Breusch–Pagan, VIF),
sequential ANOVA, t-tests and chi-square contingency, and `ts` (ACF, PACF, ADF,
exact-MLE ARIMA by Kalman filter, observed-information SEs and undifferenced
forecasts). GLM standard errors carry the estimated Pearson dispersion for
Gaussian and Gamma and fix the scale at 1 for binomial and Poisson; `Glm::scale`
exposes the factor.

## Verification

130 tests: 104 unit + 24 integration + 2 doc, all passing. Pedantic clippy, fmt
and `RUSTDOCFLAGS=-D warnings cargo doc` clean. Golden reference is independent:
exact `Fraction` arithmetic for coefficients/SSR and adaptive Simpson quadrature
for t-distribution p-values; OLS matches to 1e-11, p-values to 1e-9. Every
t/F/χ²/normal p-value is also checked against 145 references
(`scripts/pvalue_reference.py`): 142 SciPy 1.18.1 distribution values, plus 3
p-values from statsmodels 0.15.0's own t-test, two-proportion and ANOVA
functions. Relative tolerance 1e-10; the worst is 5.4e-11 at one million
degrees of freedom. The
binomial, Poisson and Gamma fits are checked against committed statsmodels 0.15.0
values from `tests/golden/glm_reference.json`, which `scripts/glm_reference.py`
regenerates and the local gate re-checks with `--check` (1e-10, so a different
BLAS is not a failure). Coefficients match to 1e-11; binomial and Poisson
standard errors to 1e-6, and the Gamma row records the dispersion-scaled `bse`
(1e-8), the scale (1e-12) and the normal p-values (1e-8 relative). A Gaussian
GLM reproduces the OLS coefficients, standard errors and log-likelihood to
1e-10; an independent test rebuilds the Gamma Pearson statistic and `(X'X)⁻¹`
from the reported fitted means and matches `se` at 1e-12.
The four contrast codings are fitted on one 20-row, four-level frame and checked
against `statsmodels` 0.15.0 / `patsy` 1.0.3 coefficients, standard errors and
R² (tolerance `1e-11`) in `tests/golden/contrasts_reference.json`;
`scripts/contrasts_reference.py --check` runs in the local gate. Five ARIMA fits — AR(1),
MA(2), ARMA(2,1), ARI(1,1,0), IMA(1,1) — match `statsmodels` 0.15.0 on
deterministic LCG series: coefficients to `1e-4`, log-likelihood and AIC to
`1e-6`, `cov_type="approx"` standard errors to `1e-3`, forecasts to `1e-4`.
Four fixed-coefficient likelihoods match a dense Toeplitz evaluation, which
does not use the filter, to `1e-10` (a unit test, since the kernel is private).
`scripts/arima_reference.py --check` regenerates the fixture in the local gate.
The fit rejects nonstationary AR and non-invertible MA coefficients and a state
covariance that is not positive definite; a central Hessian step that would
leave the boundary falls back to a one-sided difference, and a mixed corner that
is still invalid retries with a halved step. A forecast horizon above 1,000,000
is an error, not an allocation attempt. The 0.2 linear-algebra move left the 200-row logit fit bit-identical
(coefficients, standard errors, deviance, log-likelihood and fitted means all
compare equal at the bit level). `the_factor_matches_the_deleted_kernels_bit_for_bit`
keeps the deleted Cholesky factor, triangular solve and triangular inverse in
the test module as a witness and compares the bits of the factor, the step and
the inverse on a three-column logit cross-product, so the claim stays tested
after the temporary before/after snapshot is gone.

Criterion (1e5×10, release): OLS 16.2 ms, WLS 16.8 ms, HC3 3.6 ms (9.0 ms before
rank-one accumulation), design matrix
(11 terms incl. interaction) 2.58 ms, logit IRLS 44.5 ms (169 ms before the
normal-equations change; `benchcmp` times the same fit at 37.8 ms). The move to
`numforge::linalg::Cholesky` measured 45.13 → 44.52 ms, −0.5% with p = 0.48:
no change detected. A 1000-point ARMA(1,1) exact-MLE fit takes 48.5 ms
(criterion, 20 samples, including the numerical observed-information matrix);
this is a tracking number, not a speed target.

## Bugs found and fixed

1. `nalgebra 0.35`'s `QR::solve` **panics** on rectangular systems (and allocates
   an n×n Q). Replaced with an owned Householder QR least-squares solver.
2. `y ~ 1` produced an empty token stream that the parser rejected.
3. IRLS floored `V(μ)(dη/dμ)²` before inverting it, so a point the model already
   fitted (`μ ≈ 1e-12`) kept a weight of `1e12` instead of the `μ(1 - μ) ≈ 0` the
   likelihood asks for. The canonical links now use their closed-form weights.
4. IRLS built `se` from a factorisation of the *previous* iterate's weighted
   design — the same staleness the benchmarks page attributes to statsmodels.
   The fit is now refactored at the coefficients it returns, and
   `binomial_standard_errors_use_the_reported_means` pins `se` to an
   independently inverted `X'WX` at the reported means to 1e-12.
5. GLM standard errors ignored the dispersion. Gaussian and Gamma have a free
   scale, and `se` was the scale-free covariance: the Gamma fixture's standard
   errors were 4.87× too large (its p-values off by about 30 orders of
   magnitude), and a Gaussian GLM reported the OLS `se` divided by σ. The fit
   now scales the covariance by Pearson χ²/df_resid, exposes it as
   `Glm::scale`, and the Gamma log-likelihood reuses the same value instead of
   computing its own. The Gaussian GLM now equals OLS.

## Deviations from the contract

* `Term::Categorical` changed from a tuple variant to `{ name, coding }` to
  carry the chosen contrast. The crate is unpublished, so the break lands in
  0.2 rather than behind a deprecation.
* `robust_se` returns `Result<Vec<f64>>` (a bad cluster vector must not panic).
* `CovKind::Cluster(Vec<usize>)` instead of `&[usize]` (lifetime-free enum).
* t-tests live in `hypothesis`, re-exported at the root as `ttest_*`.
* `Glm` gained `scale`, and Gaussian/Gamma `se` now include the estimated
  dispersion. The crate is unpublished, so the break lands in 0.2.
* ADF reports MacKinnon critical values with `p_value: None` rather than a
  fabricated p-value.

## Limitations

Reduced-rank coding only (treatment, sum, Helmert, polynomial); full-rank
`0 + C(g)` dummy coding is not supported. `poly()` uses raw powers (reports
rank deficiency instead of returning garbage); ARIMA is nonseasonal exact MLE
with `p + q ≤ 20`, `d ≤ 2`, no exogenous regressors, missing values or forecast
intervals, and no guarantee against a local optimum; no
mixed-effects/GEE/state-space/survival. Binomial and Poisson GLM standard errors
fix the dispersion at 1; quasi-families and overdispersion-adjusted standard
errors are not implemented. `Glm::scale` is Pearson χ²/df_resid for Gaussian and
Gamma.

## Outstanding

HC0–HC3 standard errors are now pinned to statsmodels 0.15.0 values inline in
`crates/statforge/tests/regression.rs` (p = 2 and p = 4 designs, 1e-12), plus
an intercept-only case and a finite-output case for an exactly fitted point.
Logit and Poisson now have statsmodels parity fixtures (a non-separable 200-row
logit and a 40-observation count model, regenerated by
`scripts/glm_reference.py`); an ANOVA F fixture is still pending. The
exact-arithmetic reference checks the algebra independently but does not prove
numeric identity with statsmodels.
