# Plan — `mathtext`: `\sqrt[n]{…}` root indices

Status: in progress. Branch `feat/mathtext-sqrt-index`.

## Problem

`\sqrt[3]{x}` parses the `[3]` and throws it away: the parser skips to `]`,
emits `MathWarning::Unsupported("\\sqrt[n]{...}")`, and lays out a plain
radical. Strict mode rejects a construct that every TeX label uses.

## Scope

* `Node::Sqrt` carries `index: Option<Box<Node>>`; the optional argument is
  parsed as math (commands and nested groups allowed), not raw text.
* The index is laid out in scriptscript style (`0.49 em`, TeX's 0.7 × 0.7
  shrink), its baseline under the radical bar (`bar_y - 0.66 × index_size`).
  A one-digit index fits the radical's left bearing, so `\sqrt[3]{x}` keeps
  the width of `\sqrt{x}`; a wide index pushes the sign right.
* Remove the "unsupported" note from `lib.rs`, `docs/design/mathtext.md` and
  `ROADMAP.md`.
* Golden: add `\sqrt[3]{x}` and `\sqrt[n+1]{x}` to `basic.txt`.

Out of scope: `\left…\right` sizing, matrices and nested-radical optical
sizing (TeX's `\radical` with a variable-height sign).

## Oracle

matplotlib 3.11.2's mathtext engine (`MathTextParser`), which is an independent
TeX-subset implementation. `scripts/mathtext_sqrt_reference.py` records:

* the index size it uses: **4.9 pt on a 10 pt body** (0.49 em, scriptscript);
* the advance width of `\sqrt{x}`, `\sqrt[3]{x}`, `\sqrt[10]{x}` and
  `\sqrt[n+1]{x}` at 10 pt.

The Rust test compares the index size exactly (relative `1e-12`) and the width
**ratios** within 0.15. Ratios are required because matplotlib uses DejaVu and
this crate uses base-14 Times/Helvetica metrics; absolute widths differ for
reasons unrelated to the index. A one-digit index must keep the width unchanged,
which the fixture asserts (15 pt vs 15 pt).

## Files

`crates/mathtext/src/{parser,layout,lib}.rs`,
`crates/mathtext/tests/{sqrt_index.rs,golden/*}`,
`scripts/mathtext_sqrt_reference.py`, `docs/design/mathtext.md`, `ROADMAP.md`,
`docs/status/lead.md`, `docs/PROGRESS.md`.

## Acceptance criteria

1. `cargo test -p mathtext` green, including the five new tests.
2. `cargo fmt`, workspace clippy `-D warnings`, rustdoc `-D warnings` pass.
3. The golden diff shows the two new cases and no unrelated layout drift.
4. Strict mode still rejects constructs that really are unsupported.
