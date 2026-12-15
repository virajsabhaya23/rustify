# Plan — `plotforge`: per-layer colour maps and log colour norm

Status: built and merged 2026-12-15 · #76 (`3020f2c`) · ROADMAP 0.2 `plotforge`

## Problem

Every colour-mapped mark normalized linearly over its value range and used the
theme colour map. Heatmaps, 2D histograms, hexbins and contours could not use a
different map or show counts and fields that span orders of magnitude. Every
bullet in the ROADMAP 0.2 `plotforge` list was already closed; this closes the
next documented limitation recorded in the colour-bar follow-up and
`docs/status/visualization.md`. matplotlib's `LogNorm` and `cmap=` are the
reference users know.

## Scope

* `ColorNorm { Linear, Log }`, default `Linear`. `ColorNorm::normalize`
  returns the clamped `0..1` coordinate; log returns `None` for non-positive
  values or limits.
* `Layer::cmap(ColorMap)` chooses the per-layer map; `Layer::color_norm` chooses
  the norm. Both apply to heatmap, hist2d, hexbin and contour layers; other
  marks ignore them, and `GeoScatter` keeps the theme map. The public
  `LayerKind::Heatmap { cmap }` and `LayerKind::Contour { cmap }` fields remain
  and are honoured (`Layer::cmap` wins over a kind override, which wins over the
  theme map), and public `Layer::color_range()` returns the effective painted
  range.
* `ColorNorm::Log` uses `log10`, omits non-positive values (heatmap cells,
  zero-count histogram/hexbin cells and non-positive contour levels draw
  nothing), and takes the positive data range: the smallest positive value is
  the low limit, matching matplotlib's `LogNorm` autoscale; positive explicit
  `vmin`/`vmax` overrides win when present.
* A colour bar attached to the layer uses the same map and norm; its gradient is
  sampled in the normalised coordinate and its scale is `ScaleKind::Log10` with
  major decade ticks labelled through `fmt::general`, thinned to the same
  height-based tick budget as linear bars when a range spans many decades.
  Linear bars, figures without the new calls, and all fourteen existing goldens
  are byte-identical. `fmt::general` and `fmt::scientific` now preserve finite
  magnitudes below `5e-13` instead of snapping them to zero, so very small log
  labels print as `1e-18` rather than `0`.

## Design

`ColorNorm::normalize` lives in `color.rs` with the enum. `Layer` carries
`cmap: Option<ColorMap>` and `color_norm: ColorNorm`; the existing per-kind
`cmap` fields on `Heatmap`/`Contour` stay in place as part of the additive API,
and `Layer::color_map` resolves layer override, then kind override, then theme.
The marks use public `Layer::color_range()` (the positive part under a log norm)
and `ColorNorm::normalize` for every fill; `count_color` returns `Option<Color>`
so a skipped cell emits no primitive. `axes/colorbar.rs` builds the tick list
from `scale::log_ticks` for a log norm, thins the visible decades with a uniform
stride to the linear bars' height budget (`clamp(3, 8)` ticks), and sets the bar
scale kind accordingly; the strip width, label fit policy and 128-band gradient
are unchanged.

## Reference

`scripts/colornorm_reference.py` builds matplotlib 3.11.2 `LogNorm` mappings for
four ranges (including non-positive, below-range, midpoint and above-range
values), `LogNorm().autoscale_None` limits for five grids with zeros and/or
negatives, and the default vertical `Colorbar` with `LogNorm` for twelve narrow
and eight wide positive ranges. It records the normalized colour coordinate
(masked values stay `null`, others clipped to `0..1`), the autoscaled limits,
and the visible major ticks and log normalized positions. `tests/colornorm.rs`
compares `ColorNorm::Log::normalize` for 31 values, public `Layer::color_range()`
for the five autoscale grids, and `scale::log_ticks` for 36 visible decade ticks
within `1e-12`; the eight wide-range bars check that plotforge thins to at most
the height budget and never shows more labels than matplotlib's short default
bar, with at least two decades between labels. `--check` guards the fixture
before a merge. The plotforge labels use `fmt::general`, so they read `0.01`,
`10`, `1000` where matplotlib prints `$10^{-2}$` math; tick values and positions
are the contract.

## Results

* Mapping: 31 values in four ranges match matplotlib; non-positive inputs map
  to `None`.
* Autoscale: five grids with zeros, negatives, interior positives or a constant
  positive value match matplotlib's positive `vmin`/`vmax`; all-non-positive
  grids return `None` (matplotlib yields `(0, 0)`), covered by unit tests.
* Colour bars: 12 narrow ranges, 36 visible decade ticks, match matplotlib's
  tick values and log positions; a sub-decade range (`2..8`) has no visible
  major ticks in both. Eight wide ranges (`1e-8..1e8` to `1e-18..1e18`) thin
  decades uniformly to the tick budget, at most 8 labels, at least two decades
  apart, and never more labels than matplotlib. Positive `vmin`/`vmax`
  overrides win under log, and non-positive overrides are ignored (unit test).
* Broad formatting regression: wide ranges exposed `fmt::general`/
  `fmt::scientific` snapping values below `5e-13` to `0`; both now preserve
  finite small values, with a unit test for `1e-18` and `1e-13`.
* `LayerKind::Heatmap`/`Contour` keep their public `cmap` fields, and
  `Layer::color_range()` is public with a doctest. New golden `colornorm`:
  two panels (log hist2d with Magma, log heatmap with Plasma, both with a
  labelled colour bar), 30,192 B SVG / 23,873 B PDF; rasterised with Quick Look
  and inspected: empty cells are blank, tick labels sit at decades, and labels
  clear the ticks.
* Integration tests cover all four marks with custom maps and log norm, blank
  non-positive cells, contour level filtering, and the colour bar using the
  layer's map and norm. Unit tests cover `ColorNorm::normalize`, positive range
  selection, positive overrides, kind/layer map precedence, and ignored
  non-colour marks.
* 734 workspace tests pass (738 with `--features serde`); fmt, clippy
  `-D warnings`, rustdoc `-D warnings` (default and all features) and all 16
  reference scripts (`--check`) are clean. Existing goldens did not change.

## Not done

* No symlog/sqrt/discrete colour norms, no norm clipping/under/over colours,
  and no separate masked-cell colour; log mode omits non-positive values.
* `GeoScatter` keeps the theme map and linear norm.
* Log colour bars draw major decade ticks only, not matplotlib's minor log
  ticks, and use `fmt::general` labels instead of power-of-ten math; wide
  ranges thin major decades with a uniform every-N-decade stride rather than
  showing every decade.
* No `mincnt`, `C` reduction, or per-layer map/norm on 1D marks.

## Audit notes

One audit ran before merge (SPEC 8, DESIGN 7, CORRECTNESS 7, QUALITY 8). Its
actionable findings were fixed without a second audit:

* Restored the public `cmap` fields on `LayerKind::Heatmap` and `Contour`
  (`None` from `Axes::heatmap`/`contour`), keeping the additive-only contract;
  `Layer::cmap` takes precedence over a kind override, with a unit test.
* Made `Layer::color_range()` public with a runnable example and checked it
  against the autoscale fixture through `Figure::axes`.
* Added height-based decade thinning to log colour bars and a wide-range
  reference plus integration and axes tests.
* Added five `LogNorm().autoscale_None` reference grids and positive-override
  unit tests.
* Fixed the latent `fmt::general`/`fmt::scientific` small-value collapse to
  zero that the wide-range labels exposed.
