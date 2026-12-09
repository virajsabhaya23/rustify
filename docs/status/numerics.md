# Status — Numerics agent (`numforge`)

Updated 2026-12-06.

## Landed

`crates/numforge`: `special` (erf/erfc, gamma/ln_gamma/digamma,
ln_beta/beta, betainc/betainc_q, gammainc_p/q, Bessel J0/J1/Jn/Y0/Y1, zeta,
Lambert W0/W-1),
`quad` (adaptive Gauss–Kronrod 15/7, QUADPACK qk15 nodes, error estimate,
infinite/reversed limits), `ode` (Dormand–Prince 5(4), PI control, FSAL, backward
integration, cubic-Hermite dense output), `optimize` (Nelder–Mead, BFGS,
BFGS-with-gradient, Levenberg–Marquardt) + `roots` (Brent, bisection, Newton),
`interp` (linear/nearest/previous, cubic spline natural/clamped/not-a-knot,
PCHIP), `linalg` (solve, lstsq, cholesky, a reusable `Cholesky` factor, QR, cond, inv),
`dist` (Normal,
StudentT, ChiSquared, FisherF, Gamma, Beta, Poisson, Binomial, Uniform with
pdf/cdf/sf/ppf and seeded sampling). `sf` evaluates the upper tail directly, so
p-values stay relatively accurate where `1 - cdf` would cancel.

## Verification

Unit, fixture (136 mpmath rows at 40 digits, plus 5 `NumPy` linear-algebra
cases), proptest and doc tests, 0 failures. Pedantic clippy clean, fmt clean.
The `Cholesky` factor, solve and triangular inverse match `NumPy` at `1e-13`
relative, or absolute below 1 (`1e-10` for a scaled Hilbert matrix), and a
refactor into an existing buffer produces the same factor bits as a fresh
factorisation. The pivot floor (`1e-14` times the largest diagonal entry) and
the failed-refactor state are covered by unit tests. `ln_beta` has a stable asymptotic
branch for one large and one small shape, and `betainc_q` returns a small upper
beta tail without subtracting from 1. The touched CDFs return `NaN` for `NaN`
input and their correct 0/1 limits at infinities; `FisherF` also handles a
finite statistic whose `d1 * x` overflows.

Measured worst scaled error vs mpmath: erf/erfc 1.1e-16, ln_gamma 1.8e-15,
gamma 3.4e-15, digamma 5.6e-16, betainc 9.4e-16, gammainc 2.2e-16, zeta 9.1e-16,
Lambert W 1.3e-16, Bessel J 2.3e-14…7.1e-14, Bessel Y ≤1.8e-13, all distribution
CDFs ≤1e-15; survival functions ≤2e-13 relative, measured at the far normal
tail (5.7e-300).

## Measured performance

ln_gamma 7.3 ns/call, gamma 9.6 ns, erf 11.5 ns, betainc 94 ns, bessel_j0 10.6 ns,
normal_cdf 39 ns, quadrature 0.64 µs, spline build 1k 8.0 µs, spline eval 9.0 ns
per point through `eval`, 2.0 ns per point through the vectorised `eval_many`
(10k points: 90.1 µs vs 19.6 µs in one criterion run), solve_ivp 19.5 µs,
Brent 95 ns, BFGS Rosenbrock 12.4 µs.

Against SciPy 1.18.1 on this machine: the canonical table is
[`docs/benchmarks.md`](../benchmarks.md) — quadrature and spline construction are
clear wins, vectorised spline evaluation is 1.9× (the per-point loop used to
make this a 0.60× loss), and the scalar `ln_gamma` loop is on par with SciPy's
vectorised one (4.3 ns/element).

## Deliberate deviations

* `ln_gamma` returns `ln|Γ(x)|` for negative `x`, matching C `lgamma`.
* `OdeSolution` exposes `state_at`/`final_state`/`dy` rather than `y(t0, t1)`.
* `integrate` handles infinite limits internally instead of a second entry point.
* Added `rand` as a dependency for seeded sampling.

## Limitations

Bessel J/Y use the Hankel expansion above x=12 (1e-10…2e-8, documented and
unit-tested at x=20); Poisson/Binomial sampling switches to a normal
approximation for λ≥30 / n>2000; no FFT, sparse, multi-dimensional quadrature or
stiff (BDF/Radau) solvers — roadmap items, not stubs.
