# Plan — `plotforge`: legend solver

Status: in progress. Branch `feat/plotforge-legend`, based on `abd4102`.

## Problem

`ROADMAP.md` (0.2) lists a proper legend solver. Placement today samples at
most 400 points per line/scatter layer at four corners, ignores filled marks
entirely, and can choose a corner that still covers data when a clean spot
exists elsewhere. The legend height is also clipped to the panel, so a tall
legend draws its last rows outside its own background.

## Scope

- Measure the legend once: entries, line height, natural width and height, and
  the number of columns needed to fit the panel height. Split rows into columns
  when one column is too tall; keep the natural single-column size for polar
  panels, which reserve their own side column.
- Rasterize every drawn mark into a 2 pt ink grid. The geometry comes from the
  same `draw_layer` primitives the renderer paints, so all 17 marks count,
  including bars, bands, violins, heatmaps and annotations. Pieces shorter than
  one cell are covered by their bounding box; larger fills use a scanline.
- Build a summed-area table over the grid. Score a candidate legend rectangle
  with one lookup.
- Candidate order follows matplotlib 3.11.2's `loc="best"`: upper right, upper
  left, lower left, lower right, right, center left, center right, lower center,
  upper center, center. The first candidate with no ink wins.
- When every anchor touches ink, scan every grid position inside the panel and
  take the least-ink rectangle. Ties prefer the highest, then right-most
  position. The result never leaves the panel.
- If a long label caps the column count before the height fits, shrink the
  legend type in 10 % steps to 50 %; rows that still do not fit are not drawn.
- Explicit `LegendPos` corners are unchanged and exact. `LegendPos::Best` uses
  the solver. Polar legends keep their side column.

Out of scope: font fallback for a label wider than the panel, `bbox_to_anchor`
support, truncating the label text itself, and new public position names.

## Test oracle

`scripts/legend_reference.py` writes `tests/golden/legend_reference.json` with
matplotlib 3.11.2. Eight fixed line patterns leave one anchor region free, and
matplotlib's `loc="best"` chooses each of the eight distinct anchors (upper
left/right, lower left/right, center left/right, lower/upper center). The Rust
scene test builds the same data and asserts its legend lands at the same
anchor. A ninth case is a frame of data around an empty centre: every anchor
covers ink, the centre is clean, and matplotlib and the solver both choose the
centre. A tenth case adds a central cross, so the centre is covered too; the
solver's dense scan must find an empty quadrant that matplotlib's ten
candidates cannot use.

Unit tests cover the anchor order, the dense fallback, a filled band that a
line-only cost would miss, column wrapping for 24 entries, the two-stroke tie,
explicit corners, determinism, and a 100k-point legend build. One new SVG/PDF
golden (`legend_solver`) shows the empty-centre case.

## Acceptance criteria

1. The eight matplotlib cases select the same anchor; the frame case selects
   the centre like matplotlib; the cross case selects a rectangle with zero ink
   inside the panel and all ten candidates overlapped.
2. Existing goldens that move are listed and inspected; the new golden renders
   without `NaN` and matches byte-for-byte.
3. `cargo fmt --check`, workspace clippy, rustdoc, the full workspace tests and
   every reference `--check` script pass locally.
4. Docs: ROADMAP item closed, README test/golden counts, design, both status
   files and this plan.

## Result

- matplotlib agreement: the eight anchor cases choose the same anchor as
  matplotlib 3.11.2, the frame case chooses the centre in both, and the cross
  case finds a top-right quadrant with no point or segment inside the legend.
  matplotlib's choice for the cross is center right, so the dense scan is doing
  work its ten positions cannot.
- Every mark counts: a filled ribbon keeps the legend out of its half of the
  panel, and grouped bars never intersect a bar rectangle. A stream graph has
  no ink-free position, so the solver takes the least covered one.
- A 24-entry legend wraps into columns inside a 220 pt panel instead of
  clipping; explicit corners stay exact and `Best` is deterministic.
- Golden: 11,522 B SVG / 12,047 B PDF, viewed with Quick Look: the legend sits
  in the empty centre of a border frame. The line+scatter, grouped-bar, stream
  and log–log goldens moved to cleaner positions and were viewed; no text
  overlaps a label or an axis.
- Tests: 10 unit tests in `axes/legend.rs`, one `Scale` test, one new golden,
  and the deterministic render list; workspace total 678 passed, 0 failed. The new proptest seed found
  a latent non-finite leak from an overflowing stream band; `Scale::forward`
  now rejects non-finite input and output, with a unit test and the seed
  committed.

Audit: the fit claim was false when a long label capped the column count before
the height fit. Type now shrinks in 10 % steps to 50 % and only rows that still
overflow are dropped, with a 100-entry test. The audit's other fixes: one
margin constant, `Prepared` no longer derives `Clone`, the pocket test now
proves all ten candidate positions are inked and that the chosen box is not an
anchor, the reference wording says ten positions, and the fixture shrank from
99,852 to 42,405 B with the same anchors. The bar-slot formula in the test is
kept: it documents the renderer's geometry on purpose.
