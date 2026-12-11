# Research: GLM dispersion and standard errors in `statforge`

Item: apply the estimated dispersion to GLM inference — the last recorded 0.2
correctness debt in `statforge`. Date: 2026-12-10. Status: complete; the
implementation plan is `docs/plans/glm-dispersion.md`.

## 1. Problem

`Glm::se` is the square root of the scale-free covariance `(X'WX)⁻¹` for every
family. That is correct only when the variance is fully determined by the mean:

* Binomial (`V(μ) = μ(1-μ)`) and Poisson (`V(μ) = μ`) have dispersion exactly 1.
* Gaussian (`V(μ) = 1`) has a free variance `σ²`.
* Gamma (`V(μ) = μ²`) has a free dispersion `φ`.

`statsmodels.GLM` estimates the dispersion for Gaussian and Gamma with the
Pearson statistic over the residual degrees of freedom and multiplies the
covariance by it. `statforge` already uses that same Pearson estimate inside the
Gamma log-likelihood, but it does not expose it and does not apply it to `se`.
The result is wrong inference for two of the four families.

Measured on the fixtures in `crates/statforge/tests/golden/glm_reference.json`
(statsmodels 0.15.0, `.venv-bench`):

| Quantity | statsmodels | `statforge` today |
| --- | ---: | ---: |
| Gamma scale | 0.04218201596733568 | estimated privately for `loglik`, not exposed |
| Gamma `bse` intercept | 0.052373500474708456 | 0.25500455369340286 |
| Gamma `bse` slope | 0.006124176965995442 | 0.029818381429502487 |
| Gamma p intercept | 1.4425533829053963e-32 | ≈ 0.0147 |
| Gamma p slope | 3.575693610282646e-62 | ≈ 6.3e-4 |
| Gaussian `bse` intercept | 0.9380831519646856 | 1.0488088481701519 |
| Gaussian `bse` slope | 0.28284271247461895 | 0.316227766016838 |

The Gamma standard errors are 4.87× too large (the square root of 0.0422), and
the p-values are wrong by about 30 orders of magnitude. The Gaussian standard
errors are too large by `1/σ`; a Gaussian GLM should reproduce OLS exactly.

## 2. Reference behaviour: statsmodels 0.15.0

Environment: `.venv-bench`, Python 3.15.2, NumPy 2.5.5, SciPy 1.18.1,
statsmodels 0.15.0.

### 2.1 Scale estimate

`GLMResults.scale` is fixed at 1 for binomial and Poisson. For Gaussian and
Gamma it is Pearson's χ² over the residual degrees of freedom:

```text
χ²_P = Σ (yᵢ - μᵢ)² / V(μᵢ)
scale = χ²_P / (n - p)
```

Measured on the Gamma fixture (`n = 60`, `p = 2`):

```text
Pearson χ² = 2.4465569261054695
2.4465569261054695 / 58 = 0.042182015967335694
statsmodels scale        = 0.04218201596733568
```

The last two digits differ by `1.4e-17`, i.e. one rounding of the same
quantity. On the five-row Gaussian example (`SSR = 2.4`, `n - p = 3`) the scale
is exactly 0.8.

statsmodels' Gamma `loglike` uses the reciprocal of the same scale as its shape
parameter (`ν = 1/φ = 23.706785393433204`); our current log-likelihood matches
its `llf` to `1e-10` because it already computes the same Pearson estimate. The
fix reuses that value instead of computing its own.

### 2.2 Effect on the covariance

The reported `bse` is

```text
se_j = sqrt(scale * [(X'WX)⁻¹]_jj)
```

On the Gamma fixture every IRLS weight is exactly 1, so the scale-free shape is
`(X'X)⁻¹`. The measured ratio `bse / scale_free` is
`0.20538260872658054` for both coefficients, and
`sqrt(0.04218201596733568) = 0.20538260872658054`; the identity holds to the
last bit of the printed double.

On the Gaussian example the scaled `bse` equals `sm.OLS(...).bse`:

```text
statsmodels GLM bse  [0.9380831519646856, 0.28284271247461895]
statsmodels OLS bse  [0.9380831519646858, 0.282842712474619]
```

The difference is `2.2e-16` at 0.938, about two ulps from a different
factorisation. This
gives a second, independent oracle for the Gaussian family: `statforge`'s OLS
standard errors are already pinned to an exact-rational fixture.

### 2.3 Distribution of the Wald statistic

`statsmodels.GLM` uses the normal approximation by default here; `use_t` is
`False` for all four fitted results. On the Gamma fixture:

| p-value method | intercept | slope |
| --- | ---: | ---: |
| statsmodels `pvalues` | 1.4425533829053963e-32 | 3.575693610282646e-62 |
| normal on the reported `tvalues` | 1.4425533829053963e-32 | 3.575693610282646e-62 |
| Student t on `df_resid = 58` | 3.5408412404938835e-17 | 9.449339159746558e-24 |

So the fix keeps the existing normal tail (`norm_two_sided`) and does not add a
t branch. That also keeps the current `zvalues` name correct. A t option is a
separate feature, not part of this debt.

### 2.4 What does not change

* Coefficients and fitted means: Gamma and Gaussian IRLS weights are identically
  1, so the estimate is the same. The Gamma deviance, null deviance and
  log-likelihood are unchanged; the fixture already matches them.
* AIC: `-2 llf + 2 p`, same as now. Measured Gamma AIC
  `147.17315363818767` = `-2(-71.58657681909384) + 4`.
* Binomial and Poisson inference: scale stays 1, so their `se` and p-values do
  not move.
* `loglik` for Gamma: already uses Pearson/df; the fix passes the same value in
  instead of recomputing it. Gaussian `loglik` uses the MLE `σ² = SSE/n`,
  matching statsmodels' Gaussian GLM `llf` (measured equal to OLS to 1e-15), so
  it is not switched to the Pearson scale.

## 3. Existing code

`crates/statforge/src/glm.rs`:

* `Glm::fit` computes `covariance = R⁻¹R⁻ᵀ` and takes its diagonal without a
  scale factor.
* `log_likelihood` computes `dispersion = (pearson / df_resid).max(1e-12)` for
  Gamma only.
* `Family` has no predicate for "scale is estimated".
* `Glm` has no `scale` field.
* `summary.rs` prints a coefficient table with `z` and the note "Dispersion is
  not estimated; quasi-families are not implemented."

`crates/statforge/tests/regression.rs` divides the Gaussian GLM `se` by the OLS
`sigma` and calls the result correct, and the Gamma fixture stores
`bse / sqrt(scale)` instead of statsmodels' `bse`. Both encode the defect.

## 4. Alternatives and trade-offs

| Alternative | Why not |
| --- | --- |
| Student t for Gaussian/Gamma | statsmodels' GLM reports normal p-values (`use_t = False`) on this version; switching would break parity and require a second table label. A `use_t` option can be added later. |
| Deviance/df or MLE dispersion | statsmodels uses Pearson χ²/df for the GLM scale; deviance/df is the quasi-likelihood estimator and differs. Keep the reference definition. |
| Estimate dispersion only for Gamma | The Gaussian GLM has the same defect; statsmodels scales it too, and OLS equality is a strong test. |
| Scale the Gamma log-likelihood differently | It already matches statsmodels and its own fixture; reuse the value, do not change the formula. |
| Huber/White sandwich covariance for GLM | A separate feature; `Ols::robust_se` already covers the linear model. |
| Quasi-binomial/quasi-Poisson families | Out of scope and documented. They need a family-level scale option, not a silent default. |
| Clamp the scale to a minimum | Keep the existing `1e-12` floor; a perfectly fitted Gamma can have zero Pearson χ², and a zero scale would divide by zero in the log-likelihood. |

## 5. Chosen change

Add the dispersion to the public result and apply it to the covariance:

```rust
pub struct Glm {
    ...
    /// Estimated dispersion: Pearson χ² / df_resid for Gaussian and Gamma,
    /// fixed at 1 for binomial and Poisson.
    pub scale: f64,
    ...
}
```

In `fit`:

1. compute `fitted`;
2. `scale = scale_of(family, &y, &fitted, n - p)`: Pearson's χ² over the
   residual degrees of freedom for Gaussian and Gamma, floored at `1e-12`, or
   `1.0` for binomial/Poisson;
3. `se_j = sqrt(scale * diag(R⁻¹R⁻ᵀ))`;
4. pass `scale` to `log_likelihood` so Gamma uses `ν = 1/scale`.

`scale_of` is a small private helper with one match per family (`SSR` for
Gaussian, the squared relative residual for Gamma, `1.0` otherwise). No new
dependency, no change to IRLS, no change to coefficients.

The summary gains statsmodels' `Scale:` line and loses the "dispersion is not
estimated" note. The seed for "quasi-families are not implemented" stays.

## 6. Test oracle

Three independent checks:

1. **statsmodels fixture** (`scripts/glm_reference.py`): record the Gamma
   `bse`, the Gamma `scale`, and the two Gamma p-values instead of the
   scale-free standard errors. `--check` keeps the fixture fresh in the local
   gate.
2. **OLS identity**: on the five-row frame, Gaussian `se` must equal `Ols::se`
   to `1e-10`, `scale` must equal `Ols::sigma2`, and `loglik` must equal the OLS
   value. OLS is already pinned by exact-rational arithmetic and quadrature.
3. **Direct Pearson + inverse**: in an integration test, rebuild the Gamma
   Pearson statistic from the reported fitted means and `(X'X)⁻¹` by hand from
   the data, apply the reported scale, and compare `se` at `1e-12`. The factors
   come from the data, not from the covariance code; the statsmodels fixture is
   the external check of the scale itself.

Plus a check that binomial and Poisson `scale` is exactly 1, and a unit test of
the Pearson helper on all four families.

## 7. Risks and decisions

| Item | Decision |
| --- | --- |
| Breaking change | `Glm` gains a field and Gaussian/Gamma `se` changes by design. The crate is unpublished; this is a 0.2 note, not a deprecation. |
| p-values move a lot on Gamma | That is the bug being fixed; the fixture records statsmodels' values so the change is pinned. |
| A scale at zero | Floored at `1e-12`, the existing log-likelihood floor. `n > p` is enforced before the fit, so `df_resid >= 1`. |
| Binomial/Poisson overdispersion | Not estimated; documented as fixed at 1, matching statsmodels' default. |
| Numeric identity with statsmodels | `bse` is a product of a Pearson sum and an inverse; tolerance `1e-8` relative absorbs BLAS and summation order. The independent inverse check is at `1e-12`. |
| `scale` and `sigma2` naming | `Glm::scale` (dispersion) is distinct from `Ols::sigma2` (residual variance) and `Arima::sigma2`; docs say so. |

No open item needs user approval. The change is local to `statforge`, uses the
existing dependency set, and closes the debt recorded in
`docs/status/statistics.md` ("GLM `se` is the scale-free covariance ...").
