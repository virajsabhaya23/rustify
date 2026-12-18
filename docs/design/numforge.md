# Design: `numforge` — SciPy-shaped numerics for Rust

Owner: Numerics agent · Status: 0.1 built · Contract: `docs/api-contracts.md` §6

## Problem

SciPy is downloaded **434M times/month** (pypistats, Dec 2026). Its surface is
enormous, but the parts Rust users actually reach for are narrow and well
understood: special functions, adaptive quadrature, an adaptive ODE solver,
derivative-free/derivative-based minimisation, root finding, interpolation, and
a handful of linear-algebra helpers. Today a Rust user assembles that from
`statrs` (distributions, 51M downloads, last release 2026-08), `argmin`
(optimisation only, last release 2025-09), `ode_solvers` (4.7M, narrow API),
`nalgebra` (linalg), and hand-written quadrature. There is no single crate with
SciPy's ergonomics, no shared error type, and no accuracy story.

`numforge` is that layer. It is a **thin, verified** crate: `nalgebra` for dense
linear algebra, everything else implemented here against reference values.

## API

```rust
use numforge::{quad, ode, optimize, interp, special, dist};

// Quadrature: adaptive Gauss–Kronrod 15/7, error estimate returned.
let r = quad::integrate(|x| x.exp() * (-x * x).exp(), 0.0, f64::INFINITY, &quad::QuadOptions::default())?;
assert!((r.value - 0.5).abs() < 1e-12);

// ODE: Dormand–Prince RK45 with adaptive step control.
let sol = ode::solve_ivp(|_t, y| vec![-0.5 * y[0]], (0.0, 10.0), &[1.0], &ode::OdeOptions::default())?;
assert!((sol.y(0.0, 10.0) - (-5.0f64).exp()).abs() < 1e-8);

// Optimisation: Nelder–Mead, BFGS, Levenberg–Marquardt, Brent.
let m = optimize::nelder_mead(|v| (v[0] - 3.0).powi(2) + (v[1] + 1.0).powi(2), &[0.0, 0.0], &Default::default())?;

// Interpolation: linear, natural/clamped/not-a-knot cubic spline, PCHIP.
let s = interp::CubicSpline::natural(&xs, &ys)?;
let values = s.eval_many(&queries)?; // one pass, no Result per point

// Distributions: pdf/cdf/ppf/sample, all built on the special functions.
let n = dist::Normal::new(0.0, 1.0)?;
assert!((n.cdf(1.96) - 0.9750021048517795).abs() < 1e-14);
```

Every fallible call returns `numforge::Result<T>`; every options struct is
`Default`; every solver result carries `iterations`, `converged` and a
diagnostic (`error_estimate`, `residual`, …) so callers never guess.

## Architecture

| Module | Contents | Numerical method |
| --- | --- | --- |
| `special` | `erf`, `erfc`, `gamma`, `ln_gamma`, `digamma`, `ln_beta`, `betainc`, `betainc_q`, `gammainc_p/q`, `bessel_j0/j1/jn`, `bessel_y0/y1`, `zeta`, `lambert_w0/wm1` | Stirling `ln_gamma`; continued fractions (Lentz) for incomplete beta/gamma; asymptotic `ln_beta` when one shape is large; rational Chebyshev approximations for Bessel (Abramowitz & Stegun 9.4/9.8); Euler–Maclaurin for ζ |
| `quad` | `integrate`, `integrate_inf`, `integrate_with` | adaptive Gauss–Kronrod 15/7 (QUADPACK `qk15` nodes), bisection refinement, infinite ranges via `t = 1/(1-x)`-style transforms |
| `ode` | `solve_ivp` | Dormand–Prince 5(4) with PI step control, initial-step heuristic from Hairer |
| `optimize` | `nelder_mead`, `bfgs`, `least_squares_lm`, `brentq`, `bisect`, `newton` | standard; BFGS with Wolfe-ish backtracking, numerical gradient when none supplied |
| `interp` | `Interp1d` (linear/nearest/previous), `CubicSpline`, `Pchip` | tridiagonal solves; PCHIP Fritsch–Carlson monotone slopes |
| `linalg` | `solve`, `lstsq`, `cholesky`, `Cholesky` factor, `qr`, `cond`, `inv` | LU/QR from `nalgebra`, condition number from SVD; the Cholesky factor is hand-written so a solver can refactor into one buffer |
| `dist` | `Normal`, `StudentT`, `ChiSquared`, `FisherF`, `Gamma`, `Beta`, `Poisson`, `Binomial`, `Uniform` | closed forms + the special functions above; direct `sf` upper tails for p-values; `ppf` by safeguarded bisection with bracket expansion |

No `unsafe`. No panics on domain errors (`gamma(-1.0)` returns `Err`, not NaN
propagation into user code; `f64::NAN` inputs return `Err(Error::NonFinite)`).

## Why it is differentiated

1. **One crate, one error type, one accuracy contract.** `statrs` gives
   distributions; `argmin` gives optimisers; neither gives quadrature + ODE +
   interpolation under one `Result`.
2. **Error estimates, not just answers.** `QuadResult::error_estimate` and
   `OdeSolution::accepted_steps` make convergence inspectable — SciPy-like, but
   with types.
3. **Verified against reference values**, not against itself: every public
   function has fixture tests with published high-precision values, plus
   identity property tests (`erf(-x) == -erf(x)`, `betainc(a,b,1) == 1`,
   `gammainc_p + gammainc_q == 1`, `lambert_w0(x)·exp(w) == x`).

## Non-goals for 0.1

Sparse matrices, FFT (use `rustfft`), signal processing, multi-dimensional
quadrature, stiff ODEs (BDF/Radau) — listed in `ROADMAP.md`, not stubbed.

## Python interop

`bindings/python` exposes three `numforge` entry points in 0.1: `erf`,
`ln_gamma` and `normal_cdf` (with optional `mu` and `sigma`). Quadrature, ODEs,
optimisation, interpolation and array distributions are not exposed in 0.1;
the wheel is `abi3-py39` and accepts scalar Python floats only.

## WASM / native

Not claimed as WASM-ready in 0.1. `numforge` depends on `rand`/`getrandom`,
which needs an explicit backend on `wasm32-unknown-unknown`; native is the
supported target, and WASM support is a roadmap item.

## Benchmarks it must win

| Benchmark | Baseline | Target |
| --- | --- | --- |
| `special::ln_gamma` 1M calls | `statrs::function::gamma::ln_gamma` | ≥ 1.3× faster, same accuracy |
| `quad::integrate` (smooth, 1e-12) | SciPy `quad` via `.venv-bench` | ≤ 1.2× the wall time, identical digits |
| `ode::solve_ivp` (Robertson-lite, 1e-8) | SciPy `solve_ivp` RK45 | within 2× wall time, fewer function evals |
| `interp::CubicSpline` build+eval 1e5 | SciPy `CubicSpline` | ≥ 1.5× faster (met: build 6.5×, vector eval 1.9×) |

The SciPy numbers are produced by `scripts/python_baseline.py` in the lead's
`.venv-bench`; results land in `docs/benchmarks.md`. Rust-side numbers come from
`crates/numforge/benches/numerics.rs` (criterion).

## Test plan

* Unit tests per module: known values at `1e-12` relative (special/dist),
  `1e-10` (quadrature), `1e-8` (ODE/optimise).
* Property tests (`proptest`): odd/even identities, monotonicity of `cdf`,
  `ppf(cdf(x)) ≈ x` on `[1e-6, 1-1e-6]`, spline interpolation of polynomials is
  exact for degree ≤ 3, `brentq` brackets sign changes.
* Edge cases: empty slices, NaN/inf inputs, zero-length spans, singular
  matrices, `n = 0` interpolation — all `Err`, never panic.
* Golden fixtures: `tests/golden/*.json` with `{input, expected, tol}` rows
  generated from SciPy and checked into the repo.
* `cargo test --doc` runs every example in the crate docs.

## Definition of done

`fmt` clean, `clippy -D warnings` clean, tests green, benches present, crate
docs state the accuracy contract and the non-goals, `docs/status/numerics.md`
updated.
