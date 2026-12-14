# Plan — `plotforge`: colour bars for colour-mapped marks

Status: built and merged 2026-12-14 · #72 (`7daf724`) · ROADMAP 0.2
`plotforge`

## Problem

Heatmaps, 2D histograms, hexbins and contour lines encode a value as colour,
but there was no key to that encoding. A reader could see that a cell was dark
without knowing whether dark meant a low count or a high field. matplotlib's
`fig.colorbar` is the reference users know: a vertical strip beside the panel,
mapped through the same norm and colour map as the mark.

## Scope

* `Layer::colorbar()` flags a heatmap, 2D-histogram, hexbin or contour layer.
  `Axes::colorbar()` is a convenience for the common single-layer axes; it
  flags the first supported layer. One bar is drawn per axes, from the first
  flagged layer; other marks ignore the flag.
* The bar is vertical, sits in a strip to the right of the panel, and shares the
  panel's top and bottom. It samples the layer's own colour map and value range:
  heatmap `vmin`/`vmax`, the observed count range for hist2d and hexbin, and the
  resolved contour level span (automatic levels are placed inside the z range
  first).
* Tick positions come from `scale::nice_ticks` with a target of up to eight
  ticks, reduced for short panels. The strip reserves the bar, its tick marks
  and the measured labels; the panel shrinks to make room. If the remaining
  panel would be smaller than `MIN_PANEL`, the bar is skipped and the panel
  keeps its full width. A range with no width also draws no bar.
* Off by default. The twelve existing SVG/PDF goldens stay byte-identical; the
  new four-panel golden pins the feature.

## Design

`axes/colorbar.rs` resolves a plan before `Axes::prepare` fixes the panel
width: it finds the first flagged supported layer, takes `Layer::color_range`
and `Layer::color_map` (`Heatmap`/`Contour` override or the theme map;
`Hist2d`/`HexBin` use the theme map). It generates the tick values and labels,
measures them with the same `text_width` helper as the axes, and subtracts
`9 pt` (bar) + `6 pt` (gap) + tick length + pad + label width from the panel's
right edge. After the panel exists, the plan becomes a `Colorbar` with a
`Scale` from `(low, high)` to `(panel.bottom, panel.y)`.

`draw_colorbar` paints 128 clipped rectangles sampled at band centres, then a
`0.4 pt` outline and right-hand ticks and labels. It runs after the panel, its
marks, spines, ticks and legend, and outside the panel clip. The band colours
and tick positions therefore use exactly the range the mark used. For an
automatic contour, `Layer::value_range` is the first-to-last resolved level,
not the z data range; the lines and the bar both normalise over that span.

## Reference

`scripts/colorbar_reference.py` builds a matplotlib 3.11.2 `imshow` panel and a
default vertical `Colorbar` for 11 ranges: `0…1`, `0…5`, `0…100`, `-1…1`,
`0…0.5`, `0…3`, `0…11`, `0…2`, `0…7`, `0…10` and `1…1000`. It records the
ticks inside the bar's view interval, their labels and their normalized
positions. `crates/plotforge/tests/colorbar.rs` compares
`nice_ticks(..., 8)` against the 74 visible positions at `1e-12`. The fixture is
checked with `--check` before a merge; the reference shares no arithmetic with
the tick generator.

The plotforge labels follow `fmt::tick`, so trailing zeros are trimmed where
matplotlib prints `0.50` or `1.00`. The tick values and normalized positions
are the contract; the proposed labels are recorded in the fixture for review.

## Results

* The new golden is 87,895 B SVG / 66,576 B PDF; it was rasterised with Quick
  Look and inspected. All four bars share their panel's top and bottom, the
  gradient is smooth, the tick labels are clear of the panel, and no label is
  clipped.
* Automatic contour levels use the resolved first-to-last span for both the
  lines and the bar; the existing contour golden did not move.
* Regression coverage: opt-in behaviour and the right-strip geometry, the
  range and map copied from the source mark, the first-layer selection for
  `Axes::colorbar`, all four supported marks, the automatic contour level span,
  constant ranges, polar panels, the too-narrow skip, the tick reference and
  both backends.
* 703 workspace tests pass (707 with `--features serde`); fmt, clippy
  `-D warnings` and rustdoc `-D warnings` (default and all features) are clean.
* Existing goldens did not change.

## Not done

* No horizontal bar, no title/units label, and no multiple bars on one axes.
* No bar for `GeoScatter`, even though it has a value range, or for 1D marks.
* No discrete contour boundaries, log colour norm, `mincnt` or per-layer colour
  map for hist2d/hexbin. A constant-valued layer has no bar.
* The strip has fixed geometry rather than matplotlib's `fraction`, `pad` and
  `aspect` parameters; the tick values are matplotlib-compatible, not the box
  proportions.
