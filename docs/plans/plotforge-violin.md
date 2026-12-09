# Plan — `plotforge`: violin marks

Status: done. Branch `feat/plotforge-violin`, based on `192c26e` (the axes split).

## Problem

`ROADMAP.md` (0.2) lists violin plots. Users coming from seaborn want a
distribution shape, not only the five-number box. The axes split was done first
so the mark does not land in a 1,840-line file.

## Scope

- `stats::gaussian_kde(values, points) -> Option<Kde>`: Scott's rule
  (`sigma * n^-1/5`, sample sd with `n - 1`), a linear grid from the data
  minimum to its maximum, `points` clamped to `2..=1024`. `None` for fewer than
  two finite values or zero spread.
- `LayerKind::Violin { groups }`, `Axes::violin(&[(label, samples)])`.
- Drawing in `axes/marks.rs`: one closed polygon per group, half width 0.4
  slots, scaled to that group's peak density, 30 % fill, plus a median tick at
  40 % of the half width.
- Bounds, categorical labels and legend keys treat a violin like a boxplot.
- One new SVG/PDF golden and a reference fixture.

Out of scope: violin `bw`/`cut`/`scale` parameters, per-group bandwidth,
density comparison across groups (widths are per-group normalized), and a
kernel other than Gaussian.

## Test oracle

`scripts/violin_reference.py` writes `tests/golden/violin_kde.json` from
`scipy.stats.gaussian_kde` 1.18.1: three sample sets (normal, gamma, bimodal),
25-point grid, samples and values committed. The Rust test recomputes the grid
and density and requires a relative error of at most `1e-12`. The fixture is
regenerated only on purpose and checked with `--check` before each merge.

Scene tests (independent of the fixture): one closed filled polygon per group,
centres one equal slot apart, no violin wider than its slot, a flat group draws
nothing, and labels reach the SVG.

## Acceptance criteria

1. `kde_matches_scipy` passes at `1e-12`; measured error is reported.
2. The new golden renders with no `NaN` and matches byte-for-byte.
3. `cargo fmt --check`, workspace clippy, rustdoc and the full workspace tests
   pass locally (the workflow is manual-only since #54).
4. Docs: ROADMAP item closed, status, design, README counts and progress line.

## Result

- SciPy agreement: max relative error below `1e-12` over 75 density values
  (the test asserts the bound; the exact maximum is printed only on failure).
- Golden: 10,323 B SVG / 10,986 B PDF, 14 paths.
- New tests: 8 in `tests/violin.rs` plus the violin golden test; workspace total
  610 tests, 0 failures.
