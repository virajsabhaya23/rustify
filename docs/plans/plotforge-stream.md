# Plan — `plotforge`: stream graphs

Status: done. Branch `feat/plotforge-stream`, based on `a505c9b`.

## Problem

`ROADMAP.md` (0.2) lists stream graphs. `plotforge` can fill a single band with
`ribbon`, but a stream graph needs a shared baseline computed from every series,
so the bands stack without gaps and the whole stream is centred. matplotlib's
`stackplot(..., baseline="wiggle")` is the reference layout users know.

## Scope

- `stats::stream_bands(series) -> StreamBands` with matplotlib's `wiggle`
  baseline: for `m` series, `b = -(1/m) * sum_i y_i * (m - 0.5 - i)`, then a
  cumulative stack in layer order. Series are truncated to the shortest length.
  A non-finite sample makes every band non-finite there.
- `LayerKind::Stream { x, lo, hi }` and `Axes::stream(x, series)`; one layer per
  series, labelled, so the theme palette and legend treat each band separately.
- Drawing in `axes/marks.rs` uses matplotlib's `fill_between` polygon order
  (top-left, lower edge forward, upper edge back, close), with the fill opaque
  by default and `Layer::fill_alpha` as the override. Non-finite samples split
  a band into separate polygons.
- Bounds from each band's `lo`/`hi`; legend keys are patches.
- One new SVG/PDF golden (a four-channel stream graph) and a reference fixture.

Out of scope: `zero`, `sym` and weighted-wiggle baselines, curve smoothing
between samples, per-band colour maps, and a `stackplot`-style API that returns
several layers at once.

## Test oracle

`scripts/stream_reference.py` writes `tests/golden/stream_graph.json` from
matplotlib 3.11.2's `Axes.stackplot(..., baseline="wiggle")`: five cases (three,
four, two and one series, plus uneven x spacing), each with every band edge and
the filled polygon matplotlib actually drew. The Rust test recomputes the
layout from the values and compares at `1e-12`. It also checks that the bands
stack without a seam and span the series total at every sample.

Scene tests (independent of the fixture): one closed filled path per series,
the path closes on its first vertex, a NaN sample splits each band into two
polygons, a single series is centred on zero, labels reach the legend, empty
and mismatched input stays safe, and the theme changes the band colours. The
arbitrary-data proptest now includes the mark.

## Acceptance criteria

1. `bands_match_matplotlib` passes at `1e-12` on all band edges and polygons
   over 201 edges.
2. The new golden renders with no `NaN` and matches byte-for-byte; the SVG is
   inspected once.
3. `cargo fmt --check`, workspace clippy, rustdoc, the full workspace tests and
   the reference `--check` script pass locally (the workflow is manual-only
   since #54).
4. Docs: ROADMAP item closed, mark count, README test and golden counts,
   design, status and this plan.

## Result

- matplotlib agreement: all five cases match; 201 band edges and their
  polygons are within `1e-12`.
- Golden: 9,490 B SVG / 10,937 B PDF, four bands and four legend patches. The
  SVG was rasterised once with Quick Look and inspected: seamless bands, no
  gaps or overlaps, and no y ticks (a stream graph is centred on its baseline).
- Tests: 8 in `tests/stream.rs`, 4 unit tests in `stats`, and one doctest;
  workspace total 644 passed, 0 failed.
