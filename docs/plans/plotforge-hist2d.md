# Plan — `plotforge`: 2D histograms and hexbins

Status: done. Branch `feat/plotforge-hist2d`, based on `33d1958`.

## Problem

`ROADMAP.md` (0.2) lists 2D histogram/hexbin. `plotforge` has a 1D histogram
and a heatmap, but a heatmap needs a pre-binned grid; the two marks users reach
for to see joint density are `hist2d` and `hexbin`. The axes split is already
done, so the mark lands in `axes/marks.rs`.

## Scope

- `stats::histogram2d(x, y, bins_x, bins_y) -> Histogram2d` with
  `numpy.histogram2d` semantics: each axis spans the data minimum to its
  maximum, the last bin includes the maximum, a constant axis widens by `0.5`
  on each side, non-finite pairs are dropped, `bins == 0` selects
  Freedman–Diaconis, and counts are clamped to `1..=512` per axis.
- `stats::hexbin(x, y, gridsize) -> HexBin` with matplotlib's geometry: two
  interleaved grids (integer centres and half-offset centres), the nearer grid
  owns each point, ties-to-even rounding as `np.round`, `ny = floor(nx/√3)`,
  the x-only `1e-9` padding, the `_nonsingular` expansion for constant data,
  and every cell returned, including empty ones.
- `LayerKind::Hist2d` / `LayerKind::HexBin`, `Axes::hist2d` /
  `Axes::hexbin`, one rectangle per bin and one hexagon per cell, coloured by
  count through the theme map with no per-layer map or `mincnt`.
- Bounds and colour range from the binned result; legend keys are patches.
- One new SVG/PDF golden (2D histogram and hexbin side by side) and a reference
  fixture.

Out of scope: `mincnt`, `C` accumulation with a reduction function, log-scaled
hexbin input, marginal bars, log/log colour norms and per-layer colour maps.

## Test oracle

`scripts/hist2d_reference.py` writes `tests/golden/hist2d_hexbin.json` from
NumPy 2.5.5 and matplotlib 3.11.2: five histogram cases (three fixed bin grids,
one Freedman–Diaconis and one dense grid with no empty cell) and four hexbin
cases (gridsize 10, 16, 5 and 4; the last two are constant and dense). Edges are
compared at `1e-12`, counts exactly. The hexbin fixture stores every centre,
count, grid extent, hexagon polygon and colour range; 481 cells are checked.
The fixture is regenerated only on purpose and checked with `--check` before
each merge.

Scene tests (independent of the fixture): one filled rectangle per bin, one
filled polygon per hexagon cell, bounds contain the samples, the colour range is
the true `(min, max)` count, the theme map alone changes the bytes,
flat/empty/mismatched input stays safe, and the golden renders without `NaN`.
The arbitrary-data proptest now includes both marks.

## Acceptance criteria

1. `hist2d_matches_numpy` passes at `1e-12` on edges with exact counts;
   `hexbin_matches_matplotlib` passes at `1e-12` on 481 centres and their
   polygons with exact counts and matching colour ranges.
2. The new golden renders with no `NaN` and matches byte-for-byte.
3. `cargo fmt --check`, workspace clippy, rustdoc, the full workspace tests and
   both reference `--check` scripts pass locally (the workflow is manual-only
   since #54).
4. Docs: ROADMAP item closed, status, design, README counts and progress line.

## Result

- NumPy agreement: all five histograms match, including Freedman–Diaconis
  (10 × 12 bins) and a dense 4 × 4 grid; 216 cell counts are exact.
- matplotlib agreement: all four hexbins match; 481 centres and six-corner
  polygons within `1e-12`, counts exact, colour ranges equal, empty cells
  included. The dense case pins the non-zero count minimum.
- Golden: 44,384 B SVG / 36,472 B PDF, 48 rectangles and 163 hexagons. The SVG
  was rasterised once with Quick Look and inspected: both panels show the same
  hotspot, the hexagon tessellation is closed, and empty cells sit at the dark
  end of viridis, as matplotlib draws them.
- Tests: 8 in `tests/hist2d.rs` plus the density golden.
