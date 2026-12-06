# Benchmarks: measured, not estimated

All numbers below were produced on **this machine** on **2026-12-06**, by the
two scripts committed in this repository (the paired before/after numbers in
the prose come from the criterion benchmark in
`crates/numforge/benches/numerics.rs`). Nothing in this file is projected,
extrapolated or copied from a blog post.

This file is the canonical table; the README mirrors twelve of its rows, and
other design docs link here instead of restating numbers.

Provenance: the non-spline rows were measured at commit `77806b4` and the
spline rows after the interval-hoist change that became `cb1373d`, in one
continuous session on 2026-12-06. The HC3 row is the exception, and it corrects
an earlier error: statsmodels caches `get_robustcov_results` on the results
object, so the original 4.71 ms was a cached call misread (the script prints
nanoseconds; a cached call takes ~4.7 µs). `scripts/python_baseline.py` now
fits a fresh model for every timed sample, and the row was re-measured
interleaved — one `benchcmp` run, then one Python run, three rounds — on the
code at `fcfa08f`: 3.59 ms Rust and 5.55 ms statsmodels, the medians of the
three rounds. Repeated HC3 runs span 3.2–4.5 ms on the Rust side and 5.5–6.9 ms
on the Python side. The Rust column is
the median of three `benchcmp` runs; the Python column is one
`scripts/python_baseline.py` run minutes later, which itself keeps the best of
three samples. The machine was otherwise busy (load average 3–8 on
15 cores), so absolute times carry a few percent of noise: across that session
SciPy's `spline(qs)` varied from 36.7 to 50.8 µs while our vector path stayed
within 3%, which is why the spline row uses the conservative end of the Python
range. The one comparison that does not depend on load is the paired criterion
measurement of the old and new Rust spline paths (same process, same run) under
"Spline evaluation, before and after". Re-run both commands to refresh the
table — do not edit a number without re-running them.

| Side | Command |
| --- | --- |
| Rust | `cargo run --release -p benchcmp` |
| Python | `.venv-bench/bin/python scripts/python_baseline.py` |

Environment: macOS (arm64), Rust 1.100.1 release profile, Python 3.15.2 with
matplotlib 3.11.2, SciPy 1.18.1, statsmodels 0.15.0, scikit-learn 1.9.1,
NumPy 2.5.5. Each workload is warmed up and measured as the **best mean of 3
samples**; the full workload definitions live in `crates/benchcmp/src/main.rs`
and `scripts/python_baseline.py`, and they are written to mirror each other.
Two known asymmetries: the Rust spline uses a natural boundary condition while
SciPy defaults to not-a-knot (the tridiagonal solve costs the same either way),
and the spline query grids differ by one endpoint.

## Results

Speedup is `Python time ÷ Rust time`; **> 1 means Rust is faster**.

| Workload | Rust | Python | Speedup | Verdict |
| --- | ---: | ---: | ---: | --- |
| 100k-point line → SVG (6×4 in) | 16.43 ms | 14.01 ms | **0.85×** | matplotlib wins |
| 100k-point line → PDF | 15.83 ms | 15.28 ms | **0.97×** | parity |
| 10k-point scatter → SVG | 21.6 ms | 52.9 ms | **2.45×** | Rust wins |
| Adaptive quadrature, Gaussian on [0, ∞) | 0.64 µs | 7.71 µs | **12.0×** | Rust wins |
| Cubic spline build, 1k knots | 7.7 µs | 49.8 µs | **6.5×** | Rust wins |
| Cubic spline evaluate, 10k points (vector `eval_many`) | 19.4 µs | 36.7 µs | **1.9×** | Rust wins |
| `ln_gamma`, 1M scalar calls | 4.2 ns/call | 61.8 ns/call | **14.7×** | Rust wins |
| `ln_gamma`, 1M vectorised | *not measured* | 4.26 ms total | — | SciPy's vectorised path is 4.3 ns/element, the same as our scalar loop |
| RK45 `solve_ivp`, decay to t=10 | 4.11 µs | 602.1 µs | **146×** | Rust wins (see caveat) |
| OLS, 100k × 10 with formula | 15.1 ms | 17.0 ms | **1.13×** | Rust wins |
| OLS + HC3 robust SE, 100k × 10 | 3.59 ms | 5.55 ms | **1.55×** | Rust wins |
| Binomial GLM (logit), 100k × 10 | 130.3 ms | 89.2 ms | **0.68×** | statsmodels wins |
| StandardScaler fit+transform, 100k × 20 | 4.23 ms | 6.37 ms | **1.51×** | Rust wins |
| `roc_auc`, 1M scores | 19.6 ms | 118.5 ms | **6.05×** | Rust wins |
| RandomForest, 50 trees, 5k × 20, 1 thread | 124.2 ms | 251.6 ms | **2.03×** | Rust wins |

## What the table actually says

**Wins where the work is arithmetic we control.** Quadrature (12×), spline
construction (6.5×), vectorised spline evaluation (1.9×), scalar special
functions (14.7×), heteroskedasticity-robust standard errors (1.55×),
ranking-based AUC (6×), standardisation (1.5×) and single-threaded random
forests (2×) are all cases where the Python side pays per-call overhead that a
compiled loop does not.

**Parity where the Python side is already C.** A 100k-point line to SVG is
0.85× — 15% slower than matplotlib. That is the honest number: matplotlib's
Agg/SVG path is C++ and highly tuned, and our renderer formats every coordinate
through a deterministic 3-decimal formatter. Publication *quality* is the
differentiator here, not throughput. PDF is at parity (0.97×).

**Spline evaluation, before and after.** The 0.1 table measured a **0.60×**
loss here, and the cause was the comparison itself: SciPy evaluated 10k points
in one vectorised call while the Rust harness called `eval` 10,000 times, paying
a `Result` and a binary search per point. `CubicSpline::eval_many` validates the
queries once and walks non-decreasing runs with a forward cursor; one criterion
run measures **90.1 µs** for the per-point loop against **19.6 µs** for the
vector path, a **4.6×** improvement that is paired in the same process and so
does not depend on machine load. Against SciPy the vector row is **1.9×**
(19.4 µs vs 36.7 µs, the fastest of SciPy's samples; the same script reported
50.8 µs earlier in the session, so read the cross-language ratio as 1.9–2.6×).
The per-point `eval` remains for single calls — it is not the fast path.

**HC3, before and after.** The 0.1 implementation built a dense `p × p` outer
product **per observation** and added it to the meat matrix — two allocations
per row, 100k of them. The meat is now accumulated rank-one into the lower
triangle (66 multiply-adds per row at `p = 11`) and mirrored once at the end:
**8.9 ms → 3.6 ms**, a **2.5×** internal improvement that makes the row a
**1.55×** win against statsmodels' 5.55 ms. (The original table called HC3 a
0.51× loss; its statsmodels number was a cached call misread, not a
measurement.) The estimator is unchanged, and tests pin HC0–HC3 to
statsmodels' values to 1e-12.

**Losses we are not hiding.**

* **Binomial GLM (0.68×).** Our IRLS does a fresh QR per iteration;
  statsmodels reuses a factorisation across iterations. Fix: reuse the
  factorisation when the weights change slowly (roadmap).
* **100k-line SVG (0.85×).** Acceptable, but the gap is number formatting and
  per-point `PathOp` allocation, not the layout engine.

**One number deserves a caveat.** `solve_ivp` at 146× looks implausible. SciPy's
6 ms for 10 time units is mostly Python-level solver setup and step bookkeeping,
not floating-point work; a hand-written Python RK45 would be closer. We report
the measured number and the caveat together rather than claiming a 146× "win".

## Reproducing

```bash
python3 -m venv .venv-bench
.venv-bench/bin/pip install matplotlib scipy statsmodels scikit-learn numpy
cargo run --release -p benchcmp
.venv-bench/bin/python scripts/python_baseline.py
```

The Rust harness prints `name<TAB>nanoseconds` on stdout so the two outputs can
be diffed mechanically. `crates/*/benches/*.rs` hold the finer-grained criterion
benchmarks used during development; they are not the source of this table.
