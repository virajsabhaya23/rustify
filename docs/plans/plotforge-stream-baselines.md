# Plan — `plotforge`: stream graph baselines

Status: built and merged 2026-12-16 · #78 (`652e98b`) · ROADMAP 0.2 `plotforge`

## Problem

`Axes::stream` and `stats::stream_bands` only implemented matplotlib's
`stackplot` `baseline="wiggle"`. `docs/status/visualization.md` recorded the
gap: `zero`, `sym` and `weighted_wiggle` were not available, so a caller could
not draw a plain stacked area, a ThemeRiver-style centred stack, or the classic
thickness-weighted streamgraph from the same API.

## Scope

* `stats::StreamBaseline::{Zero, Sym, Wiggle, WeightedWiggle}` with
  `Wiggle` as the default, matching the existing `Axes::stream` behaviour.
  `StreamBaseline` is re-exported from the crate root and prelude.
* `stats::stream_bands_with(series, baseline)` adds all four layouts.
  `stats::stream_bands(series)` remains the `Wiggle` wrapper, so existing
  callers and output do not change.
* `Axes::stream_with_baseline(x, series, baseline)` adds the same four rules to
  the figure API. `Axes::stream(x, series)` stays shorthand for `Wiggle`.
* `zero` starts at zero (plain stacked area), `sym` starts at minus half the
  total, `wiggle` uses matplotlib's squared-slope formula, and
  `weighted_wiggle` ports matplotlib's thickness-weighted cumulative centre,
  including its zero-or-negative-total guard.
* Series are truncated to the shortest length, one layer per series keeps the
  theme palette and legend keys separate, and non-finite samples stay safe.
  `WeightedWiggle` is cumulative, so a non-finite sample also affects later
  samples, as in matplotlib.
* A new four-panel golden pins the four baselines; the fifteen existing SVG/PDF
  goldens stay byte-identical.

## Design

`stream_bands_with` computes cumulative prefixes once per sample, derives the
first-line baseline from them, and writes each band from the prefix plus that
baseline:

* `Zero`: `0`.
* `Sym`: `-sum_i y_i / 2`.
* `Wiggle`: `-(1/m) * sum_i y_i * (m - 0.5 - i)`.
* `WeightedWiggle`: matplotlib's `stackplot` arithmetic — total per sample,
  `inv_total` zero when the total is not positive, per-layer `increase` along
  the samples, `below_size = total - stack + 0.5 * y`, `move_up` forced to
  `0.5` at the first sample, and a cumulative `center - 0.5 * total`.

Layer geometry and drawing need no changes: each band still carries `x`, `lo`
and `hi`. `Axes::stream` delegates to `stream_with_baseline` with
`StreamBaseline::Wiggle`.

## Reference

`scripts/stream_reference.py` writes `tests/golden/stream_graph.json` from
matplotlib 3.11.2's `Axes.stackplot` for nine datasets × four baselines (36
cases). Each dataset stores `x` and `values` once with four per-baseline result
sets, so the fixture does not repeat the input four times. The script records
every band edge and the polygon matplotlib drew; it also asserts zero baselines
start at zero, `sym` bands are centred, mixed signs and zero-thickness ends are
present, a cancelling dataset has exact zero totals, and a single series crosses
zero. The fixture is checked with `--check` before a merge.

`tests/stream.rs` recomputes the layout and compares all 1,092 band edges and
2,252 polygon vertices at `1e-12`. It also checks the `stream_bands` wrapper
against `stream_bands_with(..., Wiggle)`, the axes method against the stats
function for all four baselines, the unchanged default `stream`, empty and
mismatched inputs, and safe drawing with a non-finite gap.

## Results

* Matplotlib agreement: all 36 cases match; 1,092 band edges and 2,252 polygon
  vertices are within `1e-12`, including mixed signs, zero-thickness ends, zero
  totals and a single series crossing zero.
* New golden `stream_baselines`: four panels (zero, symmetric, wiggle, weighted
  wiggle), 20,270 B SVG / 20,311 B PDF; rasterised with Quick Look and
  inspected: the four layouts are distinct, labels are intact and no mark
  clips.
* Regression coverage: five stats unit tests for the baselines, hand-checked
  weighted-wiggle values, zero-total safety, non-finite propagation, empty and
  truncated inputs, and single-series non-positive totals; three integration
  tests for axes/stats agreement, empty/mismatched axes input and all-baseline
  gap rendering; the arbitrary-data proptest includes `WeightedWiggle`.
* 745 workspace tests pass (749 with `--features serde`); fmt, clippy
  `-D warnings`, rustdoc `-D warnings` (default and all features) and all 16
  reference scripts (`--check`) are clean. Existing goldens did not change.

## Not done

* No curve smoothing between samples and no `stackplot`-style API that returns
  all bands as a single layer; each series remains one layer.
* No per-band colour maps or a baseline selector on `ribbon`.
* `WeightedWiggle` follows matplotlib's handling of zero and negative totals;
  it does not invent a fallback for non-positive totals beyond matplotlib's guard.
* No automatic y ticks suppression for stream graphs; the caller hides them as
  in the existing stream example.
* The reference fixture uses finite data; non-finite propagation is covered by
  unit tests following matplotlib's formula, not by a fixture case.

## Audit notes

One audit ran before merge (SPEC 9, DESIGN 8, CORRECTNESS 8, QUALITY 8). Its
actionable findings were fixed without a second audit:

* Corrected the single-series wording in `stats::stream_bands_with` and the
  status doc: `Zero` sits above or below zero by sign, and `WeightedWiggle`
  centres a single series only while totals stay positive. Added a unit test for
  `[1, 0, 1]` (centres `[0.0, 0.5, 0.5]`) and a `single-crossing` reference
  dataset covering zero and negative totals.
* Added empty/truncated coverage for all four baselines and empty/mismatched
  rendering through `Axes::stream_with_baseline`.
* Folded the baseline calculation into one prefix-sum pass per sample, removing
  duplicate walks and allocations, and removed redundant clippy allows.
* Stored each reference dataset once in `stream_graph.json` with four
  per-baseline result sets, reducing duplication (317,034 -> 310,512 B).
* Stated the reference-fixture limit: it uses finite data; non-finite
  propagation is covered by unit tests matching matplotlib's formula.
