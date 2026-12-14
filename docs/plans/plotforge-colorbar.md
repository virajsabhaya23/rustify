# Plan — `plotforge`: colour bars for colour-mapped marks

Status: built and merged 2026-12-14 · #72 (`7daf724`); label follow-up merged
2026-12-14 · #74 (`ee7dee6`) · ROADMAP 0.2 `plotforge`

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
* `Layer::colorbar_label()` and `Axes::colorbar_label()` add one optional
  rotated label to the right of the tick labels. The string can include units,
  for example `"Temperature (K)"`. A bar with no label keeps the old strip
  exactly; an empty or whitespace-only label clears it. A label taller than the
  panel is omitted, and a label whose extra width would leave less than
  `MIN_PANEL` is dropped while the bar remains.
* Off by default. The thirteen existing SVG/PDF goldens stay byte-identical; the
  four-panel and single-panel labelled goldens pin the feature.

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

When a label is present, the plan measures its width, ascent and descent and
adds `6 pt` plus the text height to the reserved width. A label wider than the
panel height is dropped before any width is reserved, and a label that would
squeeze the panel below `MIN_PANEL` is also dropped; the bar keeps its
unlabelled geometry in both cases. The label is rotated counter-clockwise,
centered on the bar, and its baseline starts one ascent after the label gap, so
the glyph body clears the tick labels and stays inside the measured strip. A
missing label adds no width and draws nothing.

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

* The four-panel golden is 87,895 B SVG / 66,576 B PDF; it was rasterised with
  Quick Look and inspected. All four bars share their panel's top and bottom,
  the gradient is smooth, the tick labels are clear of the panel, and no tick
  label is clipped.
* The labelled golden is 16,444 B SVG / 13,916 B PDF and was rasterised and
  inspected: the rotated `Temperature (K)` label is clear of the tick labels,
  centered on the bar, and inside the figure.
* Automatic contour levels use the resolved first-to-last span for both the
  lines and the bar; the existing contour golden did not move.
* A `Temperature (K)` label was rasterised with Quick Look and inspected: it is
  rotated on the far right, clear of the tick labels, centered on the bar, and
  inside the figure. The bar with no label is unchanged.
* Regression coverage: opt-in behaviour and the right-strip geometry, the
  range and map copied from the source mark, the first-layer selection for
  `Axes::colorbar`, all four supported marks, the automatic contour level span,
  constant ranges, polar panels, the too-narrow skip, the tick reference,
  label placement, the long-label and narrow-panel fallbacks, clearing, and
  both backends.
* 712 workspace tests pass (716 with `--features serde`); fmt, clippy
  `-D warnings` and rustdoc `-D warnings` (default and all features) are clean.
* Existing goldens did not change.

## Not done

* No horizontal bar and no multiple bars on one axes. The label is one string;
  it is not wrapped or split into title and units, and a label taller than the
  panel is omitted.
* No bar for `GeoScatter`, even though it has a value range, or for 1D marks.
* No discrete contour boundaries, log colour norm, `mincnt` or per-layer colour
  map for hist2d/hexbin. A constant-valued layer has no bar.
* The strip has fixed geometry rather than matplotlib's `fraction`, `pad`,
  `aspect` and `labelpad` parameters; the tick values are
  matplotlib-compatible, not the box proportions or label padding.
