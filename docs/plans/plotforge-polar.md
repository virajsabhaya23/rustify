# Plan — `plotforge`: polar axes

Status: done. Branch `feat/plotforge-polar`, based on `eb4d045`.

## Problem

`ROADMAP.md` (0.2) lists polar axes as the last mark item. A polar panel needs
its own layout: the data rectangle becomes a circle, `x` is an angle rather
than a position, theta ticks run around the rim in degrees, and the radial
labels sit inside the circle. Reusing the Cartesian panel would put a
rectangular grid over circular data and collide the labels.

## Scope

- `Axes::polar` (public flag) and `Axes::polar()`. `x` is the angle in radians,
  counter-clockwise from the right, wrapped modulo `2π`; `y` is the radius.
  The panel is always a full circle. The radial range is `0..=5 %` above the
  data maximum, or an explicit `set_ylim`; the low bound becomes the circle
  centre, so a positive low bound crops the radial scale rather than making a
  hole.
- Circular layout in a new `axes/polar.rs`: measure the widest theta label on
  each side, reserve a ring for it, then fit the largest circle. The title and
  axis labels sit outside the ring; `set_xlim` has no effect.
- Default theta ticks every 45° with whole-degree labels (`0°`…`315°`);
  explicit `set_xticks` values are radians and then labelled in whole degrees,
  so `1.0` is `57°` and a full turn stays `360°`. Radial ticks use the existing
  nice-tick algorithm, skip the centre, and are labelled with `y_format`.
- Only line, scatter and step set the radial scale and add legend rows; a
  skipped mark cannot change the scale or the legend.
- A grid of radial circles and theta spokes, a rim circle, and a legend in its
  own right-hand column so it cannot cover a theta label.
- Marks: `line`, `scatter` and `step`. Samples join with straight chords, which
  is what matplotlib's polar transform does; no interpolation is added. Other
  marks have no polar geometry and are skipped everywhere: drawing, the radial
  autoscale and the legend.
- One new SVG/PDF golden and a matplotlib reference fixture.

Out of scope: partial theta wedges, theta offset/direction controls, negative
radii, bar sectors/wind roses, filled polar bands, minor theta ticks, and
circular clipping (marks clip to the panel square). Samples outside the radial
range are omitted, not clipped at the rim.

## Test oracle

`scripts/polar_reference.py` writes `tests/golden/polar_reference.json` from
matplotlib 3.11.2. Five cases (a spiral with a zero radius, a five-lobed rose,
wrapped negative and beyond-a-turn angles, uneven spacing, and a positive
radial minimum) store every sample's device position normalized by the panel
centre and rim radius, in the scene's y-down axis. The Rust test finds the rim
circle and the marker or line vertices in the scene, normalizes the same way,
and compares at `1e-9`. The fixture also pins the default theta ticks, an
explicit theta set (`0°`, `29°`, `57°`, `360°`) and an explicit radial set.

Unit tests add the explicit theta labels and a labelled 100-unit bar beside a
line of maximum 2: the bar must not set the radial ticks or add a legend row.
Scene tests cover theta labels, the grid path (four circles and eight spokes),
the legend column, a line split by an out-of-range sample, skipped unsupported
marks, empty and NaN input, step vertices at 45°, determinism, and empty-safe
rendering. The arbitrary-data proptest gains a polar figure.

## Acceptance criteria

1. All 127 normalized points match matplotlib at `1e-9` for both scatter and
   line; the tick positions and labels match exactly.
2. The new golden renders with no `NaN`, matches byte-for-byte, and the SVG is
   inspected once.
3. `cargo fmt --check`, workspace clippy, rustdoc, the full workspace tests and
   every reference `--check` script pass locally (the workflow is manual-only
   since #54).
4. Docs: ROADMAP item closed, README test and golden counts, design, both
   status files and this plan.

## Result

- matplotlib agreement: all five cases match; 131 scatter points and 131 line
  vertices within `1e-9`, including negative and beyond-a-turn angles and a
  positive radial minimum. Default theta ticks are `0°, 45°, …, 315°`; the
  explicit theta labels are `0°, 29°, 57°, 360°` and the explicit radial labels
  are `1`…`5`.
- Golden: 13,721 B SVG / 14,271 B PDF. Both were rasterised once with Quick
  Look and inspected: the legend clears the `0°` label, the y label clears
  `180°`, and the radial labels sit inside the rim.
- Found and fixed a PDF encoder bug: a mixed run like `45°` switched to the
  Symbol font at the degree sign and dropped the digits. WinAnsi is now tried
  first, and a unit test pins `(45\260) Tj`. The other nine PDF goldens did not
  change.
- Audit: a labelled bar was still adding a legend row and setting the radial
  scale although it draws nothing. `LayerKind::supports_polar` is now the one
  predicate used by drawing, autoscale and the legend, with a unit and a scene
  test. The audit's clipping and label-format findings are covered by the
  explicit omission docs and the whole-degree formatter.
- Tests: 8 unit tests in `axes/polar.rs`, 9 in `tests/polar.rs`, one PDF
  encoder test, one doctest and the golden; workspace total 666 passed, 0
  failed.
