# Plan — `plotforge`: linear minor ticks and minor grid lines

Status: built 2026-12-14 · ROADMAP 0.2 `plotforge` · PR #70

## Problem

Every bullet in the ROADMAP 0.2 `plotforge` list was already closed; this
closes the remaining documented limitation, not a queued bullet. The 2026-12-09
minor-log-tick item left two gaps, recorded in
`docs/status/visualization.md`: linear axes had no minor ticks, and no axis had
a minor grid. A publication figure that uses a fine grid could not draw one.
matplotlib's `AutoMinorLocator` is the reference users know.

## Scope

* `Axes::minor_ticks(true)` places minor ticks on a linear axis. The positions
  follow matplotlib's auto rule: 5 subdivisions when the major step is 1, 2.5, 5
  or 10 times a power of ten, and 4 otherwise.
* `Axes::minor_grid(true)` draws grid lines at the minor positions. On a linear
  axis it also enables the minor ticks, because the grid has no other positions
  to use. The lines use half the major grid width and 55 % alpha of
  `Theme::grid`.
* Log axes keep their default `2…9` minors; explicit ticks suppress minors on
  both scale families; geo and polar panels are unchanged. There are no minor
  tick labels.
* The defaults do not move: linear minors and the minor grid are off, so the
  eleven existing SVG/PDF goldens stay byte-identical.

## Design

`scale::minor_ticks(&Ticks, min, max)` anchors at the first major tick, steps by
`major.step / divisions`, rounds the view bounds to that step, drops positions
that coincide with a major, normalises `-0.0`, and returns only positions inside
the view. `Axes::prepare` fills `x_minor`/`y_minor` for linear, non-geo axes
without explicit ticks; the existing panel clip still applies.

The minor ticks reuse the batched path: one path per axis with one subpath per
tick. The minor grid is painted after the major grid and before the marks, so it
can never cover data. A theme without a grid colour draws neither grid.

## Reference

`scripts/minortick_reference.py` asks matplotlib 3.11.2's `AutoMinorLocator`
(with `FixedLocator` majors and `get_xticks(minor=True)`) for 11 cases: steps
0.1, 0.25, 0.5, 1, 2, 2.5, 5, 20 and 50; a negative range; a view that starts
and ends between majors; and majors that extend beyond the view.
`crates/plotforge/tests/minor_ticks.rs` compares every position within `1e-12`
(193 positions). Scene tests count 16 minors per axis for the `0…10`/`0…1`
figure and prove that the minor grid adds one line per minor x position.

## Results

* The new golden is 12,964 B SVG / 10,535 B PDF; it was rasterised with Quick
  Look and inspected: major grid at 2.5 (x) and 0.25 (y), minor grid at 0.5 and
  0.05, minor tick marks visible on both spines.
* Regression coverage: a four-bar categorical axis draws zero numeric x
  minors, a `1…1000` log axis draws its 24 minor-grid lines, and a sqrt axis
  draws none.
* 690 workspace tests pass (694 with `--features serde`); fmt, clippy
  `-D warnings`, rustdoc `-D warnings` (default and all features) are clean.
* Existing goldens did not change.

## Not done

* No custom subdivision count (`AutoMinorLocator(n)`); the 4/5 rule is fixed.
* No minor tick labels, and no minor grid on polar panels.
* A theme cannot set a separate minor-grid colour or width; it uses half the
  major width and 55 % alpha.
