# `rustify` API contracts

This document is the **coordination surface** for the workspace. Every crate owner
codes against it. If a change is required, propose it in the PR that needs it and
update this file in the same commit — never silently diverge.

Status: **v1, frozen for the 0.1 milestone.**

---

## 1. Cross-cutting conventions

| Rule | Value |
| --- | --- |
| Edition / MSRV | Rust 2024, MSRV 1.85 |
| Numeric type | `f64` everywhere in the public API; `usize` for indices |
| `unsafe` | **forbidden** workspace-wide (`unsafe_code = "forbid"`) |
| Errors | one `Error` enum per crate, `impl std::error::Error`, `pub type Result<T> = std::result::Result<T, Error>` |
| Error deps | hand-written `Display`/`Error` impls; **no `thiserror`** in 0.1 (keeps the dependency graph at zero for leaf crates) |
| Panics | public APIs never panic on user data; they return `Err`. `unwrap` is allowed only on invariants proven one line above (with a comment) |
| Determinism | every renderer output is byte-stable for identical input; floats are formatted through `plotforge::fmt::num` so goldens are stable |
| Feature flags | additive only, default features must build with `--no-default-features` |
| Docs | `missing_docs` is denied by `cargo clippy -- -D warnings`: every public item has a doc comment, every crate has a runnable example in its crate docs |
| Tests | `cargo test -p <crate>`; golden data lives in `crates/<crate>/tests/golden/` |
| Benches | `crates/<crate>/benches/*.rs`, `harness = false`, criterion |
| Commits | Conventional Commits, one logical unit each |

### 1.1 Ownership map

| Crate | Owner agent | Depends on |
| --- | --- | --- |
| `mathtext` | lead | — |
| `geoproj` | lead | — |
| `plotforge` | Visualization agent | `mathtext`, `geoproj` |
| `plotforge-live` | Interactive agent | `plotforge`, `serde`, `serde_json` |
| `numforge` | Numerics agent | `nalgebra` |
| `statforge` | Statistics agent | `nalgebra`, `numforge` (p-values use `numforge::dist` survival functions) |
| `learnforge` | ML agent | `nalgebra`, `rand`, `rayon` |
| `benchcmp` | lead | all libraries (timing harness, not published) |

No agent edits another agent's crate directory, the workspace `Cargo.toml`, or
this file. Integration fixes are made by the lead in a dedicated commit.

---

## 2. `mathtext` — TeX-subset math layout (leaf, frozen API)

Pure text/layout crate: **no rendering backend, no dependencies**. It turns a
string containing `$...$` math into positioned text runs plus drawn rules, which
a backend (`plotforge::canvas`) maps to primitives.

```rust
pub enum FontFace { Serif, SansSerif, Mono }

pub struct LayoutOptions {
    pub font_size: f64,   // points, default 10.0
    pub face: FontFace,   // base face for prose, default Serif
    pub display: bool,    // display style: fractions at full size, default false
}

pub struct TextRun {
    pub x: f64,          // left edge, in points, relative to the layout origin
    pub baseline: f64,   // baseline offset from the layout top edge, points, +down
    pub text: String,
    pub face: FontFace,
    pub size: f64,
    pub italic: bool,
    pub bold: bool,
}

/// A stroked polyline: fraction bars, radical overbars, hats, arrows.
pub struct Stroke { pub points: Vec<(f64, f64)>, pub thickness: f64 }

pub struct PlacedText {
    pub runs: Vec<TextRun>,
    pub strokes: Vec<Stroke>,
    pub width: f64,
    pub ascent: f64,     // above the first baseline
    pub descent: f64,    // below the last baseline
}

pub struct MathError { /* Display + Error */ }

/// Layout a string that may contain inline `$...$` segments.
pub fn render_mixed(input: &str, opts: &LayoutOptions) -> Result<PlacedText, MathError>;
/// Same, but also returns non-fatal warnings (unknown commands, bad escapes).
pub fn render_mixed_diagnosed(input: &str, opts: &LayoutOptions)
    -> (PlacedText, Vec<MathWarning>);
/// Layout a pure math string (no `$` delimiters required).
pub fn render_math(input: &str, opts: &LayoutOptions) -> Result<PlacedText, MathError>;
/// Advance width in points of a plain (non-math) string.
pub fn text_width(text: &str, face: FontFace, size: f64, bold: bool) -> f64;
/// True if `input` contains at least one `$...$` segment.
pub fn has_math(input: &str) -> bool;
```

Contract details:

* Coordinates are **points** with the origin at the layout's left/top edge and
  `y` growing **downwards** (screen-style), matching the canvas.
* `Strokes` are already positioned in the same space (fraction bars, radical
  overbars, `\hat`/`\vec` accents), so a backend draws each as a polyline with
  round caps and the given thickness.
* Unknown commands degrade to literal text and set a non-fatal
  `MathError::UnknownCommand` **only** in `strict` parsing; default parsing is
  permissive and records the warning in `PlacedText`-adjacent diagnostics via
  `render_mixed_with_diagnostics`. Unknown commands never abort a render.
* Metrics come from the built-in Helvetica/Times width tables (see
  `mathtext::font`), accurate to ±3% for ASCII. Documented limitation.

---

## 3. `geoproj` — map projections (leaf, frozen API)

```rust
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LonLat { pub lon: f64, pub lat: f64 }   // degrees

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct XY { pub x: f64, pub y: f64 }            // projection units (radians unless noted)

pub trait Projection {
    fn name(&self) -> &'static str;
    /// Forward projection. `None` when the point is not representable.
    fn forward(&self, p: LonLat) -> Option<XY>;
    /// Inverse projection. `None` outside the projection's domain.
    fn inverse(&self, p: XY) -> Option<LonLat>;
    /// Whether the projection can represent the poles / whole globe.
    fn domain(&self) -> ProjectionDomain;
}

pub struct Equirectangular;   // plate carrée, x = lon, y = lat (radians)
pub struct Mercator;
pub struct AlbersEqualArea { pub std_parallel_1: f64, pub std_parallel_2: f64, pub central_meridian: f64, pub lat_origin: f64 }
pub struct LambertConformalConic { ...same fields... }
pub struct Robinson;
pub struct Orthographic { pub central_lon: f64, pub central_lat: f64 }
pub struct Stereographic { pub central_lon: f64, pub central_lat: f64 }
pub struct TransverseMercator { pub central_lon: f64, pub lat_origin: f64, pub scale: f64 }
pub enum ProjectionDomain { Globe, Hemisphere, Band { min_lat: f64, max_lat: f64 } }

/// Great-circle densification of a polyline so projected edges stay curved.
pub fn densify(points: &[LonLat], max_step_deg: f64) -> Vec<LonLat>;
/// Split a ring at the antimeridian; returns the pieces to draw.
pub fn clip_antimeridian(points: &[LonLat]) -> Vec<Vec<LonLat>>;
/// Points of constant latitude / longitude, sampling `n` segments.
pub fn parallel(lat: f64, n: usize) -> Vec<LonLat>;
pub fn meridian(lon: f64, n: usize) -> Vec<LonLat>;
/// Graticule at the given spacing.
pub fn graticule(lon_step: f64, lat_step: f64) -> Vec<Vec<LonLat>>;
```

Accuracy bar (tested): forward→inverse round-trip within `1e-9` degrees for all
projections except `Robinson` (`1e-6`, it is a table interpolation) and
`Orthographic` (only on the visible hemisphere). Reference values are taken from
PROJ/EPSG test points committed in `crates/geoproj/tests/golden/`.

---

## 4. `plotforge` — publication-quality vector figures

The scene/canvas split is mandatory:

```
Figure ──layout──> Scene { primitives } ──backend──> SVG | PDF
```

`Scene` is a flat, ordered list of primitives in **device space** (points, origin
top-left, y down):

```rust
pub enum Primitive {
    Path { points: Vec<PathOp>, style: StrokeStyle, fill: Option<Color> },
    Rect { x: f64, y: f64, w: f64, h: f64, fill: Option<Color>, stroke: Option<StrokeStyle> },
    // `angle` is radians clockwise around the anchor; added in the 0.1 build so
    // rotated y-axis labels do not require a second primitive type.
    Text { x: f64, y: f64, runs: Vec<mathtext::TextRun>, anchor: Anchor, angle: f64 },
    Group { clip: Option<Rect>, children: Vec<Primitive> },
}
```

`Scene` is the contract, not the primitive chosen for a mark. Since 0.2 an
opaque scatter layer is one `Path` with one closed subpath per marker, and a
legend key uses the same shape builder, so a square key is a `Path` where 0.1
emitted `Rect`. Both backends render the same geometry.

With the optional `serde` feature, `Scene` and every contained type implement
`serde::Serialize` and `serde::Deserialize`; field names and enum tags are
`snake_case`. Cached scenes use `ScenePayload { version, scene }`;
`ScenePayload::into_scene` rejects unknown versions, and unknown fields are
`serde` errors. The wire shape is additive and does not change this contract.
JSON parsers must round-trip `f64` exactly; callers enable
`serde_json/float_roundtrip`, as plotforge's tests do.

`plotforge::Figure` façade (used by `plotforge-live`, keep stable):

```rust
impl Figure {
    pub fn new(width_in: f64, height_in: f64) -> Figure;
    pub fn theme(self, theme: Theme) -> Figure;
    pub fn title(self, text: impl Into<String>) -> Figure;
    pub fn subtitle(self, text: impl Into<String>) -> Figure;
    pub fn subplots(self, rows: usize, cols: usize) -> Figure;
    pub fn axes(&mut self, index: usize) -> &mut Axes;
    // Owned, not borrowed: safe Rust cannot hand out a reference to a lazily
    // built scene. Backends take it by value.
    pub fn scene(&self) -> Scene;
    pub fn svg(&self) -> String;
    pub fn save_svg(&self, path: impl AsRef<Path>) -> io::Result<()>;
    pub fn save_pdf(&self, path: impl AsRef<Path>) -> io::Result<()>;
    pub fn pdf(&self) -> Vec<u8>;
}
impl Axes {
    pub fn line(&mut self, x: &[f64], y: &[f64]) -> &mut Layer;
    pub fn scatter(&mut self, x: &[f64], y: &[f64]) -> &mut Layer;
    pub fn bar(&mut self, labels: &[String], values: &[f64]) -> &mut Layer;
    pub fn hist(&mut self, values: &[f64], bins: usize) -> &mut Layer;
    pub fn set_xlabel(&mut self, s: impl Into<String>) -> &mut Axes;
    pub fn set_ylabel(&mut self, s: impl Into<String>) -> &mut Axes;
    pub fn set_title(&mut self, s: impl Into<String>) -> &mut Axes;
    pub fn set_xlim(&mut self, lo: f64, hi: f64) -> &mut Axes;
    pub fn set_ylim(&mut self, lo: f64, hi: f64) -> &mut Axes;
    pub fn set_xscale(&mut self, s: ScaleKind) -> &mut Axes;
    pub fn set_yscale(&mut self, s: ScaleKind) -> &mut Axes;
    pub fn legend(&mut self, on: bool) -> &mut Axes;
    pub fn grid(&mut self, on: bool) -> &mut Axes;
    pub fn x_grid(&mut self, on: bool) -> &mut Axes;
    pub fn y_grid(&mut self, on: bool) -> &mut Axes;
    pub fn set_xticks(&mut self, values: Vec<f64>) -> &mut Axes;
    pub fn set_yticks(&mut self, values: Vec<f64>) -> &mut Axes;
    pub fn set_xticklabels<S: AsRef<str>>(&mut self, labels: &[S]) -> &mut Axes;
    pub fn set_yticklabels<S: AsRef<str>>(&mut self, labels: &[S]) -> &mut Axes;
    pub fn annotate_offset(&mut self, x: f64, y: f64, dx: f64, dy: f64, text: impl Into<String>) -> &mut Layer;
}
```

Everything else in `plotforge` is additive: safe to extend, not to break.

---

## 5. `plotforge-live` — server-rendered interactive documents

```rust
pub struct Document { /* tables, plot specs, widgets, renderer */ }
impl Document {
    pub fn new(title: impl Into<String>) -> Document;
    pub fn add_table(&mut self, name: &str, table: Table) -> TableId;
    pub fn add_plot(&mut self, spec: PlotSpec);
    pub fn slider(&mut self, key: &str, min: f64, max: f64, value: f64);
    pub fn select(&mut self, key: &str, options: &[&str], value: &str);
    pub fn checkbox(&mut self, key: &str, value: bool);
    /// Rebuild the plot list whenever a widget changes. Called on every request
    /// that carries widget state; must be deterministic.
    pub fn on_change(&mut self, f: impl Fn(&WidgetState, &mut Document) -> Result<(), Error> + Send + Sync + 'static);
    pub fn to_html(&self) -> String;
    pub fn save_html(&self, path: impl AsRef<Path>) -> io::Result<()>;
    pub fn serve(&self, addr: &str) -> Result<ServerHandle, Error>; // non-blocking
}
pub struct ServerHandle { pub addr: SocketAddr }
impl ServerHandle { pub fn url(&self) -> String; pub fn shutdown(self); }
```

Protocol (must be implemented exactly; the JS client is part of the contract):

| Route | Method | Body / query | Response |
| --- | --- | --- | --- |
| `/` | GET | — | `text/html`, the full document shell |
| `/api/state` | GET | — | `application/json` `{"widgets":{...},"plots":[{"id":"p0","svg":"<svg…>","bounds":[xmin,xmax,ymin,ymax]}]}` |
| `/api/update` | POST | JSON `{"widgets":{"k":value}}` | same shape as `/api/state` |
| `/api/health` | GET | — | `{"status":"ok","version":"0.1.0"}` |

`/api/update` re-runs the `on_change` closure, re-renders every `PlotSpec` to SVG
through `plotforge`, and returns the new SVGs. `bounds` is the effective data
extent the SVG was drawn with; the client uses it so a second drag-zoom does not
compute from stale limits. Pan/zoom uses
`/api/update?xmin=&xmax=&ymin=&ymax=` merged into widget state under the reserved
keys `_xmin/_xmax/_ymin/_ymax`. Unknown non-reserved widget keys are **ignored**
(a newer client may send a widget an older server does not know); malformed
values for known keys are rejected with 400. No WebSockets, no async runtime: a
thread per connection, `Connection: close`, bounded request head (16 KiB) and
body (1 MiB), 64 concurrent connections, 5 s read/write timeouts.

---

## 6. `numforge` — SciPy-shaped numerics

```rust
pub mod special;   // erf, erfc, ln_gamma, gamma, digamma, ln_beta, betainc,
                   // betainc_q, gammainc_p, gammainc_q, bessel_j0/j1/jn, bessel_y0/y1,
                   // zeta, lambert_w0, lambert_wm1
pub mod quad;      // integrate(f, a, b, &QuadOptions) -> QuadResult
pub mod ode;       // solve_ivp(f, t_span, y0, &OdeOptions) -> OdeSolution
pub mod optimize;  // nelder_mead, bfgs, least_squares_lm, brentq, bisect, newton
pub mod interp;    // Interp1d, CubicSpline, Pchip
pub mod roots;     // brentq, bisect, newton (re-exported by optimize)
pub mod linalg;    // solve, lstsq, cholesky, Cholesky factor, qr, cond, inv
pub mod dist;      // Normal, StudentT, ChiSquared, FisherF, Gamma, Beta, Poisson, Binomial, Uniform
```

Shapes are "results are structs, options are `&Options` with `Default`", never
tuple returns. Accuracy bar: `1e-12` relative error against committed
SciPy-generated fixtures for `special` and `dist`, `1e-10` for `quad` on smooth
integrands, `1e-8` for ODE/optimization convergence. The `linalg::Cholesky`
factor, its solve and its triangular inverse are checked against `NumPy`
(`scripts/linalg_reference.py`, five matrices, `1e-13` relative or absolute
below 1, `1e-10` for a scaled Hilbert matrix).

---

## 7. `statforge` — statsmodels-shaped statistics

```rust
pub struct DataFrame { /* named f64 columns + categorical columns */ }
pub fn ols(df: &DataFrame, formula: &str) -> Result<Ols>;
pub fn wls(df: &DataFrame, formula: &str, weights: &[f64]) -> Result<Ols>;
pub fn glm(df: &DataFrame, formula: &str, family: Family) -> Result<Glm>;
pub struct Ols { /* params, se, t, p, r2, adj_r2, aic, bic, ... */ }
impl Ols {
    pub fn summary(&self) -> Summary;
    pub fn predict(&self, df: &DataFrame) -> Result<Vec<f64>>;
    pub fn robust_se(&self, kind: CovKind) -> Result<Vec<f64>>;   // HC0..HC3, Cluster(Vec<usize>)
    pub fn diagnostics(&self) -> Diagnostics;
}
```

Formula grammar (Wilkinson): `~`, `+`, `-`, `*`, `:`, `C(x[, coding])`, `poly(x, n)`,
`log(x)`, `sqrt(x)`, `x**2`, `1` (intercept), `0`/`-1` (no intercept).
Categorical coding is reduced rank; treatment (drop first level) is the default,
and `Sum`, `Helmert` and `Poly` select the other codings. Levels are sorted for
determinism, and the matrices and default column names match `patsy` 1.0 for
reduced-rank models. An explicit `Treatment` is normalized to the short `C(x)`
label; full-rank `0 + C(x)` coding is not supported.

---

## 8. `learnforge` — scikit-learn-shaped ML

```rust
pub trait Transformer { fn fit(&mut self, t: &Table) -> Result<()>; fn transform(&self, t: &Table) -> Result<Table>; }
pub trait Classifier  { fn fit(&mut self, x: &Table, y: &[usize]) -> Result<()>; fn predict(&self, x: &Table) -> Result<Vec<usize>>; fn predict_proba(&self, x: &Table) -> Result<Vec<Vec<f64>>>; }
pub trait Regressor   { fn fit(&mut self, x: &Table, y: &[f64]) -> Result<()>; fn predict(&self, x: &Table) -> Result<Vec<f64>>; }
pub struct Pipeline { /* Vec<Box<dyn Transformer>> + final estimator */ }
pub fn cross_val_score(...) -> Result<Vec<f64>>;
pub struct GridSearch { /* param grid, scorer */ }
```

`Table` is the shared data primitive: named `f64` columns plus a target vector;
`Table::from_csv_str` exists so examples need no CSV dependency.

---

## 9. Definition of done for every crate

1. `cargo fmt --all --check` clean.
2. `cargo clippy -p <crate> --all-targets -- -D warnings` clean.
3. `cargo test -p <crate>` green, including at least one property test and one
   golden/fixture test.
4. Public API documented; crate-level docs contain a runnable example
   (`cargo test --doc`).
5. `benches/` contains a criterion benchmark with a note in `docs/benchmarks.md`.
6. `docs/status/<agent>.md` updated with what landed, what did not, and why.
7. Honest limitations section in the crate docs — no overclaiming.
