# Plan — `plotforge`: draw minor log ticks

Status: in progress. Branch `fix/plotforge-minor-log-ticks`.

## Problem

`scale::log_ticks` returns `(major, minor)` and `Axes::prepare` computes both,
then throws the minor list away (`let _ = (x_minor, y_minor);`). The crate docs
and `docs/status/visualization.md` list "minor log ticks computed but not drawn"
as a known limitation. A log axis therefore has a tick only at each decade,
which misreads a range of one or two decades (for example `3…40` has a single
major tick at 10).

## Scope

* `Axes::prepare` keeps the minor positions, clipped to the panel exactly like
  the major positions.
* `Axes::draw_ticks` draws them on the bottom and left spines with
  `Theme::minor_tick_len` and the same stroke as the major ticks. No labels and
  no minor grid lines (that is matplotlib's default too).
* Explicit `xticks`/`yticks`, linear axes and geo axes keep an empty minor list.
* Documentation: remove the limitation from `ROADMAP.md`,
  `docs/status/visualization.md` and any crate-level note; state that minor ticks
  are drawn and that minor grid lines are not.

Out of scope: minor ticks for linear or categorical axes, minor grid lines, and
tick thinning when the panel is very narrow.

## Files

* `crates/plotforge/src/axes.rs` — carry and draw the minor positions.
* `crates/plotforge/src/lib.rs` — limitations section if it mentions this.
* `crates/plotforge/tests/log_ticks.rs` — new integration test.
* `crates/plotforge/tests/golden/log_ticks_reference.json` — reference data.
* `crates/plotforge/tests/golden/loglog.{svg,pdf}` — regenerated goldens (the
  figure now shows minor ticks).
* `scripts/logtick_reference.py` — generator for the reference data.
* `docs/status/visualization.md`, `ROADMAP.md`, `docs/PROGRESS.md`.

## Test oracle

matplotlib 3.11.2 is the independent witness. For each view interval the script
asks `LogLocator` (the locator a `set_xscale("log")` axis uses) for the major
and minor tick positions. The Rust test `log_ticks_match_matplotlib` compares
`scale::log_ticks` with the committed JSON for eight intervals: a padded decade
range, whole decades over six orders of magnitude, a partial decade, a
sub-micro range, an arbitrary non-round range and a tiny range with no decade
tick. Positions must agree to `1e-12` relative.

The drawn ticks are checked at the scene level: a log–log figure with explicit
limits must add exactly one short segment per minor position on each axis, with
the endpoints on the spine, and a linear figure must add none.

## Acceptance criteria

1. `cargo test -p plotforge` green, including the new test.
2. The log–log golden diff contains only the added minor tick segments (and the
   PDF counterpart); no other figure changes.
3. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -D
   warnings` and `RUSTDOCFLAGS=-D warnings cargo doc --workspace --no-deps` pass.
4. No claim of a behaviour that the tests do not check.
