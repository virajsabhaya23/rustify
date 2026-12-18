# rustify

Project site: <https://virajsabhaya23.github.io/rustify/>

Native Rust replacements for the Python scientific stack — starting with the
part Python still does best: **figures**.

Six release crates plus one experimental, **38.1k source lines** (48.1k with
tests and examples), **781 passing tests** (785 with the optional `serde`
feature), no `unsafe`, no Python, no JavaScript runtime, no LaTeX install.

```rust
use plotforge::{Color, Figure, Theme};

let x: Vec<f64> = (0..200).map(|i| f64::from(i) / 20.0).collect();
let y: Vec<f64> = x.iter().map(|v| v.sin() * (-v / 6.0).exp()).collect();

let mut fig = Figure::new(6.0, 3.6)
    .theme(Theme::paper())
    .title("Damped response $y = e^{-t/6}\\sin t$");
fig.axes(0)
    .line(&x, &y)
    .color(Color::hex("#0072B2"))
    .width(1.6)
    .label("response");
fig.axes(0)
    .set_xlabel("time $t$ (s)")
    .set_ylabel("amplitude")
    .legend(true)
    .grid(true);

fig.save_svg("figure.svg")?;
fig.save_pdf("figure.pdf")?;
```

Both files are vector, both come from the same scene graph, and both are
byte-identical for a given figure: the renderer reads no clock, no RNG and no
hash-map iteration order, and the golden tests assert exact equality (SVG
strings, PDF bytes).

## Try it

The crates are not on crates.io yet. Clone the repository and run the examples:

```bash
git clone https://github.com/virajsabhaya23/rustify.git
cd rustify
cargo test --workspace
cargo run -p plotforge --example gallery
cargo run -p plotforge --example showcase
cargo run -p plotforge-live --example dashboard -- --html
```

`gallery` writes ten SVG and PDF figures to `target/gallery/`; `showcase`
renders the five real-data site figures from `site/data/` to `target/showcase/`
(add `-- --write` to refresh `site/figures/`, or `-- --check` to verify all ten
SVGs and five PDFs); `dashboard --html` writes a self-contained
`dashboard.html`. The Rust workspace needs Rust 1.85 or newer and has no Python
or LaTeX runtime requirement.

---

## Why this exists

The gap analysis in [`docs/gap-analysis.md`](docs/gap-analysis.md) is built from
PyPI downloads, crates.io release data and a feature audit done on **2026-12-06**.
The short version:

* The dominant Rust plotting crate, `plotters`, has **74.9M downloads in 90 days**
  but its last release was **2024-09-08**, and it is a drawing toolkit: no
  mathtext, no map projections, no statistical marks.
* `dataviz` 1.0 (2026-11-20) is genuinely capable — 120+ chart types,
  PNG/SVG/PDF/HTML/WASM, TeX math, nine projections, a bundled world map — and
  has **792 downloads in 90 days**. Capability exists; adoption and published
  verification do not. We say so in the design doc and do not compete on chart
  count.
* A Bokeh/Dash-style server **does not exist natively** — every Rust option wraps
  JavaScript.
* `statsmodels`-shaped inference exists only as `inferust` 0.9.1, released
  **2026-12-05**, with **108 downloads in 90 days**.
* scikit-learn glue (`anofox-ml`) and SciPy numerics (`scirs2`, `sci-rs`) are
  partially covered — which is why those two targets are scoped narrowly and
  ranked last.

So the thesis is not "nothing exists". It is: **Rust has prototypes; it lacks
verified, maintained, benchmarked replacements.**

## The crates

| Crate | What it does | Key idea |
| --- | --- | --- |
| [`plotforge`](crates/plotforge) | publication-oriented SVG + PDF figures | one `Scene`, two backends, byte-deterministic output |
| [`mathtext`](crates/mathtext) | TeX-subset math layout in labels | real metrics + fractions/radicals/accents without LaTeX |
| [`geoproj`](crates/geoproj) | 8 map projections with inverses | spherical formulas, tested round-trips, antimeridian clipping |
| [`plotforge-live`](crates/plotforge-live) | Bokeh/Dash-style server dashboards | server renders SVG; browser only swaps markup |
| [`numforge`](crates/numforge) | SciPy-shaped numerics | one `Result`, error estimates, 1e-12 target (1e-11 for distribution CDFs) |
| [`statforge`](crates/statforge) | statsmodels-shaped inference | formula interface, HC0–HC3, diagnostics, ANOVA |
| [`learnforge`](crates/learnforge) | scikit-learn-shaped glue | pipeline, CV, grid search (experimental; ranked last in the gap analysis) |

Per-crate line counts are deliberately not listed: they drifted within a single
commit. The tree is 38,115 lines of library source (48,070 including tests,
benches and examples);
`find crates -path '*/src/*' -name '*.rs' | xargs cat | wc -l` is the source of truth.

**Release set (0.1):** four products — `plotforge`, `plotforge-live`,
`numforge`, `statforge` — plus the two reusable cores they build on, `mathtext`
and `geoproj`. `learnforge` ships as **experimental and outside the release
set**: the gap analysis ranked it last (gap 3.5, differentiation 4/10) because
`anofox-ml` and `linfa` already cover that category. It stays in the tree so the
work is not lost and can be judged on real code; it can be promoted or dropped
in 0.2. `crates/benchcmp` is the cross-language timing harness; it is not a
library.

`plotforge` has an optional `serde` feature: `Scene` and every type it contains
derive `Serialize`/`Deserialize` for caching and remote rendering. It is off by
default, so the default build gains no dependency.

### Server-rendered dashboards

```rust
let mut doc = Document::new("Sales");
doc.add_table("sales", table);
doc.add_plot(PlotSpec::line("sales", "day", "revenue").title("Revenue"));
doc.slider("window", 1.0, 90.0, 30.0);
doc.on_change(|state, doc| {
    let window = state.number("window").unwrap_or(30.0) as usize;
    doc.replace_table("sales", windowed(window));
    Ok(())
});
let server = doc.serve("127.0.0.1:8080")?;
```

The browser gets HTML, inline CSS and an inline script; every widget change posts
JSON and receives fresh SVG. There is no charting library on the client, no
bundler, and no client-side data model to drift out of sync.

### Inference, not just prediction

```rust
let df = DataFrame::from_csv_str(csv)?;
let model = ols(&df, "y ~ x1 + C(group) + x1:x2")?;
println!("{}", model.summary());
let robust = model.robust_se(CovKind::Hc3)?;
let diag = model.diagnostics();
```

### Numerics with an accuracy contract

```rust
let r = quad::integrate(|x| (-x * x).exp(), 0.0, f64::INFINITY, &Default::default())?;
assert!(r.converged);
assert!((r.value - std::f64::consts::FRAC_PI_4.sqrt()).abs() < 1e-9);
```

## Measured performance

Full methodology and the caveats in [`docs/benchmarks.md`](docs/benchmarks.md).
Same machine, 2026-12-06, with the three renderer rows re-measured 2026-12-07;
best of repeated samples.

| Workload | Rust | Python | Ratio |
| --- | ---: | ---: | ---: |
| 10k scatter → SVG | 2.68 ms | 55.6 ms | **20.7× faster** |
| 100k line → SVG | 2.64 ms | 14.8 ms | **5.6× faster** |
| 100k line → PDF | 6.26 ms | 16.4 ms | **2.6× faster** |
| Adaptive quadrature | 0.64 µs | 7.71 µs | **12.0× faster** |
| Cubic spline build (1k) | 7.7 µs | 49.8 µs | **6.5× faster** |
| Cubic spline eval (10k, vector) | 19.4 µs | 36.7 µs | **1.9× faster** |
| `ln_gamma` (scalar) | 4.2 ns | 61.8 ns | **14.7× faster** |
| OLS 100k × 10 | 15.1 ms | 17.0 ms | 1.13× |
| OLS + HC3 | 3.59 ms | 5.55 ms | **1.55× faster** |
| Binomial GLM 100k × 10 | 37.8 ms | 87.2 ms | **2.31× faster** |
| StandardScaler 100k × 20 | 4.2 ms | 6.4 ms | **1.51× faster** |
| ROC AUC, 1M scores | 19.6 ms | 118.5 ms | **6.05× faster** |

The 0.1 table's one loss — 100k-line SVG at 0.85× — is closed and stays in
`docs/benchmarks.md` as a measured before/after (15.81 → 2.33 ms in criterion,
5.6× against matplotlib), not quietly re-run until it looked good.

## How it is verified

* **781 tests** (785 with `--features serde`): unit, integration, property
  (`proptest`), doc tests.
* **Golden images**: eighteen committed SVG and eighteen committed PDF goldens
  (line+scatter with mathtext, grouped bars, boxplot, violin, stream graph,
  stream baselines, 2D histogram and hexbin, polar panel, legend solver,
  heatmap, colour bars, labelled colour bar, horizontal colour bars, colour
  norms, log–log, geo map, geographic scatter colours, minor grid), both
  backends compared byte-for-byte; regenerate explicitly with
  `UPDATE_GOLDEN=1`.
* **Showcase figures**: five real-data figures are generated from committed CSV
  files in `site/data/` by
  `cargo run -p plotforge --example showcase -- --check`, which runs in pull
  request CI and in the Pages workflow before deploying. Each figure has a
  desktop SVG and PDF plus a   narrow-screen SVG with larger type. Research notes and figure decisions are
  in [`docs/design/showcase-figures.md`](docs/design/showcase-figures.md).
* **Scene JSON**: a Python-built fixture with every primitive variant
  round-trips exactly through the versioned `ScenePayload` (unknown versions and
  fields are errors), and all eighteen golden scenes re-render byte-identically
  after a round-trip (`--features serde`).
* **CI**: GitHub Actions runs on every push to `main` and every pull request.
  It checks formatting, clippy, rustdoc (default and all features), workspace
  tests (default and `serde`), the showcase-figure `--check`, the site
  structure check, the benchmark-table check, all 16 Python reference `--check`
  scripts, the WASM build, `cargo deny`, and the Python bindings wheel build
  and smoke test. The Pages workflow also checks the committed showcase figures
  and the site structure before deploy.
  Both workflows can also be run manually.
* **Golden layout**: every mathtext construct dumped to `tests/golden/basic.txt`
  with coordinates, so a metrics change is visible in review.
* **PDF structure**: header, xref byte offsets, page count and balanced graphics
  state are asserted, and the committed PDF goldens pin the bytes.
* **Reference values**: `numforge` compares 136 fixtures against mpmath
  (40-digit) values plus five linear-algebra cases against `NumPy`'s Cholesky
  factor, LU solve and triangular inverse; `statforge` checks OLS/p-values
  against exact rational arithmetic; `plotforge` checks quartiles and tick
  selection against hand values.
* **Determinism**: two renders of the same figure produce identical bytes, so a
  diff means a real change.

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
cargo test --workspace
cargo test --workspace --features serde
cargo deny check
python3 scripts/check_benchmarks.py
python3 scripts/check_site.py
```

## What does not work (yet)

Honest list, also in each crate's docs:

* **No built-in PNG/raster export.** An 8×8 bitmap font failed the text bar:
  blocky at 300 DPI, and 11 of 19 probed math glyphs missing. Rasterise the SVG
  with `resvg` using the tested recipe in
  [`docs/png-bridge.md`](docs/png-bridge.md).
* **PDF uses base-14 fonts only** — no font embedding, so PDF text metrics can
  differ slightly from SVG.
* **Mathtext is a subset**: no `\begin{align}`, no colour commands.
* **Colour norms are linear or log10 only.** The log norm omits non-positive
  values (empty bins and non-positive points are left blank), wide log colour
  bars thin major decades to the tick budget, and discrete boundaries,
  `mincnt` and `C` reduction are not implemented. Colour bars are vertical or
  horizontal, one per axes with a fixed strip. A value-coloured geographic
  scatter bar needs a geographic axes and a non-zero range.
* **Projections are spherical**, not PROJ/EPSG-exact.
* **Dashboards are request/response**, not websockets; one document per process.
  The server caps request heads at 16 KiB, bodies at 1 MiB, 64 concurrent
  connections, and uses 5 s read/write timeouts.
* **No sparse/SciPy-specialised** structures, no stiff ODE solvers.
* **`learnforge`'s differentiation is thin** — `anofox-ml` already covers the
  glue. `ROADMAP.md` records the scope decision.
* **Not published to crates.io.** `publish = false` until the API stabilises.

## Python interop

`bindings/python` is a PyO3 + maturin module (`rustify`) exposing exactly:

* `rustify.Figure` — `title/xlabel/ylabel`, `line/scatter/bar/hist`,
  `legend/grid`, and `svg()`, `pdf()`, `save_svg()`, `save_pdf()`;
* `rustify.erf(x)`, `rustify.ln_gamma(x)`, `rustify.normal_cdf(x, mu, sigma)`;
* `rustify.ols_summary(csv, formula)` — a statsmodels-style report string.

So a Python codebase can move one figure pipeline or one hot path at a time.
It is a separate workspace and not a member of the main one. CI builds the abi3
wheel, installs it, and runs `bindings/python/test_bindings.py` on every push
and pull request. See [`bindings/python/README.md`](bindings/python/README.md).

## Repository map

```
.github/          CI and Pages workflows, issue/PR templates
site/             GitHub Pages project site (see site/README.md)
crates/           the seven libraries + benchcmp
docs/
  gap-analysis.md the evidence behind the selection
  api-contracts.md the frozen interfaces between crates
  benchmarks.md   measured, reproducible comparison
  design/         one-page design docs per crate
  status/         per-agent progress reports
scripts/          evidence collection + Python baselines
bindings/python/  PyO3 bindings
```

## Contributing

Contributions are welcome. Read [`CONTRIBUTING.md`](CONTRIBUTING.md) for the
local checks and pull-request process, [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md)
for community expectations, and [`SECURITY.md`](SECURITY.md) to report a
vulnerability privately. Release notes are in [`CHANGELOG.md`](CHANGELOG.md).

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your
option.
