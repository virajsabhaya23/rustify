# Plan: GLM dispersion in `statforge`

Source of truth: `docs/research/glm-dispersion.md`. This plan implements the
research decisions in four units. Research and plan are docs-only; the code
starts at U2.

## Phase gate

1. Research: `docs/research/glm-dispersion.md` — complete.
2. Plan: this file — complete and reviewed against the research doc before any
   code is written.
3. Implementation: U2–U4 below.

## Unit summary

| Unit | Deliverable | Public API change | Depends on |
| --- | --- | --- | --- |
| U1 | research + plan | none | — |
| U2 | scale estimate, covariance, log-likelihood reuse, summary, unit tests | `Glm::scale`; Gaussian/Gamma `se` | U1 |
| U3 | statsmodels fixture and integration tests | none | U2 |
| U4 | design/status/roadmap/contract docs | docs only | U3 |

## U2 — estimate and apply the dispersion

Files:

* `crates/statforge/src/glm.rs`
  * add `pub scale: f64` to `Glm`, documented as Pearson χ²/df_resid for
    Gaussian and Gamma and 1 for binomial/Poisson;
  * add `fn scale_of(family, y, mu, df_resid) -> f64` with one match per
    family;
  * in `Glm::fit`: compute `scale` from the fitted means before the
    covariance, multiply the diagonal of `R⁻¹R⁻ᵀ` by it, and pass `scale` to
    `log_likelihood`;
  * change `log_likelihood` to take `scale` instead of recomputing the Gamma
    dispersion; Gaussian keeps `SSE/n`;
  * update the module docs: the covariance includes the dispersion; keep the
    `statsmodels` comparison honest.
* `crates/statforge/src/summary.rs`
  * add a `Scale:` info line;
  * replace the note "Dispersion is not estimated" with one that says Gaussian
    and Gamma estimate it and binomial/Poisson fix it at 1;
  * keep the `z` / `P>|z|` columns.

Unit tests in `glm.rs`:

* `scale_uses_each_family_variance_function` (SSR for Gaussian, the relative
  residual for Gamma, 1 for the fixed-scale families);
* `fixed_scale_families_report_unit_scale`;
* `gamma_scale_is_the_pearson_estimate_over_the_residual_df` on the five-row
  frame (positive response), comparing the reported `scale` with a by-hand
  Pearson sum;
* `gaussian_glm_reproduces_ols_standard_errors` on the five-row frame:
  `params`, `se` and `loglik` equal the OLS values, `scale == sigma2`.

Acceptance:

* `cargo test -p statforge` green;
* `cargo fmt --all --check`, `cargo clippy -p statforge --all-targets -- -D
  warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc -p statforge --no-deps`
  clean;
* no new dependency; `unsafe` untouched.

## U3 — reference fixture and integration tests

Files:

* `scripts/glm_reference.py`
  * compare statsmodels `bse` with `sqrt(scale) · inv(X'WX)½` in the
    diagnostic (scale is 1 for binomial/Poisson, so their lines do not move);
  * record `gamma_se_intercept` and `gamma_se_x` as statsmodels' `bse`
    (currently `bse / sqrt(scale)`), plus `gamma_scale`,
    `gamma_p_intercept`, `gamma_p_x`;
  * drop the "ours is scale-free" note.
* `crates/statforge/tests/golden/glm_reference.json` — regenerate with the
  script, never by hand.
* `crates/statforge/tests/regression.rs`
  * Gaussian test: `se` equals OLS `se` (remove the `/ sigma`), `scale` equals
    `sigma2`, `loglik` equals the OLS value;
  * Gamma test: compare `se` with the statsmodels `bse` at `1e-8`, `scale` at
    `1e-12`, coefficients at `1e-11`, p-values at `1e-8` relative (new
    `close_relative` helper for the tiny tails);
  * new `gamma_standard_errors_are_pearson_scaled`: rebuild the Pearson sum
    and `(X'X)⁻¹` from the reported fitted means, multiply by the reported
    scale, and compare at `1e-12`; assert `scale > 0` and each `se > 0`;
  * new assertion that binomial and Poisson report `scale == 1.0`;
  * update the file header comment to name the Gamma fixture.
* `scripts/check.sh` already runs `scripts/glm_reference.py --check`; no change.

Acceptance:

* `.venv-bench/bin/python scripts/glm_reference.py --check` passes twice;
* `cargo test -p statforge --test regression` passes;
* no fixture value is produced by `statforge`.

## U4 — docs

Files:

* `docs/design/statforge.md` — `glm` row and test plan mention the estimated
  dispersion and the Gamma parity fixture.
* `docs/status/statistics.md` — Landed, Verification, Bugs found and fixed
  (new item 5), Limitations (remove the scale-free sentence; keep
  quasi-families out of scope), Outstanding unchanged.
* `docs/status/lead.md` — workspace test count and a one-line note.
* `ROADMAP.md` — new closed item 4 under the 0.2 correctness debts.
* `docs/api-contracts.md` §7 — record `Glm::scale` and the covariance rule.
* `crates/statforge/src/lib.rs` — implementation bullet and an honest
  limitation for quasi-families.
* This plan — append an "As built" note if the implementation differs.

Acceptance:

* every statement matches a test or a measured number;
* no speed claim (the binomial benchmark is unaffected; its scale is 1);
* the final `./scripts/check.sh` is green.

## Verification loop

Per unit:

```bash
cargo fmt --all --check
cargo clippy -p statforge --all-targets -- -D warnings
cargo test -p statforge
RUSTDOCFLAGS="-D warnings" cargo doc -p statforge --no-deps
```

U3 adds:

```bash
.venv-bench/bin/python scripts/glm_reference.py --check
cargo test -p statforge --test regression
```

The final check is the AGENTS.md definition of done:

```bash
./scripts/check.sh
```

## As built (2026-12-10)

* `scale_of` has one match for all four families; `log_likelihood` takes the
  shared scale instead of recomputing the Gamma dispersion.
* `statforge` now has 130 tests: 104 unit (4 new), 24 integration (1 new),
  2 doc; the workspace has 611.
* The fixture gained `gamma_scale`, `gamma_p_intercept` and `gamma_p_x`;
  `gamma_se_*` now store statsmodels' dispersion-scaled `bse` (25 values).
* The Gaussian GLM reproducing OLS `se` and `loglik` is the second oracle,
  besides the statsmodels fixture.
* No speed claim: the binomial benchmark has scale 1 and its inference does not
  move.

## Review against the research doc

| Research decision | Covered by |
| --- | --- |
| Pearson χ²/df scale for Gaussian and Gamma | U2 `scale_of` |
| scale fixed at 1 for binomial/Poisson | U2 `scale_of` + test |
| `se = sqrt(scale · diag(inv(X'WX)))` | U2 fit |
| normal Wald p-values, no t branch | U2 no change; p-values checked in U3 |
| Gamma log-likelihood reuses the same scale | U2 `log_likelihood` signature |
| Gaussian `se` equals OLS, `scale` equals `sigma2` | U2 unit test + U3 integration |
| statsmodels fixture records scaled `bse`, scale, p-values | U3 |
| independent Pearson + inverse oracle | U3 integration test |
| public `Glm::scale` | U2, contract U4 |
| no new dependency | U1–U4 |
| breaking-change note | U4 status/roadmap |
