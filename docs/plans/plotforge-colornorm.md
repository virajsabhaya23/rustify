# Plan — `plotforge`: per-layer colour maps and log colour norm

Status: built 2026-12-15 · ROADMAP 0.2 `plotforge` · PR TBD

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
  marks ignore them, and `GeoScatter` keeps the theme map.
* `ColorNorm::Log` uses `log10`, omits non-positive values (heatmap cells,
  zero-count histogram/hexbin cells and non-positive contour levels draw
  nothing), and takes the positive data range: the smallest positive value is
  the low limit, matching matplotlib's `LogNorm` autoscale; positive explicit
  `vmin`/`vmax` overrides win when present.
* A colour bar attached to the layer uses the same map and norm; its gradient is
  sampled in the normalised coordinate and its scale is `ScaleKind::Log10` with
  decade ticks labelled through `fmt::general`. Linear bars, figures without
  the new calls, and all fourteen existing goldens are byte-identical.

## Design

`ColorNorm::normalize` lives in `color.rs` with the enum. `Layer` carries
`cmap: Option<ColorMap>` and `color_norm: ColorNorm`; the old per-kind `cmap`
fields on `Heatmap`/`Contour` were folded into the layer-level override. The
marks use `Layer::color_range()` (the positive part under a log norm) and
`ColorNorm::normalize` for every fill; `count_color` returns `Option<Color>` so
a skipped cell emits no primitive. `axes/colorbar.rs` builds the tick list from
`scale::log_ticks` for a log norm and sets the bar scale kind accordingly; the
strip width, label fit policy and 128-band gradient are unchanged.

## Reference

`scripts/colornorm_reference.py` builds matplotlib 3.11.2 `LogNorm` mappings for
four ranges (including non-positive, below-range, midpoint and above-range
values) and twelve positive ranges on the default vertical `Colorbar` with
`LogNorm`. It records the normalized colour coordinate (masked values stay
`null`, others clipped to `0..1`) and the visible major ticks and log
normalized positions. `tests/colornorm.rs` compares `ColorNorm::Log::normalize`
for 31 values and `scale::log_ticks` for 36 visible decade ticks within
`1e-12`; `--check` guards the fixture before a merge. The plotforge labels use
`fmt::general`, so they read `0.01`, `10`, `1000` where matplotlib prints
`$10^{-2}$` math; tick values and positions are the contract.

## Results

* Mapping: 31 values in four ranges match matplotlib; non-positive inputs map
  to `None`.
* Colour bars: 12 ranges, 36 visible decade ticks, match matplotlib's tick
  values and log positions; a sub-decade range (`2..8`) has no visible major
  ticks in both.
* New golden `colornorm`: two panels (log hist2d with Magma, log heatmap with
  Plasma, both with a labelled colour bar), 30,192 B SVG / 23,873 B PDF;
  rasterised with Quick Look and inspected: empty cells are blank, tick labels
  sit at decades, and labels clear the ticks.
* Integration tests cover all four marks with custom maps and log norm, blank
  non-positive cells, contour level filtering, and the colour bar using the
  layer's map and norm. Unit tests cover `ColorNorm::normalize`, positive range
  selection, and ignored non-colour marks.
* 728 workspace tests pass (732 with `--features serde`); fmt, clippy
  `-D warnings`, rustdoc `-D warnings` (default and all features) and the
  reference check are clean. Existing goldens did not change.

## Not done

* No symlog/sqrt/discrete colour norms, no norm clipping/under/over colours,
  and no separate masked-cell colour; log mode omits non-positive values.
* `GeoScatter` keeps the theme map and linear norm.
* Log colour bars draw major decade ticks only, not matplotlib's minor log
  ticks, and use `fmt::general` labels instead of power-of-ten math.
* No `mincnt`, `C` reduction, or per-layer map/norm on 1D marks.
