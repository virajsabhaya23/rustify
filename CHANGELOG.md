# Changelog

All notable changes to this project are documented here. The project follows
[Semantic Versioning](https://semver.org/) once the public API stabilises.

## [Unreleased]

### Added

- **`plotforge`**: `Theme::press()` editorial theme with an accessible
  palette, `Figure::subtitle()`, separate x/y grid switches (`x_grid`,
  `y_grid`) that gate both major and minor grid lines, custom tick labels
  (`set_xticklabels`, `set_yticklabels`), annotation offsets
  (`annotate_offset`) and annotation colour overrides.
- **Site showcase**: five real-data figures (Keeling Curve, GISTEMP temperature
  anomaly, Palmer Penguins bill shape, damped pendulum peaks, CO2 seasonal
  heatmap) rendered from committed CSV files by the `showcase` example, with
  PDFs and narrow-screen SVG variants. Data provenance, checksums,
  `scripts/extract_pendulum_peaks.py` and
  `docs/design/showcase-figures.md` record how they were chosen and built.
  Pull-request CI and the Pages workflow verify the committed figures with
  `--check`.
- **Site structure check**: `scripts/check_site.py` validates local links,
  fragments, unique IDs, section labels, heading order, image dimensions and
  alt text, responsive picture sources, stylesheets and all committed figure
  files. It runs in CI and before every Pages deploy.
- **Benchmark check**: `scripts/check_benchmarks.py` now also parses the site
  table and checks each row against `docs/benchmarks.md`.

### Changed

- **Project site**: `site/index.html` now presents the full workspace instead of
  only the figure showcase: a workspace map, nine tool cards grouped by layer,
  the plotforge figures as a dedicated showcase, a verification summary, the
  dependency shape and a responsive repository map. CSS loads as separate
  tokens, base and page layers with no `@import`; `site/README.md` documents the
  structure. Design notes for `numforge`, `statforge`, `geoproj` and
  `learnforge` now match the actual 0.1 Python bindings surface.

## [0.1.0] - 2026-12-17

First public source release. The workspace crates are not published to crates.io
and the Python bindings are not published to PyPI; use the repository source.

### Added

- **`plotforge`**: publication-oriented SVG and PDF figures with five themes,
  deterministic bytes, mathtext labels, line/scatter/bar/histogram/box/violin/
  stream/heatmap/contour/hexbin/geo/polar marks, minor ticks, legend placement,
  colour bars (vertical and horizontal), per-layer colour maps and log colour
  norms, and optional `serde` scene snapshots.
- **`mathtext`**: TeX-subset math layout with fractions, radicals and indices,
  accents, scripts, auto-sizing delimiters, and mixed prose/math labels without
  a LaTeX install.
- **`geoproj`**: eight spherical map projections with inverses, graticules,
  great-circle densification, and antimeridian clipping.
- **`plotforge-live`**: server-rendered interactive dashboards with tables,
  plots, widgets, standalone HTML export, and bounded HTTP handling without a
  JavaScript build step.
- **`numforge`**: special functions, quadrature, ODE solvers, optimization,
  interpolation, distributions, and linear algebra with reference fixtures.
- **`statforge`**: formula-based OLS/WLS/GLM, robust standard errors,
  diagnostics, ANOVA, contrasts, and time-series support.
- **`learnforge`** (experimental, outside the release set): transformers,
  estimators, pipelines, cross-validation, grid search, and metrics.
- **`bindings/python`**: PyO3 + maturin module exposing `Figure`,
  `erf`, `ln_gamma`, `normal_cdf`, and `ols_summary`.
- 773 tests (777 with `--features serde`), 18 committed SVG/PDF golden pairs,
  property tests, Python reference fixtures, and a reproducible benchmark
  harness.

### Known limitations

See the "What does not work (yet)" section of the README and each crate's
documentation. In brief: no built-in PNG/raster export, PDF uses base-14 fonts,
mathtext is a subset, colour norms are linear or log10, projections are
spherical rather than PROJ/EPSG-exact, dashboards are request/response, and
there are no stiff ODE solvers or sparse linear-algebra types.
