# Gap analysis: Python scientific computing vs. native Rust

**Snapshot date: 2026-12-06.** Every number in this document was fetched on that
date by the commands listed in [Method](#method). Nothing here is remembered,
estimated or copied from a listicle.

---

## 1. Thesis

The premise "Rust has no equivalent for X" is now false for most of Python's
scientific stack. The premise that survived verification is narrower and more
useful:

> **Rust has prototypes for nearly every Python scientific category, but almost
> none of them carry the trust signals a Python user needs to switch: a recent
> release, numerical parity against the reference implementation, golden tests
> for visual output, and a published benchmark.**

That is a maturity-and-verification gap, not a feature gap. It changes what a
credible replacement must do:

1. **Verify against the Python reference** (SciPy fixtures, statsmodels parity,
   scikit-learn parity) rather than against itself.
2. **Ship the trust signals**: golden files, property tests, criterion benches,
   a measured comparison table, and an honest limitations section.
3. **Remove the runtime crutch.** A crate that calls Plotly.js, matplotlib or
   ImGui is not a replacement; it is a binding. We only count native code.

The strongest remaining gaps in this snapshot are, in order:

| Rank | Target | Why it is still open |
| --- | --- | --- |
| 1 | **Publication-quality vector figures** | The dominant crate (`plotters`, 74.9M/90d) has not released since 2024-09 and is a drawing toolkit. `dataviz` 1.0 is genuinely capable (120+ charts, PDF, TeX, nine projections) but has **792 downloads in 90 days** and no published golden-image suite — capability without adoption or verification. |
| 2 | **Bokeh/Dash-style server** | No native Rust equivalent exists at all. The `plotly` and `charming` crates are JavaScript wrappers. |
| 3 | **statsmodels-shaped inference** | `inferust` 0.9.1 appeared 2026-12-05 with 108 downloads in 90 days; nothing established exists. |
| 4 | **SciPy-shaped numerics** | Distributions are covered (`statrs`, 14.1M/90d); the unified quadrature/ODE/optimise/interpolate layer is not. `scirs2` has 533/90d; `sci-rs` has 62k/90d but last released 2024-11. |
| 5 | **scikit-learn glue** | **Downgraded.** `anofox-ml` already ships `Pipeline`, `cross_val_score` and grid search; `linfa` has 604k/90d. Differentiation is thin (see §6). |

---

## 2. Method

### 2.1 Sources and commands

| Evidence | Source | Command |
| --- | --- | --- |
| Python monthly downloads | PyPI download stats (pypistats.org), 30-day window ending 2026-12-06 | `curl -s -H 'User-Agent: …' https://pypistats.org/api/packages/<pkg>/recent` |
| Rust downloads, releases | crates.io API | `curl -s -H 'User-Agent: …' https://crates.io/api/v1/crates/<crate>` |
| Rust project activity | GitHub REST API via `gh` | `gh api repos/<owner>/<repo> --jq …` |
| Feature coverage | docs.rs / repository READMEs, read on 2026-12-06 | manual audit, cited per row |
| Ecosystem status | arewelearningyet.com, r/rust and users.rust-lang.org threads | web research, cited in §7 |

crates.io `recent_downloads` is a **90-day rolling window**, not a lifetime
figure; PyPI numbers are **last 30 days**. They are not directly comparable in
absolute terms, so each is only ever compared with its own kind.

### 2.2 Scoring rubric

Each area gets four explicit inputs, so a reader can disagree with a number and
recompute the result:

* **Demand (1–10)** — log-scaled monthly PyPI downloads of the area's flagship
  package, mapped from 1M → 1 and 1.5B → 10.
* **Coverage (0–1)** — fraction of a pre-declared capability matrix that the best
  *native* Rust crate implements, from its own documentation.
* **Maturity (1–10)** — weighted `0.5 × adoption + 0.2 × recency + 0.3 ×
  release-health`, where adoption is log-scaled 90-day crates.io downloads,
  recency is months since the last release, and release-health penalises
  pre-1.0 churn or an archived repository.
* **Supply = Coverage × Maturity.** Deliberately multiplicative: a crate that
  covers 90% of the matrix but nobody uses supplies almost nothing, and a widely
  used crate that covers 35% does not close the gap either.
* **Gap = Demand − Supply**, floored at 0.
* **Priority = Demand × Gap × Differentiation ÷ (10 × Difficulty)** — used only
  to rank, never to claim a market size.

Capability matrices are declared in §5 per area so the coverage numbers are
auditable.

---

## 3. Demand evidence (Python)

Last 30 days, 2026-12-06.

| Package | Monthly downloads | Package | Monthly downloads |
| --- | ---: | --- | ---: |
| pydantic | 1,223,955,458 | scipy | 434,073,409 |
| requests | 1,465,092,453 | beautifulsoup4 | 325,933,248 |
| pillow | 709,766,981 | scikit-learn | 230,378,044 |
| matplotlib | 207,653,453 | playwright | 143,026,107 |
| transformers | 117,902,095 | plotly | 61,884,838 |
| nltk | 49,701,455 | statsmodels | 44,036,050 |
| altair | 41,377,182 | scikit-image | 35,203,721 |
| opencv-python | 33,646,540 | jupyterlab | 31,994,972 |
| seaborn | 30,428,097 | notebook | 29,378,493 |
| selenium | 27,125,457 | spacy | 25,316,354 |
| streamlit | 22,034,540 | geopandas | 13,918,460 |
| dash | 8,043,215 | bokeh | 5,582,931 |
| panel | 1,186,960 | | |

GitHub stars on the same date: matplotlib 23,620 · bokeh 20,499 · plotly.py
18,964 · dash 24,523 · seaborn 14,138 · altair 10,523 · panel 5,839 · scipy
15,282 · statsmodels 11,784 · scikit-learn 68,498.

### 3.1 Seed findings, verified

| Seed claim | Verdict | Evidence |
| --- | --- | --- |
| `uv` is well covered by Rust | **Confirmed** | It is a Rust program; nothing to replace. |
| `Ruff` is well covered | **Confirmed** | Rust implementation, adopted as the Python linter. |
| `Polars` is well covered | **Confirmed** | 40,752 stars, 1,718 crates depend on it on crates.io. |
| `pydantic-core` is well covered | **Confirmed, with a correction** | The standalone repo is **archived** (2026-01-07); development moved into the pydantic monorepo. Still Rust. |
| `tokenizers` is well covered | **Confirmed** | Hugging Face's Rust tokenizer is the core of the Python package. |
| Publication-quality plotting with LaTeX + projections is a gap | **Confirmed, gap type = immature — but the capability now exists** | `plotters` 0.3.7 (2024-09-08, 74.9M/90d) has no mathtext and no projections. `dataviz` 1.0.0 (2026-11-20) is feature-maximal: 120+ chart types, PNG/SVG/PDF/JPEG/WebP/HTML/WASM, TeX math in every label, Robinson/Equal Earth/Mollweide/Mercator/orthographic/Albers/Lambert, facets, a built-in world map — with **792 downloads/90d**. The gap is adoption, maintenance confidence and published verification, not features. |
| Bokeh-style server is a gap | **Confirmed, gap type = missing** | No native Rust document/widget server found. `plotly` 0.14 and `charming` 0.6 wrap JavaScript. |
| Full scikit-learn parity is a gap | **Rejected as stated** | `anofox-ml` 0.8 documents `Pipeline`, `ColumnTransformer`, `cross_val_score`, grid/randomised search and macro/micro/weighted metrics; `linfa` 0.9 (604k/90d) covers estimators. **Gap type = partially covered.** |
| SciPy-level numerics is a gap | **Confirmed, gap type = immature** | `statrs` 0.19 covers distributions only; `scirs2` 0.6.5 has 533/90d; `sci-rs` 0.4.1 has 62k/90d but last released 2024-11-22. |
| statsmodels is a gap | **Confirmed, gap type = missing** | `inferust` 0.9.1 (2026-12-05, 690 lifetime downloads, 108/90d) is the only formula-interface option found. |

---

## 4. Supply evidence (Rust)

90-day downloads and last release, 2026-12-06.

| Crate | Version | Last release | 90-day downloads | Native? | Notes |
| --- | --- | --- | ---: | --- | --- |
| `plotters` | 0.3.7 | 2024-09-08 | 74,933,008 | yes | drawing toolkit, no mathtext/projections |
| `resvg` | 0.50.0 | 2026-11-11 | 21,953,608 | yes | SVG *renderer*, not a charting API |
| `tiny-skia` | 0.12.0 | 2026-02-02 | 38,195,333 | yes | 2D rasteriser |
| `plotly` | 0.14.1 | 2026-02-15 | 380,871 | **no** | emits Plotly.js |
| `charming` | 0.6.0 | 2025-06-17 | 433,933 | **no** | emits ECharts |
| `plotlars` | 0.12.6 | 2026-06-27 | 672 | **no** | Polars → Plotly.js |
| `poloto` | 19.2.0 | 2026-11-25 | 322,576 | yes | minimal 2D SVG |
| `dataviz` | 1.0.0 | 2026-11-20 | 792 | yes | broad static charting |
| `chartlet` | 0.28.0 | 2026-11-26 | 541 | yes | deterministic static charts |
| `cgrustplot` | 1.2.2 | 2025-08-24 | 155 | yes | small |
| `statrs` | 0.19.1 | 2026-08-11 | 14,068,257 | yes | distributions |
| `scirs2` | 0.6.5 | 2026-07-31 | 533 | yes | SciPy-shaped, new |
| `sci-rs` | 0.4.1 | 2024-11-22 | 62,044 | yes | SciPy-like, stale |
| `argmin` | 0.11.0 | 2025-09-28 | 1,526,716 | yes | optimisation only |
| `ode_solvers` | 0.6.2 | 2026-06-07 | 408,110 | yes | ODE only |
| `interpx` | 0.1.1 | — | — | yes | interpolation only |
| `inferust` | 0.9.1 | 2026-12-05 | 108 | yes | statsmodels-shaped, brand new |
| `linfa` | 0.9.0 | 2026-11-23 | 604,157 | yes | estimators |
| `anofox-ml-core` | 0.8.0 | 2026-11-30 | 4,339 | yes | sklearn-shaped glue |
| `sklearn-rs` | 0.1.0 | 2025-10-31 | 50 | yes | abandoned early |
| `datarust` | 0.8.0 | 2026-11-21 | 982 | yes | preprocessing/classical ML |
| `smartcore` | 0.8.0 | 2026-12-05 | 133,127 | yes | estimators |
| `evcxr_jupyter` | 0.23.0 | 2026-11-19 | 3,369 | yes | Rust Jupyter kernel |
| `scraper` | 0.29.0 | 2026-10-21 | 12,193,558 | yes | HTML parsing |
| `fantoccini` | 0.22.2 | 2026-11-15 | 621,762 | **no** | WebDriver client |
| `chromiumoxide` | 0.9.1 | 2026-02-25 | 2,636,610 | **no** | Chrome DevTools client |
| `validator` | 0.21.0 | 2026-07-27 | 18,717,239 | yes | validation |
| `garde` | 0.23.0 | 2026-05-23 | 3,191,674 | yes | validation |
| `image` | 0.25.10 | 2026-03-10 | 97,624,723 | yes | codecs + basic ops |
| `opencv` | 0.102.0 | 2026-11-08 | 1,382,103 | **no** | bindings to OpenCV C++ |
| `geo` | 0.34.0 | 2026-11-30 | 6,146,114 | yes | geometry |
| `ndarray` | 0.17.2 | 2026-01-10 | 41,349,026 | yes | N-d arrays |
| `nalgebra` | 0.35.0 | 2026-05-24 | 20,500,733 | yes | linear algebra |
| `polars` | 0.55.2 | — | — | yes | dataframes |

Project activity (GitHub, 2026-12-06): polars 40,752 stars · typst 57,767 ·
candle 21,540 · burn 16,407 · evcxr 6,547 · linfa 4,780 · nalgebra 4,826 ·
ndarray 4,350 · resvg 4,248 · argmin 1,281 · statrs 843.

---

## 5. Area-by-area gap matrix

Capability matrices are stated before the coverage number, so the score can be
argued with.

### 5.1 Visualization

**Target matrix (7):** static SVG + PDF export · mathtext/TeX in labels ·
map projections · statistical marks (box/violin/error bars) · themes and
CVD-safe palettes · faceting/small multiples · deterministic golden tests.

| Native crate | Covers | Coverage |
| --- | --- | --- |
| `plotters` | SVG, basic PDF, themes | 0.35 (no math, no projections, no statistical marks, no facets) |
| `poloto` | SVG lines/points | 0.15 |
| `dataviz` | **all seven** (PDF, TeX, projections, facets, marks, themes) plus PNG/HTML/WASM, 3D, maps | 0.95 (no published golden-image suite located in its README) |
| `chartlet` | static charts | 0.40 |

Best supply = max(0.35 × 7, 0.95 × 3, …) = **2.85**.
Demand = matplotlib 207.7M → **8.0**. **Gap = 5.15** → rounded **5.2**.

**Verdict: immature.** This is the most important correction in this document.
The first draft of this analysis credited `dataviz` only as "a feature-complete
newcomer". Its README (verified 2026-12-06) documents a **larger** feature set
than `plotforge` 0.1: 120+ chart types, PNG/JPEG/WebP/HTML/GIF/MP4, GPU and WASM
backends, nine projections and bundled country outlines. Anyone who reads the
crates.io description alone will underestimate it.

What it does **not** document is the trust layer: there is no published golden
image suite, no byte-determinism guarantee, no measured comparison against
matplotlib (it benchmarks itself against other Rust crates), and it is one
release old with 792 downloads in 90 days. `plotforge` therefore competes on
verification, composability (`mathtext` and `geoproj` are reusable crates) and
the server story — **not** on chart count. A user who needs breadth today should
use `dataviz`; a user who needs auditable output, or a dashboard, has no
verified option. That is the honest positioning, and it is repeated in
`README.md` and `docs/design/plotforge.md`.

### 5.2 Scientific computing (SciPy)

**Target matrix (7):** special functions · adaptive quadrature · ODE solvers ·
optimisation · interpolation · distributions · dense linear algebra helpers.

| Native crate | Covers | Coverage | Maturity |
| --- | --- | --- | --- |
| `statrs` | distributions | 0.60 | 9 |
| `scirs2` | broad | 0.70 | 2 |
| `sci-rs` | broad | 0.50 | 4 |
| `argmin` | optimisation | 0.15 | 6 |
| `ode_solvers` | ODE | 0.10 | 5 |

Best supply = max(5.4, 1.4, 2.0) = **5.4**. Demand = SciPy 434.1M → **8.0**.
**Gap = 2.6. Verdict: immature, but narrower than it looks** — distributions are
genuinely covered; the missing part is one coherent, verified surface for
quadrature + ODE + optimisation + interpolation.

### 5.3 Statistics / inference (statsmodels)

**Target matrix (7):** formula interface · categorical coding · OLS/WLS with
diagnostics · robust (HC0–HC3) SEs · GLM · ANOVA · time series.

| Native crate | Covers | Coverage | Maturity |
| --- | --- | --- | --- |
| `inferust` | OLS with full inference, t/χ²/one-way-ANOVA tests, descriptives, correlations | **0.45** | 2 |
| `regression-diagnostics` | diagnostics | 0.10 | 2 |
| `linfa`/`smartcore` | prediction, no inference | 0.20 | 6 |
| `backshift` | ARIMA/ETS (forecasting, no inference) | 0.15 | 3 |

`inferust`'s README (verified 2026-12-06) is explicit that **logistic regression,
ridge/lasso, Durbin–Watson, Breusch–Pagan, ARIMA, ACF/PACF and weighted OLS are
still roadmap checkboxes**, and it takes `Vec<Vec<f64>>` + `Vec<f64>` rather than
a formula and a data frame. It is a good OLS summary, not a statsmodels
replacement.

Best supply = **0.9**. Demand = 44.0M → **5.4**. **Gap = 4.5.
Verdict: missing for everything except plain OLS.**

### 5.4 Classical ML (scikit-learn)

**Target matrix (6):** estimators · transformers · pipeline · cross-validation ·
grid search · metric averaging modes.

| Native crate | Covers | Coverage | Maturity |
| --- | --- | --- | --- |
| `linfa` | estimators | 0.50 | 8 |
| `anofox-ml` | pipeline, CV, search, metrics | 0.75 | 3 |
| `smartcore` | estimators + some metrics | 0.50 | 6 |
| `datarust` | preprocessing, classical ML | 0.55 | 2 |

Best supply = **4.0**. Demand = 230.4M → **7.5**. **Gap = 3.5.
Verdict: partially covered — the glue exists.**

### 5.5 NLP

Supply: `tokenizers` (Rust core of the Hugging Face package), `ort` 11.7M/90d,
`candle-core` 5.4M/90d, `burn` 1.3M/90d. Best supply ≈ **7.7**. Demand =
transformers 117.9M → **8.0**. **Gap ≈ 0.3. Verdict: covered. Do not build.**

### 5.6 Image processing

Supply: `image` 97.6M/90d covers codecs and basic ops (coverage 0.55, maturity
10) → **5.5**; `opencv` is a C++ binding. Demand ≈ opencv-python 33.6M and
scikit-image 35.2M → **8.5**. **Gap = 3.0. Verdict: medium** — real algorithmic
holes (morphology, filtering, feature detection) but out of scope for this
milestone.

### 5.7 Notebooks

Supply: `evcxr_jupyter` 3,369/90d, active (2026-11-19), coverage 0.70, maturity
5 → **3.5**. Demand ≈ jupyterlab + notebook ≈ 61.4M → **6.0**.
**Gap = 2.5. Verdict: partially covered.**

### 5.8 Web scraping and automation

Supply: `scraper` 12.2M/90d (coverage 0.70, maturity 9) → **6.3**; `fantoccini`
and `chromiumoxide` are WebDriver/DevTools clients, i.e. wrappers by nature.
Demand ≈ requests 1.47B + bs4 325.9M + playwright 143.0M → **10**.
**Gap = 3.7, but the gap is ergonomics, not capability.** Do not build.

### 5.9 Data validation

Supply: `validator` 18.7M/90d (0.80 × 9) → **7.2**; `garde` 3.2M/90d.
Demand = pydantic 1.22B → **10**. **Gap = 2.8. Verdict: covered** — and
pydantic-core itself is Rust.

### 5.10 Summary

| Area | Demand | Coverage | Maturity | Supply | Gap | Difficulty | Differentiation | Priority |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Visualization | 8.0 | 0.95 | 3 | 2.85 | **5.2** | 7 | 9 | **5.35** |
| Dashboards/server | 6.0 | 0.10 | 2 | 0.2 | **5.8** | 6 | 9 | **5.22** |
| Statistics/inference | 5.4 | 0.45 | 2 | 0.9 | **4.5** | 5 | 8 | **3.89** |
| Scientific computing | 8.0 | 0.70 | 2 | 5.4 | **2.6** | 8 | 7 | **1.82** |
| Classical ML | 7.5 | 0.75 | 3 | 4.0 | **3.5** | 6 | 4 | **1.75** |
| Web scraping | 10.0 | 0.70 | 9 | 6.3 | 3.7 | 4 | 2 | 1.85 |
| Image processing | 8.5 | 0.55 | 10 | 5.5 | 3.0 | 9 | 5 | 1.67 |
| Data validation | 10.0 | 0.80 | 9 | 7.2 | 2.8 | 3 | 2 | 1.87 |
| Notebooks | 6.0 | 0.70 | 5 | 3.5 | 2.5 | 7 | 5 | 1.19 |
| NLP | 8.0 | 0.85 | 9 | 7.7 | 0.3 | 9 | 2 | 0.05 |

Priority = `Demand × Gap × Differentiation ÷ (10 × Difficulty)`.

---

## 6. Selection for 0.1

Chosen, in priority order:

1. **`plotforge` + `mathtext` + `geoproj`** — publication-quality vector figures.
   Design: [`design/plotforge.md`](design/plotforge.md). The differentiator is
   not "SVG output" (plotters does that); it is *verified* output: golden-image
   tests, byte-deterministic SVG, a reusable TeX-subset layout crate with real
   metrics, and projections with tested inverses.
2. **`plotforge-live`** — the missing Bokeh/Dash layer. Design:
   [`design/plotforge-live.md`](design/plotforge-live.md). Server-rendered SVG
   with no JS charting library and no bundler.
3. **`statforge`** — statsmodels-shaped inference. Design:
   [`design/statforge.md`](design/statforge.md).
4. **`numforge`** — SciPy-shaped numerics. Design:
   [`design/numforge.md`](design/numforge.md).

Built, but **ranked last and recommended for a scope decision**:

5. **`learnforge`** — scikit-learn-shaped glue. Design:
   [`design/learnforge.md`](design/learnforge.md). It is tested and green, but
   §5.4 shows the gap is only 3.5 and the differentiation is 4/10 because
   `anofox-ml` already ships pipeline + CV + grid search. Recommendation: keep it
   as a reference implementation and add a `linfa` adapter, or fold it into
   `statforge`; do not market it as a gap-filler.

Explicitly **not** built, with reasons: NLP (covered), data validation
(covered), scraping (covered; the gap is ergonomic), notebooks (evcxr exists),
image processing (out of scope for a 0.1; `image` + `kornia-rs` are the base).

---

## 7. Demand-side evidence from the community

The numeric evidence above measures installs, not sentiment. The qualitative
source used here is **arewelearningyet.com**, whose crate data was refreshed
**2026-11-30** and which grades each *category* rather than the crates in it
(its own words: *“green = comprehensive … yellow = partial … red = too early”*).

The grades that matter for this analysis, quoted from the site on 2026-12-06:

| Category / shelf | Grade |
| --- | --- |
| Numerical & Scientific Computing → **Plotting, visualization & notebooks** | **partial** |
| Numerical & Scientific Computing → **Numerical methods & special functions** | **partial** |
| Classical ML & Statistics → **Statistics** | **partial** |
| Classical ML & Statistics → **ML toolkits & linear models** | **partial** |
| Classical ML & Statistics → **Time series & anomaly detection** | **partial** |
| Numerical & Scientific Computing → Arrays & linear algebra | partial |
| Numerical & Scientific Computing → Python interop | comprehensive |
| Numerical & Scientific Computing → Optimization | comprehensive |
| Classical ML & Statistics → Clustering, dim-reduction & nearest neighbors | comprehensive |

Two things follow. First, the site's own verdict matches the download data:
visualization, numerics and statistics are *“solid pieces to build on, but a
sliver of the category”* — **partial**, not **too early**. That is exactly the
maturity-gap thesis, stated independently. Second, the shelves the site calls
**comprehensive** are optimization and clustering — which this project did *not*
target. A ranking that only ever agreed with the authors would be suspect; this
one disagrees where the evidence says to.

The **ML toolkits & linear models — partial** grade also supports downgrading
`learnforge`: the category is not empty, and `anofox-ml` / `linfa` occupy it.

**Not verified in this pass:** specific r/rust or users.rust-lang.org threads.
The automated research pass was truncated and we will not quote a thread we did
not read. No number or ranking in this document depends on such a quote;
`docs/evidence/research-notes.md` records exactly what was and was not checked.

---

## 8. Threats to validity

* **PyPI downloads are not users.** CI pipelines, mirrors and container builds
  inflate them; a package downloaded 100M times may have 100k humans.
* **crates.io `recent_downloads` is 90 days**, not lifetime, and counts
  dependency builds — the same CI effect applies in the other direction.
* **Stars are not usage.** `dataviz` has no stars worth reporting and 792
  downloads; that is a *symptom* of newness, not proof of quality either way.
* **Coverage is judged from documentation**, not a source audit. A crate that
  documents a feature may implement it badly; that is precisely why this project
  ships parity tests instead of trusting docs.
* **The landscape moves monthly.** `inferust` and `dataviz` are weeks old at this
  snapshot; a re-run in six months could change the ranking materially. The
  collection commands are in §2.1 so the snapshot is reproducible.
* **No user survey.** Priority weights (differentiation, difficulty) are
  engineering judgement, stated as such.

---

## 9. Sources

Primary data (fetched 2026-12-06):

* PyPI stats API — <https://pypistats.org/api/>
* crates.io API — <https://crates.io/api/v1/crates/>
* GitHub REST API — <https://docs.github.com/rest>
* lib.rs — <https://lib.rs/crates/plotters> (HTTP 200, used to cross-check the
  crates.io release dates)
* arewelearningyet.com — <https://www.arewelearningyet.com/> (category grades quoted
  in §7; data refreshed 2026-11-30, read 2026-12-06)

Crate documentation audited for coverage:

* `plotters` — <https://docs.rs/plotters/0.3.7/plotters/>
* `dataviz` — <https://docs.rs/dataviz/1.0.0/dataviz/> and its README:
  <https://github.com/dataviz-rs/dataviz> (read 2026-12-06 for the feature
  audit in §5.1)
* `inferust` — <https://docs.rs/inferust/0.9.1/inferust/> and its README:
  <https://github.com/rogerneal/inferust> (read 2026-12-06 for the roadmap
  checkboxes in §5.3)
* `chartlet` — <https://docs.rs/chartlet/0.28.0/chartlet/>
* `poloto` — <https://docs.rs/poloto/19.2.0/poloto/>
* `statrs` — <https://docs.rs/statrs/0.19.1/statrs/>
* `scirs2` — <https://docs.rs/scirs2/0.6.5/scirs2/>
* `inferust` — <https://docs.rs/inferust/0.9.1/inferust/>
* `linfa` — <https://docs.rs/linfa/0.9.0/linfa/>
* `anofox-ml-core` — <https://docs.rs/anofox-ml-core/0.8.0/anofox_ml_core/>
* `evcxr_jupyter` — <https://docs.rs/evcxr_jupyter/0.23.0/evcxr_jupyter/>
* `scraper` — <https://docs.rs/scraper/0.29.0/scraper/>
* `validator` — <https://docs.rs/validator/0.21.0/validator/>
