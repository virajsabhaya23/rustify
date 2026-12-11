# Plan — `plotforge`: split `axes.rs`

Status: in progress. Branch `refactor/plotforge-axes-modules`.

## Problem

`crates/plotforge/src/axes.rs` is 1,840 lines and absorbs every new mark and
layout tweak. Review flagged it twice. `ROADMAP.md` (0.3) requires the split
before adding more marks (violin, hexbin, polar).

## Scope

Pure code movement, no behaviour change:

| File | Contents | Lines |
| --- | --- | ---: |
| `axes.rs` | `Axes` façade, two-pass `prepare`, `draw` (grid/spines/group), geo graticule, tests | 933 |
| `axes/marks.rs` | `draw_layer`, `resolve_color`, `BarContext`, `edges`, `split_runs`, `step_points` | 527 |
| `axes/legend.rs` | `LegendPos`, entries, density-based placement, legend drawing | 223 |
| `axes/ticks.rs` | `TickFormat`, label formatting, text helpers, major and minor tick drawing | 207 |

The four files total 1,890 lines; the 50 over the original 1,840 are module
headers and re-exports. Public paths are unchanged: `axes.rs` re-exports
`LegendPos` and `TickFormat`,
so `plotforge::{LegendPos, TickFormat}` and `plotforge::axes::*` keep working.

Out of scope: renaming `Prepared`, changing the two-pass algorithm, or touching
`figure.rs`/`lib.rs` beyond the re-export.

## Verification

The split is proven by the absence of a diff in the output:

1. All six SVG and six PDF goldens stay byte-identical.
2. `cargo test -p plotforge` passes with the same 158 tests (109 unit, 4 + 1 +
   19 integration, 25 doc tests) as before the split.
3. `cargo fmt`, clippy `-D warnings`, rustdoc `-D warnings` clean.

No new test is added because the goldens are the oracle for a pure move; a new
test would only re-assert what they already pin.

## Acceptance criteria

1. `git diff` touches only `axes.rs` and the new `axes/` modules (plus docs).
2. Goldens unchanged (`git status` shows no golden files).
3. Public API unchanged; `plotforge-live` compiles without edits.
