# Lint policy: what is allowed, and why

The workspace enables `clippy::all` and `clippy::pedantic` at `warn`, and the
local gate denies warnings with `-D warnings`. A green run is only meaningful if every
exception is listed and justified. This file is the index.

Rule of thumb: a lint is allowed **for a class of code**, never to silence one
bad call site. If you need a new entry, add it here in the same PR.

## Current exceptions, per crate

These are the exact `#![allow(...)]` entries in each crate's root file. The list
is deliberately small; anything not here must be clean.

| Crate | Allowed lints |
| --- | --- |
| `mathtext` | `assert_is_empty`, `manual_assert_eq`, `match_same_arms`, `similar_names`, `single_match_else`, `struct_excessive_bools` |
| `geoproj` | `cast_possible_truncation`, `cast_precision_loss`, `cast_sign_loss`, `manual_midpoint` |
| `plotforge` | `cast_possible_truncation`, `cast_precision_loss`, `cast_sign_loss`, `many_single_char_names`, `too_many_arguments`, `write_with_newline` |
| `plotforge-live` | `cast_sign_loss` |
| `numforge` | `cast_lossless`, `cast_possible_truncation`, `cast_precision_loss`, `cast_sign_loss`, `float_cmp`, `manual_midpoint`, `many_single_char_names`, `similar_names`, `too_many_lines`, `unreadable_literal` |
| `statforge` | `cast_precision_loss`, `many_single_char_names` |
| `learnforge` | `cast_possible_truncation`, `cast_precision_loss`, `cast_sign_loss` |
| `benchcmp` | `cast_precision_loss` |

`geoproj`, `mathtext`, `plotforge` and `plotforge-live` keep no comments inside
their allow blocks; this file is the rationale for all of them.

## Numeric casts

`cast_precision_loss`, `cast_possible_truncation`, `cast_sign_loss` — numeric
kernels convert between `usize` counts and `f64` continuously, and
`f64::from(usize)` does not exist. The invariants are per crate: row, sample and
grid counts are far below 2^53; coordinates are finite by construction; indices
are bounded by the slice they index. A checked conversion at every inner-loop
step would dominate the hot paths this project exists to make fast. Where a
conversion is driven by user input, the façade validates before converting.

`cast_lossless` (numforge) — `i32 as f64` inside series recurrences, where the
integer's range is fixed by the loop bound and `f64::from` would need a type
annotation on each term. `benchcmp` allows `cast_precision_loss` for the same
reason plus the fact that nanosecond counts are far inside f64's exact range.

## Comparisons and constants

* `float_cmp` (numforge) — tests and algorithm termination compare against exact
  sentinels (`0.0`, `1.0`) or against values produced by the same expression.
* `unreadable_literal` (numforge) — QUADPACK, Dormand–Prince and DLMF
  coefficient tables are transcribed verbatim; regrouping digits would obscure
  provenance.
* `too_many_lines` (numforge, benchcmp) — a quadrature rule or a 236-line
  benchmark script reads better in one piece than split into helpers sharing six
  locals.

## Naming

`many_single_char_names`, `similar_names` — `(a, b, x, y, t, h)` and `x0/x1` are
the names in the papers, the formulas and the public API. Renaming them would
make the code harder to check against the source.

## Style

* `assert_is_empty`, `manual_assert_eq`, `match_same_arms`, `single_match_else`,
  `struct_excessive_bools` (mathtext) — arms are kept separate when they document
  distinct cases even if the bodies coincide; `LayoutOptions` is an option bag,
  not a bit field.
* `manual_midpoint` (geoproj, numforge) — the midpoint formula is written out
  where it documents a projection or a quadrature rule.
* `too_many_arguments` (plotforge) — the text primitive carries position, runs,
  anchor, angle and colour; a builder would obscure the call sites.
* `write_with_newline` (plotforge) — byte-exact output is the contract; the
  newline belongs in the literal being compared.

## What is explicitly **not** allowed

* `missing_errors_doc`. This used to be a blanket exception in five crates. It
  was removed, and the twelve public fallible functions it flagged now carry
  `# Errors` sections: seven in `plotforge-live`'s table, four in `numforge`'s
  special functions, one in `mathtext`. Do not re-add it.
* `missing_panics_doc` (numforge). Removed; the public fallible APIs return
  `Result` instead of panicking on bad input.
* `unsafe_code` is `forbid` at the workspace level, with no exceptions. Tests do
  not use `unsafe` either.

## Pruning record

The first pass copied a broad allow list into every crate. When the lists were
re-derived by stripping them and collecting what clippy actually emitted,
`plotforge`'s sixteen entries collapsed to six, `mathtext` lost all four cast
entries, and `numforge` dropped two dead documentation lints. Dead exceptions
are not harmless: they hide the lints that would otherwise catch a real bug.
