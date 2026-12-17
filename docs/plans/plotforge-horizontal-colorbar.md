# Plan — `plotforge`: horizontal colour bars

Status: built and merged 2026-12-17 · #82 (`2448ac8`) · ROADMAP 0.2 `plotforge`

## Problem

Colour bars were vertical only. The colour-bar and colour-norm follow-ups
listed a horizontal bar as a documented limitation, and wide figures or short
panels often need a scale under the axes rather than a right-hand strip. A
horizontal bar also needs width-based tick fitting: labels spread along the
panel width can overlap even when the same value range fits a tall vertical bar.

## Scope

* `ColorbarOrientation::{Vertical, Horizontal}` (default `Vertical`) is exported
  at the crate root and in the prelude. `Layer::colorbar_orientation` and
  `Axes::colorbar_orientation` select the side and turn the bar on, matching the
  existing `colorbar_label` shortcut. Vertical output is unchanged.
* A horizontal bar is a fixed `9 pt` strip with a `6 pt` gap below the panel
  and its x-axis tick labels and x label. It shares the panel width and shrinks
  the panel height by its reserved strip.
* Linear ticks keep the existing `nice_ticks` generator; log ticks keep
  `log_ticks`. The target count is based on the bar width, budgeting
  `3.5 × tick size` points per label and clamping to `2…8`. Adjacent labels are
  kept at least `4 pt` apart: linear bars lower the target and regenerate ticks
  when labels do not fit; log bars increase an even decade stride. Narrow bars
  prune residual overlaps while preserving order.
* Tick labels sit below the bar with a consistent baseline. The optional label
  is centred below the tick labels on a horizontal baseline. A label wider than
  the bar is dropped; a label whose extra height would make the panel smaller
  than `MIN_PANEL` is also dropped while the bar remains. If the bar alone
  cannot fit, it is skipped and the panel keeps its full height.
* The same eligibility rules apply as for vertical bars: supported marks only,
  non-zero finite range, projected `GeoScatter`, no polar bar.

## Design

`axes/colorbar.rs` gains an orientation field in `Layer`, `Source` and the
resolved `Colorbar`. `Plan` measures either the right-hand width (vertical) or
the lower height (horizontal), and `plan()` returns the adjusted right edge and
panel bottom. For a horizontal bar the panel bottom moves up by the reserved
height while the existing axis decoration offset is kept; `Plan::build` places
the strip below those decorations at the cell bottom.

Horizontal linear ticks call a helper that tries the width-derived target down
to 2, measuring each candidate with `text_metrics` and checking adjacent label
boxes. Horizontal log ticks step through visible decades and increase the
uniform stride until labels fit. `Colorbar` stores the measured tick ascent so
the drawing pass uses the same baseline as the layout pass. `draw_horizontal`
paints 128 clipped bands left to right, the outline, downward ticks, centred
tick labels and the centred optional label; `draw_vertical` is unchanged.

## Reference

`scripts/colorbar_reference.py` adds 11 horizontal `Colorbar` cases on a
7.2 × 3.0 in matplotlib 3.11.2 figure (401.76 pt; enough width for the same
default tick counts as the vertical reference), 10 narrow cases on a
3.2 × 3.0 in figure (178.56 pt; `0…3` is omitted because matplotlib picks
1-unit ticks there while the 6-tick width budget picks 0.5-unit ticks), and 3
horizontal `LogNorm` cases (12 ticks). Each case records the bar length in
points, visible ticks, labels and normalized positions. The unit tests in
`axes/colorbar.rs` feed the recorded lengths to the linear and log helpers and
compare all 74 wide, 54 narrow and 12 log tick values and positions at `1e-12`.
Additional tests keep linear and log labels non-overlapping at widths from 80
to 300 pt and preserve uniform log spacing.

Axes tests cover panel-width sharing, the bar sitting below the x label, tick
order and clearances, label centring and reservation, too-wide and too-tight
label fallbacks, skipping a too-short panel, target-layer selection, and linear
and log scale mapping. A geometry test covers all five supported marks, and the
polar test covers both orientations. Integration tests render linear and log
horizontal bars in SVG and PDF; the scene round-trip, determinism and property
tests include the new figure.

## Results

* Matplotlib agreement: all 11 wide ranges (74 ticks), 10 narrow ranges (54
  ticks) and 3 horizontal log ranges (12 ticks), with normalized positions,
  match at `1e-12`.
* New golden `colorbar_horizontal`: a linear Magma heatmap and a log Plasma
  heatmap, both with horizontal labelled bars and a blank non-positive cell.
  It is 31,923 B SVG / 24,912 B PDF, rasterised once with Quick Look and
  inspected: both bars span their panels, sit below the x labels, the seven
  linear tick labels (`1.5`…`4.5`) and four log decade labels clear the bars and
  each other, and the centred labels clear the ticks. The seventeen existing
  goldens are unchanged.
* 773 workspace tests pass (777 with `--features serde`); fmt, clippy
  `-D warnings`, rustdoc `-D warnings` and all 16 reference scripts (`--check`)
  are clean.

## Not done

* No multiple bars per axes, discrete colour boundaries, log minor ticks,
  norm clipping, masked/under/over colours or `mincnt`/`C` reduction; those
  remain the shared colour-bar and colour-norm limits.
* The horizontal strip uses fixed geometry rather than matplotlib's `fraction`,
  `pad`, `aspect` and `labelpad` parameters, and tick labels use `fmt::tick` /
  `fmt::general` rather than matplotlib's power-of-ten math labels.
* No horizontal bar on a polar panel, and bars remain one per axes from the
  first flagged usable layer.
