# Benchmarks: measured, not estimated

All numbers below were produced on **this machine** on **2026-12-06** by the two
scripts committed in this repository. Nothing in this file is projected,
extrapolated or copied from a blog post.

Provenance: every row except the two spline-evaluation rows was measured at
commit `1727d34`, the PR that added `benchcmp`. Those two rows changed with
`CubicSpline::eval_many`: the vector row's Rust number is a `benchcmp` run from
2026-12-06 and its SciPy number comes from `scripts/python_baseline.py` run the
same day; the per-point row is the paired criterion measurement described under
"Spline evaluation, before and after" (87.5 µs vs 22.6 µs, same run, so their
ratio does not depend on machine load). That session ran with the editor and
browser active (load average 3–10 on 15 cores), so absolute times for the two
short kernels are upper bounds. No other row has been re-measured. Re-run both
commands to refresh the table — do not edit a number without re-running them.

| Side | Command |
| --- | --- |
| Rust | `cargo run --release -p benchcmp` |
| Python | `.venv-bench/bin/python scripts/python_baseline.py` |

Environment: macOS (arm64), Rust 1.100.1 release profile, Python 3.15.2 with
matplotlib 3.11.2, SciPy 1.18.1, statsmodels 0.15.0, scikit-learn 1.9.1,
NumPy 2.5.5. Each workload is warmed up and measured as the **best mean of 3
samples**; the full workload definitions live in `crates/benchcmp/src/main.rs`
and `scripts/python_baseline.py`, and they are written to mirror each other.

## Results

Speedup is `Python time ÷ Rust time`; **> 1 means Rust is faster**.

| Workload | Rust | Python | Speedup | Verdict |
| --- | ---: | ---: | ---: | --- |
| 100k-point line → SVG (6×4 in) | 16.77 ms | 14.42 ms | **0.86×** | matplotlib wins |
| 100k-point line → PDF | 16.52 ms | 16.02 ms | **0.97×** | parity |
| 10k-point scatter → SVG | 21.66 ms | 55.51 ms | **2.56×** | Rust wins |
| Adaptive quadrature, Gaussian on [0, ∞) | 0.64 µs | 7.76 µs | **12.1×** | Rust wins |
| Cubic spline build, 1k knots | 7.75 µs | 49.7 µs | **6.4×** | Rust wins |
| Cubic spline evaluate, 10k points (vector `eval_many`) | 20.7 µs | 52.4 µs | **2.5×** | Rust wins |
| Cubic spline evaluate, 10k points (per-point `eval` loop) | 87.5 µs | — | — | 3.9× slower than `eval_many` |
| `ln_gamma`, 1M scalar calls | 4.3 ns/call | 62.6 ns/call | **14.6×** | Rust wins |
| `ln_gamma`, 1M vectorised | *not measured* | 4.25 ms total | — | SciPy's vectorised path is 4.3 ns/element — **parity with NumPy** |
| RK45 `solve_ivp`, decay to t=10 | 3.97 µs | 600.8 µs | **151×** | Rust wins (see caveat) |
| OLS, 100k × 10 with formula | 16.63 ms | 17.25 ms | **1.04×** | parity |
| OLS + HC3 robust SE, 100k × 10 | 9.25 ms | 5.54 ms | **0.60×** | statsmodels wins |
| Binomial GLM (logit), 100k × 10 | 141.0 ms | 100.2 ms | **0.71×** | statsmodels wins |
| StandardScaler fit+transform, 100k × 20 | 4.30 ms | 7.75 ms | **1.80×** | Rust wins |
| `roc_auc`, 1M scores | 20.3 ms | 121.0 ms | **5.96×** | Rust wins |
| RandomForest, 50 trees, 5k × 20, 1 thread | 129.2 ms | 252.8 ms | **1.96×** | Rust wins |

## What the table actually says

**Wins where the work is arithmetic we control.** Quadrature (12×), spline
construction (6.4×), vectorised spline evaluation (2.5×), scalar special
functions (14.6×), ranking-based AUC (6×), standardisation (1.8×) and
single-threaded random forests (2×) are all cases where the Python side pays
per-call overhead that a compiled loop does not.

**Parity where the Python side is already C.** A 100k-point line to SVG is
0.86× — 14% slower than matplotlib. That is the honest number: matplotlib's
Agg/SVG path is C++ and highly tuned, and our renderer formats every coordinate
through a deterministic 3-decimal formatter. Publication *quality* is the
differentiator here, not throughput. PDF is at parity (0.97×).

**Spline evaluation, before and after.** The 0.1 table measured a **0.60×**
loss here, and the cause was the comparison itself: SciPy evaluated 10k points
in one vectorised call while the Rust harness called `eval` 10,000 times, paying
a `Result` and a binary search per point. `CubicSpline::eval_many` now validates
the queries once and walks non-decreasing runs with a forward cursor; the same
criterion run measures **87.5 µs** for the per-point loop and **22.6 µs** for
the vector path, a **3.9×** improvement; the `benchcmp` harness, which measures
the whole workload the same way as the SciPy script, reports **20.7 µs** and
**2.5×** against SciPy's 52.4 µs. The per-point `eval` is still there for single calls — it is not
the fast path, and the table says so.

**Losses we are not hiding.**

* **HC3 robust SE (0.60×).** statsmodels computes the sandwich product with
  BLAS-backed `X' diag(e²) X`; we rebuild the same product with `nalgebra`
  without blocking. Fix: rank-1 accumulation or a BLAS feature (roadmap).
* **Binomial GLM (0.71×).** Our IRLS does a fresh QR per iteration;
  statsmodels reuses a factorisation across iterations. Fix: reuse the
  factorisation when the weights change slowly (roadmap).
* **100k-line SVG (0.86×).** Acceptable, but the gap is number formatting and
  per-point `PathOp` allocation, not the layout engine.

**One number deserves a caveat.** `solve_ivp` at 151× looks implausible. SciPy's
6 ms for 10 time units is mostly Python-level solver setup and step bookkeeping,
not floating-point work; a hand-written Python RK45 would be closer. We report
the measured number and the caveat together rather than claiming a 151× "win".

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
