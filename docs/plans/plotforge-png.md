# Plan — `plotforge`: PNG export spike

Status: done, 2026-12-14. Branch `spike/plotforge-png`, based on `34eb21c`.

## Question

`ROADMAP.md` 0.2 lists PNG export: build our own deflate and bitmap font, or
document a `resvg` bridge? The rule is to decide with a spike and not ship
half-quality text.

## Method

A scratch crate (not committed) rendered one figure both ways at 96, 300 and
600 DPI:

* **Figure**: 5.2 × 3.3 in; a 40-point sine line, 40 markers, a dashed zero
  rule, a title with a superscript, `time $t$ (s)`, `amplitude
  $A\,\mathrm{sin}(\omega t)$`, a grid and a legend.
* **Own path**: a scanline rasteriser for rects, paths, cubic curves, strokes,
  dashes, clips and rotated text, supersampled 2×; an 8×8 monochrome bitmap font
  (`font8x8` 0.3.1); a PNG writer with adaptive per-row filters (None/Sub/Up/
  Average/Paeth) and a fixed-Huffman deflate with 32 KB LZ77. No compression
  crate.
* **Bridge**: `resvg` 0.51.0 with `usvg` 0.51.0 and `tiny-skia` 0.12.0,
  `default-features = false, features = ["text", "system-fonts"]`; system fonts
  through `FontdbResolver::system()`.
* **Text quality**: inspected the 96 and 300 DPI renders at native scale and
  compared the title crops.
* **Size**: file bytes. To separate the encoder from the rasteriser, the same
  resvg RGBA pixels were re-encoded with the own writer.
* **Dependencies**: `cargo tree`, clean release builds in separate target
  directories, and the size of the test binary.
* **Failure mode**: the bridge with an empty font database.
* **Determinism**: two runs, SHA-256 of every output.

## Results

| | Own | Bridge |
| --- | ---: | ---: |
| PNG at 96 DPI (499 × 317) | 13,124 B / 13.9 ms | 16,377 B / 80.3 ms first, 3.6 ms warm |
| PNG at 300 DPI (1560 × 990) | 66,894 B / 66.0 ms | 65,252 B / 19.7 ms |
| PNG at 600 DPI (3120 × 1980) | 213,764 B / 244.2 ms | 147,866 B / 66.7 ms |
| Extra crates | 1 (`font8x8`) | 62 |
| Clean release build | 1.24 s | 10.39 s |
| Test binary | 784,064 B | 4,135,648 B |

The baseline test program (no raster backend) built in 1.13 s and was 745,104 B,
so the bridge adds about 9.3 s and 3.4 MB. Timings are wall clock on one Apple
Silicon Mac. The first bridge render scans 790 system faces, so it is much
slower than later renders; the scan alone took 79 ms in a separate run, and the
96 DPI first render varied 64–80 ms across runs.

The resolved tree carries two `miniz_oxide` versions (0.8.9 through `png`,
0.9.1 through `flate2`), so `cargo tree --duplicates` reports them. Every crate
declares a licence that `deny.toml` allows, and `multiple-versions = "warn"`
makes the duplicate a warning, not a failure. Advisories were not checked; the
workspace gate must run before this becomes a feature.

On identical RGBA pixels from resvg, the own writer produced 98,374 B at 300
DPI with adaptive filters (82,788 B with no filtering; 85,513 B as RGB)
against `tiny-skia`'s 65,252 B. At 600 DPI it produced 283,419 B (253,239 B
with no filtering; 238,795 B as RGB) against 147,866 B. The gap is the encoder:
fixed Huffman and a simple LZ77 hash chain, against the `png` crate. The own full-pipeline PNG is smaller only at 96 DPI (13,124 vs 16,377 B),
where the blocky text and flat fills compress better; at 300 and 600 DPI it is
larger.

Text:

* The bridge text is smooth Times with correct italics, Greek and scripts. The
  300 DPI title and labels are clean.
* The 8×8 bitmap is readable at 96 DPI and visibly blocky at 300 DPI. It has no
  outlines: more pixels make bigger blocks, not smoother letters.
* 11 of 19 probed math symbols have no glyph: `∑ ∫ √ ≠ ≈ ∂ ∇ ∞ → ← ∏`. A label
  such as `$\sqrt{x}$`, `$\sum_i x_i$` or `$\partial L/\partial w$` would have
  holes.
* The layout measures Times/Helvetica advances. The prototype scaled each glyph
  into the measured advance to keep the text inside its box; that distorts
  widths. Using the bitmap's own advances moves text out of its measured box:
  the rotated y label touches the page edge.
* With an empty font database the bridge still draws the plot, but **all text
  disappears and no error is raised**: 0 dark pixels in the title band instead
  of 7,755.

Determinism: both paths produced identical bytes over two runs on this machine
with the same fonts. Cross-machine output is untested and depends on the
installed fonts.

## Decision

`plotforge` gains no raster backend.

* The own path fails the roadmap's text bar and cannot draw the full math
  label set.
* The bridge's text is good enough, but not as a crate feature: 62 crates, 3.4 MB,
  9.3 s, a hard system-font requirement, silent text loss without fonts, and
  output that is not byte-stable across machines. That conflicts with the
  crate's determinism and dependency budget.

The bridge is documented with a tested recipe in
[`docs/png-bridge.md`](../png-bridge.md). Users who need PNG add `resvg`
themselves, as the README already advised. The crate keeps two backends and its
byte-for-byte goldens. The roadmap item is closed as a decision.

If this is revisited, a feature needs either an outline font bundled with its
licence, or an explicit acceptance of font-dependent output. It must report the
missing-font case as an error, and test PNG structure and pixels, not bytes.

## Not done

* No geometry rasteriser is shipped. The prototype approximates line joins with
  circles and does not model every stroke corner case; the text result is the
  deciding evidence, not its geometry.
* No cross-machine determinism test; one machine only.
* No font-embedding recipe. `fontdb` can load a file, but it was not tested.
* The recipe is compiled and run only by the scratch crate. The repo gate does
  not compile it, because that would add `resvg` to the dev-dependency graph,
  so the snippet can rot if the API changes.
