# Benchmarks: measured, not estimated

All numbers below were produced on **this machine** on **2026-12-06**, and the
three `plotforge` rows again on **2026-12-07**, by the two scripts committed in
this repository (the spline before/after numbers in the
prose come from the criterion benchmark in
`crates/numforge/benches/numerics.rs`; the GLM before/after is `benchcmp` on the
same dataset, before and after the change). Nothing in this file is projected,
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
on the Python side. The GLM row was re-measured the same way, twice: once at `2cffd68` (34.6 vs
87.8 ms), and again with the covariance refactor described below, which adds one
sweep over the data per fit. The row carries the later session, measured on top of `1ba5e19` with the
refactor applied: three interleaved rounds, 37.3–38.2 ms Rust and 86.6–93.8 ms
statsmodels, medians 37.8 and 87.2. One harness change came with the first of
those sessions: `benchcmp`
now writes its 100k × 10 logit fixture to `target/benchcmp-logit.csv` and
`scripts/python_baseline.py` fits those bytes, because the two harnesses had
been generating statistically similar but different data, and an IRLS iteration
count changes with the data, so the ratio was partly measuring the datasets.
Both sides fit the same file and the same formula. For the earlier rows the Rust
column is the median of three `benchcmp` runs and the Python column is a single
`scripts/python_baseline.py` run minutes later, which itself keeps the best of
three samples; the HC3 and GLM rows are paired three-round medians on both
sides. The machine was otherwise busy (load average 3–8 on
15 cores), so absolute times carry a few percent of noise: across that session
SciPy's `spline(qs)` varied from 36.7 to 50.8 µs while our vector path stayed
within 3%, which is why the spline row uses the conservative end of the Python
range. The one comparison that does not depend on load is the paired criterion
measurement of the old and new Rust spline paths (same process, same run) under
"Spline evaluation, before and after". Re-run both commands to refresh the
table — do not edit a number without re-running them. The three `plotforge`
rows were refreshed that way on 2026-12-07 — five interleaved rounds of
`benchcmp` and `scripts/python_baseline.py`, medians on both sides — after the
coordinate formatter and the SVG writer were rewritten. The 2026-12-06 values
for those rows survive only in the before/after notes below.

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
| 100k-point line → SVG (6×4 in) | 2.64 ms | 14.8 ms | **5.6×** | Rust wins |
| 100k-point line → PDF | 6.26 ms | 16.4 ms | **2.6×** | Rust wins |
| 10k-point scatter → SVG | 2.68 ms | 55.6 ms | **20.7×** | Rust wins |
| Adaptive quadrature, Gaussian on [0, ∞) | 0.64 µs | 7.71 µs | **12.0×** | Rust wins |
| Cubic spline build, 1k knots | 7.7 µs | 49.8 µs | **6.5×** | Rust wins |
| Cubic spline evaluate, 10k points (vector `eval_many`) | 19.4 µs | 36.7 µs | **1.9×** | Rust wins |
| `ln_gamma`, 1M scalar calls | 4.2 ns/call | 61.8 ns/call | **14.7×** | Rust wins |
| `ln_gamma`, 1M vectorised | *not measured* | 4.26 ms total | — | SciPy's vectorised path is 4.3 ns/element, the same as our scalar loop |
| RK45 `solve_ivp`, decay to t=10 | 4.11 µs | 602.1 µs | **146×** | Rust wins (see caveat) |
| OLS, 100k × 10 with formula | 15.1 ms | 17.0 ms | **1.13×** | Rust wins |
| OLS + HC3 robust SE, 100k × 10 | 3.59 ms | 5.55 ms | **1.55×** | Rust wins |
| Binomial GLM (logit), 100k × 10 | 37.8 ms | 87.2 ms | **2.31×** | Rust wins |
| StandardScaler fit+transform, 100k × 20 | 4.23 ms | 6.37 ms | **1.51×** | Rust wins |
| `roc_auc`, 1M scores | 19.6 ms | 118.5 ms | **6.05×** | Rust wins |
| RandomForest, 50 trees, 5k × 20, 1 thread | 124.2 ms | 251.6 ms | **2.03×** | Rust wins |

## What the table actually says

**Wins where the work is arithmetic we control.** Quadrature (12×), spline
construction (6.5×), vectorised spline evaluation (1.9×), scalar special
functions (14.7×), heteroskedasticity-robust standard errors (1.55×), binomial
IRLS (2.31×), ranking-based AUC (6×), standardisation (1.5×) and single-threaded
random forests (2×) are all cases where the Python side pays per-call overhead
that a compiled loop does not.

**SVG emission, before and after.** The 2026-12-06 table published **0.85×** on
a 100k-point line — our only cross-language loss — and named number formatting
and per-point allocation as the cause. Profiling confirmed it: `fmt::num` cost
**59.3 ns per call**, and one line writes 200,000 coordinates, so formatting
alone was **11.9 ms of the 15.81 ms** criterion time (`svg/line_100k`). What
remained was a temporary `d` `String` holding the entire line and then copied
into the document, plus a `String` per paint and stroke attribute. The roadmap
blamed `PathOp` allocation; that was wrong — building the 100k `PathOp`s is
0.68 ms, and the allocations were the strings around them.

`fmt::push_num` now rounds the mantissa with exact integer arithmetic
(ties-to-even, and `-0.000` for a small negative, both matching `{:.3}`;
differential proptests cover random bit patterns, a dense ±1e6 coordinate range,
4,001 exact `k/16` ties (|k/16| ≤ 250.0625) and the `|x| >= 2^52` branch, and the six SVG goldens
stayed byte-identical; the PDF goldens added on 2026-12-09 pin the same
formatter on that backend). The writer
appends path data and attributes straight into the document buffer and reserves
once per path. Criterion, same process: **15.81 ms → 2.33 ms**. The
cross-language row, five interleaved rounds each: **2.64 ms vs 14.8 ms, 5.6×**.
PDF shares the formatter: **15.8 → 6.26 ms internally**, and 6.26 against
matplotlib's 16.4 ms (**2.6×**). 10k scatter — 10,000 marker paths then, each of
which built its own string — goes **21.6 → 2.68 ms internally**, 2.68 against
matplotlib's 55.6 ms (**20.7×**). Batching those markers into one path on
2026-12-09 removed most of the element overhead; the size numbers are above and
`cargo run --release -p plotforge --example scatter_size` re-runs them. The time
result is inconclusive: two criterion runs of `svg/scatter_50k` on the same
machine disagreed (no change, p = 0.21, and −13.2%, p = 0.00), so this change
makes no speed claim. The fast path is not a different output, which is the
whole point: a diff in the goldens would have failed the change.

**Scatter batching, before and after.** A 6 × 4 in figure with 10k default
circle markers used to write 10,000 marker paths. Opaque markers now share one
path with one subpath per point: **2,398,269 → 2,128,296 B** (−11.3%) and
**10,008 → 9** `<path>` elements; the PDF goes **2,446,778 → 2,136,809 B**
(−12.7%). Nothing moved: the pre-change shape kernels are copied into the test module as a
witness and the batched ops are compared with them bit-for-bit for all seven
shapes, and the rasterised
line+scatter golden differs from the previous render by 24 pixels of at most one
channel step. Translucent markers stay one element each, because merging them
would change how overlapping points blend. The remaining bytes are marker
geometry; element and attribute overhead is what the batch removes.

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

**Binomial GLM, before and after.** The 0.1 implementation refactored the
weighted design with a fresh Householder QR on every IRLS iteration. The
weighted cross-product is only 11 × 11, so IRLS now builds `X'WX` and `X'Wz` in
one sequential pass over a row-major copy of the design and factors them by
Cholesky: **130.3 ms → 37.8 ms**, a **3.4×** internal improvement (134.5 ms when
this session re-timed the 0.1 code, so 3.4–3.6×) that turns the row into a
**2.31×** win against statsmodels' 87.2 ms. The guard matters: normal equations
square the condition number, so the columns are equilibrated before the
factorisation and the finished fit is checked by evaluating the score in a fresh
pass from the data, falling back to the QR path if it does not vanish to `1e-9`.
Coefficients agree with statsmodels on the committed fixture to better than
1e-11, the tolerance the regression tests assert. Our
standard errors come from a second factorisation at the coefficients we return:
the first version reused the factorisation of the step that produced them — the
same staleness this section used to attribute to statsmodels — and that refactor
costs one more sweep (about 3 ms of the 37.8 ms). A test pins them to an
independently inverted `X'WX` at the reported means to 1e-12. statsmodels' own
`bse` is up to 4.3e-7 from that inverse because it whitens with an earlier IRLS
step. The 0.2 linear-algebra move then put the factor, the two triangular solves
and the triangular inverse into `numforge::linalg::Cholesky`, reusing one buffer
for the whole fit; a criterion run before and after reports 45.13 → 44.52 ms
(−0.5%, p = 0.48) and no change detected, and the fit's bits did not move. The
win there is the deleted duplicate kernels, not the clock.

**Losses we are not hiding.** The table currently has no row where Python wins.
That is a statement about these fourteen measured workloads on this machine, not
about the libraries: matplotlib's raster export is a place this table does not
measure and it is ahead, and SciPy's vectorised `gammaln` is at parity (4.3 vs
4.2 ns per element) rather than behind. The one cross-language loss the
0.1 table published — 100k-line SVG at 0.85× — was real, is explained above, and
is closed; it stays in this document's history rather than disappearing from it.

**One number deserves a caveat.** `solve_ivp` at 146× looks implausible. SciPy's
6 ms for 10 time units is mostly Python-level solver setup and step bookkeeping,
not floating-point work; a hand-written Python RK45 would be closer. We report
the measured number and the caveat together rather than claiming a 146× "win".

**ARIMA, exact MLE.** The old ARIMA was a conditional-sum-of-squares fit. The
replacement evaluates the exact Gaussian likelihood with an innovations-form
Kalman filter and reports numerical observed-information standard errors. There
is no cross-language row: statsmodels' exact MLE uses a different state-space
engine, and this page only publishes paired workloads. Criterion, 1000-point
ARMA(1,1), the whole `Arima::fit` call, 20 samples: **48.5 ms** (range
47.6–49.8 ms; `cargo bench -p statforge --bench regression -- arima_1e3`). This
is a tracking number, not a speed claim.

## Reproducing

```bash
python3 -m venv .venv-bench
.venv-bench/bin/pip install matplotlib scipy statsmodels scikit-learn numpy
cargo run --release -p benchcmp
.venv-bench/bin/python scripts/python_baseline.py
```

The Rust harness prints `name<TAB>nanoseconds` on stdout so the two outputs can
be diffed mechanically. It also writes `target/benchcmp-logit.csv`, and the
Python script fits that file rather than generating its own GLM data, which is
why the Rust command must run first. `crates/*/benches/*.rs` hold the finer-grained criterion
benchmarks used during development; they are not the source of this table.
