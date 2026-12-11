# Design: `mathtext` — TeX-subset math without a TeX installation

Owner: lead · Status: 0.1 built · Contract: `docs/api-contracts.md` §2

## Problem

Every Python plotting library that supports math in labels does it by shipping or
invoking a TeX engine (matplotlib's `mathtext` is a self-contained parser; its
`usetex=True` path shells out to LaTeX). In Rust the options were: embed a full
TeX engine (`typst` is 57k stars but is a document compiler, not a label
formatter), or accept plain text.

`mathtext` is the narrow tool: parse the subset that appears in figure labels,
lay it out with real font metrics, and hand a renderer positioned runs plus the
few strokes needed for bars, radicals and accents. **No LaTeX, no fonts, no
rendering backend, no dependencies.**

## API

```rust
use mathtext::{render_mixed, LayoutOptions, FontFace};

let laid = render_mixed("Area $\\frac{1}{2}\\pi r^2$", &LayoutOptions {
    font_size: 9.0,
    face: FontFace::Serif,
    display: false,
});
// laid.runs: positioned TextRun { x, baseline, text, face, size, italic, bold }
// laid.strokes: fraction bar + radical, already positioned
// laid.width / ascent / descent: for the caller's layout
```

Diagnostics never abort a render:

```rust
let (laid, warnings) = mathtext::render_mixed_diagnosed("$\\frac{a}$", &opts);
assert!(!warnings.is_empty());          // missing denominator
assert!(laid.width > 0.0);              // still drawable
assert!(mathtext::render_mixed_strict("$\\frac{a}$", &opts).is_err());
```

## Architecture

| Module | Responsibility |
| --- | --- |
| `symbols` | command table (Greek, operators, relations, arrows, delimiters, large ops), TeX atom classes, Adobe base-14 AFM widths, per-face ascent/descent |
| `parser` | recursive descent over chars: groups, `^`/`_` attachment, `\frac`, `\sqrt` (with an optional `[n]` index), `\left…\right` (body parsed up to the matching command), accents, `\text`, style commands, spacing; unknown commands degrade to literal text + warning |
| `layout` | box model in **baseline-relative, y-up** space: sequences with TeX-like inter-atom spacing, fractions, radicals, scaled delimiters, scripts (side, or above/below for limits in display style), accents; assembly converts to the public y-down space |
| public | `render_math`, `render_mixed`, `render_*_diagnosed`, `render_mixed_strict`, `text_width`, `has_math` |

The coordinate split is deliberate: box math is far easier with `y` up (a
superscript is `+0.42em`), while canvas backends want `y` down. The single
conversion point is `assemble`, and a unit test asserts that a superscript's
baseline is above its base — a sign error there silently renders every
superscript as a subscript.

## Why it is differentiated

1. **Reusable core, not a plotting side-feature.** Any renderer (SVG, PDF, egui,
   terminal) can consume `PlacedText`; `plotforge` is the first consumer.
2. **Warnings, not failures.** A typo in a figure label must not cost the figure;
   strict mode exists for local validation.
3. **Honest metrics.** Widths come from AFM tables (±3% ASCII), not a guessed
   average, so labels do not overlap.
4. **No dependencies at all** — trivially auditable, compiles to WASM.

## Non-goals for 0.1

Environments/matrices, colour,
font packages, OpenType shaping and kerning. Unknown constructs degrade visibly
rather than pretending to work.

## Python interop

Exposed indirectly: `plotforge.Figure` in the Python bindings accepts mathtext
strings in every label, so a Python user gets the layout engine without a second
API. A direct `mathtext.render()` binding is a 0.2 convenience.

## WASM and native

Pure `f64` arithmetic over `Vec`s, no I/O, no `std` features beyond `String` and
`Vec`. Compiles to `wasm32-unknown-unknown` unchanged.

## Benchmarks

`crates/mathtext/benches/layout.rs` (criterion): scripts, fraction, sqrt, display
sum, mixed label, and `text_width` over 32 characters. Layout is not a hot path
compared with path emission, so the target is simply "not the bottleneck":
a full display-style sum lays out in single-digit microseconds.

## Test plan (as built)

31 unit + 27 integration + 6 doc tests, including: fraction bar between numerator
and denominator; radical is a four-point polyline; scripts raise/lower; display
limits centred; accents add ink; `\text` upright; empty input zero-sized; font
size scales linearly; AFM width for "Hello" = 22.22 pt at 10 pt; strict mode
rejects every warning class; 512-case proptest that arbitrary input never panics
and never yields non-finite coordinates. The golden file
`tests/golden/basic.txt` records every construct's exact run positions.
