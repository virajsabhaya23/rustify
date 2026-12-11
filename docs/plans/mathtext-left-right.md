# Plan — `mathtext`: `\left…\right` auto-sizing delimiters

Status: in progress. Branch `feat/mathtext-left-right`.

## Problem

`\left` and `\right` are unknown commands: they render as literal text with a
warning, so a bracketed fraction or a piecewise definition loses its
parentheses. This is the most-requested missing construct for equation labels.

## Scope

* `Node::Delim { left, right, body }`; the parser reads the delimiter after
  `\left`, parses the body up to the matching `\right` command, then reads the
  closing delimiter. Delimiters: `( ) [ ] |` `\{ \}` `< >`, `\langle`,
  `\rangle`, `\lvert`, `\rvert`, `\Vert`, and `.` for an invisible side.
* Layout scales the base glyph until its font box covers the body plus
  `0.15 em`, centred on the math axis (`0.25 em`). A one-line body keeps the
  text size (the 0.896 em font box already covers it); a fraction grows it;
  nested delimiters grow outward.
* A missing `\right` or a stray `\right` renders what it can and warns with the
  new `MathWarning::UnbalancedDelimiter`.
* Docs: the limitation is removed from `lib.rs`, the design doc and `ROADMAP`.

Out of scope: TeX's stacked extension pieces for delimiters taller than the
largest glyph, `\middle`, and colour.

## Oracle

matplotlib 3.11.2's mathtext engine. It uses pre-built delimiter variants with
different glyph designs, so widths, font sizes and absolute heights are not
comparable. The fixture (`scripts/mathtext_delim_reference.py`) records the
**glyph sequence** and the **normalized horizontal placement**:
`body_start / width` and `closing_start / width`. Both are compared within
0.12 (the same deferred glyph metrics differ by at most 0.09). Size rules are
checked against TeX's rule instead: the delimiter covers the body, a one-line
body does not grow, and nested delimiters grow outward.

## Files

`crates/mathtext/src/{parser,layout,lib}.rs`,
`crates/mathtext/tests/{delimiters.rs,golden/*}`,
`scripts/mathtext_delim_reference.py`, `docs/design/mathtext.md`, `ROADMAP.md`,
`docs/status/lead.md`, `docs/PROGRESS.md`.

## Acceptance criteria

1. `cargo test -p mathtext` green, including the ten delimiter tests.
2. `cargo fmt`, workspace clippy `-D warnings`, rustdoc `-D warnings` pass.
3. The golden diff shows the two new cases and no unrelated layout drift.
4. Strict mode reports a malformed `\left`/`\right` pair.
