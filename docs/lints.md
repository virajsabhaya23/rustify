# Lint policy: what is allowed, and why

The workspace enables `clippy::all` and `clippy::pedantic` at `warn`, and CI
denies warnings. A clean run is therefore only meaningful if every exception is
listed and justified. This file is the index; each crate also carries the
rationale next to its `#![allow(...)]`.

Rule of thumb: a lint is allowed **for a class of code**, never to silence one
bad call site. If you need a new entry, add it here in the same PR.

## Numeric casts

`cast_precision_loss`, `cast_possible_truncation`, `cast_sign_loss` — allowed in
`numforge`, `statforge`, `learnforge`, `geoproj`, `mathtext`, `plotforge`,
`plotforge-live`.

Numeric kernels convert between `usize` counts and `f64` continuously, and
`f64::from(usize)` does not exist. The invariants are per crate: sample and row
counts are far below 2^53, coordinates are finite by construction, and indices
are bounded by the slice they index. The alternative — a checked conversion at
every inner-loop step — would dominate the hot paths this project exists to make
fast. Where a conversion is genuinely user-controlled, the façade validates
before converting.

`benchcmp` allows `cast_precision_loss` for the same reason, plus the fact that
nanosecond counts are comfortably inside f64's exact-integer range.

## Transcribed constants

`unreadable_literal`, `excessive_precision` — allowed in `numforge`.

QUADPACK, Dormand–Prince and DLMF coefficient tables are copied verbatim from
the published sources. Regrouping digits or rounding them would obscure the
provenance and make review harder, not easier.

## Long numeric routines

`too_many_lines` — allowed in `numforge` and `benchcmp`.

A quadrature rule or a 236-line benchmark script reads better in one piece than
split into helpers that share six locals. Splitting is a readability change, not
a correctness one, and the functions are covered by fixtures.

## Mathematics naming

`many_single_char_names`, `similar_names` — allowed in the numeric crates.

`(a, b, x, y, t, h)` and `x0/x1` are the names in the papers and in the API
documentation. Renaming them to satisfy a lint would make the code harder to
check against the source.

## Style and formatting

* `format_push_string` — the crates build SVG/PDF strings incrementally; `write!`
  is used where it matters (the benchmark CSV writer), `push_str(&format!(..))`
  where the surrounding code is clearer that way.
* `match_same_arms`, `manual_midpoint`, `manual_assert_eq`, `assert_is_empty` —
  arms are kept separate when they document distinct cases even if the bodies
  coincide.
* `struct_excessive_bools` — `LayoutOptions`/`OdeOptions` are option bags; a bit
  field would be worse.
* `write_with_newline` — byte-exact output is the contract; the newline belongs
  in the literal being compared.

## What is **not** allowed

`missing_errors_doc` used to be in the blanket list of four crates. It was
removed and the ten public fallible functions it flagged now carry `# Errors`
sections. Do not re-add it: a fallible public API without an error contract is a
documentation bug.

`unsafe_code` is `forbid` at the workspace level, with no exceptions. Tests do not
use `unsafe` either.
