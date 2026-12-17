# Plan — `plotforge`: GeoScatter colour maps, norms and colour bars

Status: built and merged 2026-12-17 · #80 (`7e894e5`) · ROADMAP 0.2 `plotforge`

## Problem

The colour-norm and colour-bar docs still listed geographic scatter as the
unfinished colour-mapped mark: `GeoScatter` kept the theme map and a linear
norm, and it could not draw a colour bar. It also had no public way to supply
the values its `LayerKind::GeoScatter { values }` field carried, so
`Axes::geo_scatter` only drew flat-colour points. A reader could not map a
quantity such as temperature or flux onto a map or read its scale.

## Scope

* `Axes::geo_scatter_values(points, values)` adds geographic points coloured by
  values. Values match points by index and the shorter length wins, like the
  other slice-based marks. `Axes::geo_scatter` stays the flat-colour mark, so
  existing golden output is unchanged.
* `Layer::cmap`, `Layer::color_norm` and `Layer::color_range` cover
  value-coloured `GeoScatter`. A linear norm uses the finite value minimum and
  maximum; `ColorNorm::Log` uses the positive range, omits non-positive values
  and non-finite values, matching the other colour-mapped marks and
  matplotlib's `LogNorm`. An unvalued `GeoScatter` ignores both settings.
* `Layer::colorbar` and `Axes::colorbar` support value-coloured `GeoScatter`
  on an axes with an active geographic projection and a usable non-zero colour
  range; unprojected, constant, all-non-finite and all-non-positive log layers
  draw no bar. The bar uses the layer's range, map and norm, and carries the
  same optional rotated label as the other supported marks. `Axes::colorbar`
  skips unvalued or otherwise unusable layers and selects a later usable one.
* A new two-panel golden pins linear and log geographic scatter with different
  maps and labels. The sixteen existing SVG and PDF goldens stay byte-identical.

## Design

`Axes::geo_scatter_values` stores the truncated point and value slices in the
existing `LayerKind::GeoScatter { points, values }` variant. `Layer::color_range`
adds `GeoScatter` to its supported kinds: the linear path uses `value_range`
(finite minimum and maximum), and the log path uses `positive_range` over the
values. `Layer::color_map` returns the layer override or theme map only when
the layer has at least one finite value.

Colour-bar eligibility is one axes-aware predicate,
`Layer::supports_colorbar(has_geo)`: a supported mark needs a finite colour
range with non-zero width, and a `GeoScatter` also needs an active geographic
projection. `Layer::colorbar_active(has_geo)`, `Axes::colorbar`,
`Axes::colorbar_label` and `colorbar::source` all use that predicate, so an
unvalued, unprojected, constant or all-non-positive log layer can neither draw
a zero-point bar nor claim the bar before a later usable layer.

In `axes/marks.rs`, unvalued `GeoScatter` still batches opaque markers into one
path. Value-coloured points project each point as before, then normalise its
value through `layer.color_norm` and sample `layer.color_map`; a value that
does not map (non-finite, or non-positive under a log norm) emits no marker.
The colour-bar module needs no geometry change: `colorbar::source` already
reads the layer's map, norm, range and label.

## Reference

`scripts/colornorm_reference.py` gains five `GEOSCATTER_CASES` built with
matplotlib 3.11.2's `Axes.scatter(c=values, cmap="magma", norm=LogNorm() or
Normalize())`: three log datasets (one mixed sign, one with zero, one
thousand-fold positive) and two linear datasets including an all-negative one.
It records each scatter's autoscaled `vmin`/`vmax` and the normalised coordinate
for every input (masked values as `null`), 23 values in total. The existing
`LogNorm` mapping, autoscale and colour-bar tick records remain in the same
fixture. The script `--check` guard runs before a merge.

`tests/colornorm.rs` compares each `GeoScatter` layer's `color_range()` and every
normalised value against the fixture within `1e-12`, and checks that the log
range produces consecutive decade ticks. Other integration tests check linear
fills with a custom map, log omission of non-positive and non-finite points,
length truncation, a custom map and log norm reaching the labelled colour bar,
bar gradient bands sampling the custom map, `Axes::colorbar()` skipping unvalued
and unusable layers (including an all-non-positive log layer before a valid
one), unprojected/constant/non-finite no-bar cases, an all-non-positive log
layer drawing nothing, and both backends. Unit tests check GeoScatter
range/map/eligibility and axes colour-bar selection across unusable layers; the
new API has a runnable doctest.

## Results

* Matplotlib agreement: all five `GeoScatter` cases (23 values) match the
  autoscaled range and mapped coordinate within `1e-12`; non-positive log
  values are masked.
* New golden `geoscatter_colors`: two Robinson panels, linear Magma with a
  `Temperature (°C)` bar and log Plasma with a `Flux (W)` bar. It is 132,185 B
  SVG / 124,589 B PDF, rasterised once with Quick Look and inspected: both
  colour ramps are distinct, points use the full range, the log bar shows
  decades `1`, `10`, `100`, and both rotated labels clear the ticks. All
  sixteen existing goldens are unchanged.
* Regression coverage: eight `GeoScatter` integration tests, two unit tests,
  one golden render test, serde round-trip and determinism coverage for the new
  golden, and arbitrary finite/non-finite GeoScatter values in the proptest
  (linear and log with a bar).
* 757 workspace tests pass (761 with `--features serde`); fmt, clippy
  `-D warnings`, rustdoc `-D warnings` (default and all features) and all 16
  reference scripts (`--check`) are clean. The reference fixture is 13,636 B.

## Not done

* No horizontal colour bar, multiple bars per axes, discrete/symlog/sqrt norms,
  norm clipping or separate masked/under/over colours; those remain the shared
  colour-bar and colour-norm limits.
* No per-point marker sizes, value labels, clustering/aggregation or a
  geographic raster/grid heatmap. Value-coloured points are drawn as one marker
  element per point because their colours differ; a legend key for the layer
  stays the flat series colour, so the colour bar is the scale key.
* No `GeoLine` colour scale or `GeoScatter` per-point alpha; a non-positive
  point under a log norm is omitted rather than given a patch colour.

## Audit notes

Pre-merge audit (single pass): spec 9/10, design 8/10, correctness 8/10,
quality 8/10. Findings fixed before merge:

* One axes-aware `Layer::supports_colorbar(has_geo)` predicate replaces the
  duplicated eligibility checks. It requires a finite, non-zero colour range
  and, for `GeoScatter`, an active geographic projection; `Axes::colorbar`,
  `Axes::colorbar_label`, `Layer::colorbar_active` and `colorbar::source` all
  use it. This prevents a zero-point bar on a Cartesian axes and stops an
  all-non-positive log layer from claiming the bar before a later usable layer.
* Added tests for unprojected, constant, all-non-finite and all-non-positive
  log layers, skipped-layer selection, and exact gradient band colours from the
  layer's custom map.
* Narrowed the colour-bar rule in code and docs, updated README line counts,
  and trimmed repeated test setup with helpers.
* Historical plans (`plotforge-colorbar.md`, `plotforge-colornorm.md`) keep
  their point-in-time "not done" notes; live docs and crate docs now state the
  feature.
