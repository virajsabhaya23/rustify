# Status — Visualization agent (`plotforge`)

Updated 2026-12-17.

## Landed

`crates/plotforge`: color (OKLab interpolation, Okabe-Ito,
viridis/magma/inferno/plasma), scales (linear/log/symlog/sqrt/reverse/
categorical), extended-Wilkinson ticks, `fmt` (fixed/scientific/SI/percent),
stats (1D, 2D and hexagonal binning, quartiles, marching squares, Gaussian
KDE), 17 marks, colour bars, per-layer colour maps and norms, two-pass axes
layout with measured labels, a legend solver over a 2 pt ink grid, 5 themes,
SVG and PDF backends, faceting, geo axes via `geoproj`, and an optional
`serde` scene representation.

2026-12-07: `fmt::push_num` formats a coordinate with exact integer arithmetic
on the mantissa instead of `format!`, and the SVG writer streams path data and
attributes into the document buffer. Byte-identical output (six goldens, differential proptests over random bit
patterns, a dense coordinate range, exact ties and the large-magnitude branch);
100k-line SVG 15.81 → 2.33 ms, 50k scatter 108 → 14.0 ms.

2026-12-09: the PDF writer is pinned the same way. Six committed `.pdf`
goldens sit beside the SVGs and are compared byte-for-byte, so a change to
path emission, text matrices or the xref table is a reviewable diff.

2026-12-09: opaque scatter and geo-scatter layers write one path with a subpath
per marker. A 10k-point figure drops from 10,008 `<path>` elements and
2,398,269 B to 9 elements and 2,128,296 B (−11.3%); its PDF drops 12.7%.
Translucent layers stay one element per marker so overlapping points keep their
blend. The shape builder lives in `marker.rs`.

2026-12-09: `axes.rs` is split along its responsibilities. The 1,840-line file
became `axes.rs` (933 lines: the `Axes` façade, two-pass layout, grid, spines)
plus `axes/marks.rs` (527: mark geometry and its helpers), `axes/legend.rs`
(223: measurement, placement and drawing) and `axes/ticks.rs` (207: labels,
major and minor ticks). The 50 extra lines are module headers and
re-exports. Only imports and `pub(super)` visibility changed; all twelve goldens
are byte-identical and the tests are untouched.

2026-12-09: minor log ticks are drawn. `Axes::prepare` used to compute the `2…9`
positions and discard them, leaving a `3…40` axis with one tick at 10. Both
spines now draw them at `Theme::minor_tick_len`, one path per axis with a
subpath per tick. Eight view intervals match matplotlib 3.11.2's own axis to
`1e-12`; the log–log golden gains two batched paths for 72 ticks and goes
5,758 → 8,682 B SVG, 6,105 → 8,833 B PDF. At that point explicit ticks, linear
axes and geo axes still got no minors, and there were no minor grid lines; the
2026-12-14 item below closes the linear and grid part.

## Violin marks

`Axes::violin` draws one Gaussian kernel-density estimate per `(label,
samples)` group on a 64-point grid, scaled to that violin's own peak, with a
median tick at 40 % of the half width. The bandwidth is Scott's rule
(`sigma * n^-1/5`, `sigma` the sample standard deviation with `n - 1`). The
values match `scipy.stats.gaussian_kde` 1.18.1 at `1e-12` over three sample
sets (75 density values; `scripts/violin_reference.py`, run with `--check`
before a merge). Groups with fewer than two finite values or no spread draw
nothing, and a group label comes from the usual categorical-label path. The new
golden is 10,323 B SVG / 10,986 B PDF with 14 paths; a scene test asserts three
closed filled polygons for three groups and one for a mixed valid/flat input.

## 2D histograms and hexbins

`Axes::hist2d(x, y, bins_x, bins_y)` uses `numpy.histogram2d` semantics: each
axis spans the data minimum to its maximum, the last bin includes the maximum,
a constant axis widens by `0.5` on each side, non-finite pairs are dropped, and
`0` selects Freedman–Diaconis. `Axes::hexbin(x, y, gridsize)` reproduces
matplotlib's two interleaved hexagon grids, with `ny = floor(nx/√3)`, ties-to-
even point assignment, the x-only `1e-9` padding and every cell kept, empty
ones included. Counts match NumPy 2.5.5 exactly and edges within `1e-12` over
five histograms (216 cells, including one 10 × 12 Freedman–Diaconis grid). The
481 hexagon centres, counts, extents, polygons and colour ranges match
matplotlib 3.11.2 within `1e-12` (`scripts/hist2d_reference.py`). Colours are
normalized over the true count range, so a fully occupied grid is not forced to
zero. The new golden is 44,384 B SVG / 36,472 B PDF with 48 rectangles and 163
hexagons; it was rasterised once with Quick Look and inspected.

## Stream graphs and baselines

`Axes::stream(x, series)` fills one band per `(label, values)` series with
matplotlib's `stackplot` `baseline="wiggle"`; it is shorthand for
`Axes::stream_with_baseline(..., StreamBaseline::Wiggle)`.
`Axes::stream_with_baseline` and `stats::stream_bands_with` also select `Zero`
(a plain stacked area), `Sym` (centred on zero) and `WeightedWiggle` (the
classic streamgraph weighting). `StreamBaseline` is re-exported at the crate
root. With `m` series the wiggle baseline at a sample is
`-(1/m) * sum_i y_i * (m - 0.5 - i)`; each series is then filled between its
cumulative lower and upper edge. With one series, `Zero` starts at zero, `Sym`
and `Wiggle` centre it on zero, and `WeightedWiggle` centres it while sample
totals stay positive; zero or negative totals follow matplotlib's fallback.
Each series is its own layer, so the theme palette and the legend treat them
separately.

Band edges and the filled polygons match matplotlib 3.11.2 at `1e-12` over 36
cases (nine datasets × four baselines, 1,092 band edges and 2,252 polygon
vertices; `scripts/stream_reference.py`, run with `--check` before a merge),
including mixed signs, zero-thickness ends, zero totals and a single series
crossing zero. `Zero`, `Sym` and
`Wiggle` leave a non-finite sample as a gap at that sample; `WeightedWiggle`
is cumulative, so a non-finite sample also affects later samples, matching
matplotlib. The original stream golden is 9,490 B SVG / 10,937 B PDF with four
seamless bands; the new four-panel baseline golden is 20,270 B SVG / 20,311 B
PDF, rasterised once with Quick Look and inspected: the four panels show the
distinct baselines.

## Polar axes

`Axes::polar()` turns a panel into a full circle: `x` is the angle in radians,
counter-clockwise from the right and wrapped modulo a turn, and `y` is the
radius from zero (or a positive low `set_ylim`) to the high bound, or 5 % above
the data maximum. Line, scatter and step marks are projected; other marks have
no polar geometry and are skipped. Samples join with straight chords, as
matplotlib's polar transform does. Theta ticks are degrees every 45° by
default, radial ticks come from the same nice-tick algorithm, and the grid is a
stroked path of circles and spokes. Theta labels get a measured ring on each
side, and the legend moves to its own right-hand column so it cannot cover a
label.

Geometry matches matplotlib 3.11.2's polar `transData` at `1e-9` over five
cases and 131 normalized points, including negative and beyond-a-turn angles
and a positive radial minimum (`scripts/polar_reference.py`, run with `--check`
before a merge). The default theta tick positions and labels, an explicit theta
set (`0°`, `29°`, `57°`, `360°`) and an explicit radial set match matplotlib.
Only line, scatter and step layers set the radial scale or add a legend row;
a labelled bar with a value of 100 is skipped in both. The new golden is
13,721 B SVG / 14,271 B PDF and was rasterised once with Quick Look and
inspected: labels clear of the legend and y label.

## Legend solver

`LegendPos::Best` no longer samples four corners. The solver takes the same
device-space primitives `draw_layer` builds, paints every mark into a 2 pt ink
grid (small pieces by their bounding box, large fills by scanline), and builds a
summed-area table. One candidate rectangle then costs one lookup. It tries the
ten positions matplotlib 3.11.2's `loc="best"` tries, in the same order, and
takes the first with no ink. If every position covers a mark, it scans every fit
position in the panel and takes the least-ink rectangle, preferring the highest
and then the right-most one. On Cartesian panels a tall legend wraps into
columns; if a long label caps the column count before the height fits, the
legend type shrinks in 10 % steps to 50 %, and rows that still do not fit are
not drawn.

The reference (`scripts/legend_reference.py`, run with `--check` before a merge)
fixes eight line patterns that leave one anchor free; matplotlib and the solver
choose the same anchor for each. A frame of data around an empty centre chooses
the centre in both. A central cross blocks all ten matplotlib positions, and
the dense scan finds an empty quadrant that matplotlib cannot use. The new
golden is 11,522 B SVG / 12,047 B PDF; the line+scatter, grouped-bar, stream and
log–log goldens moved to their new positions. A labelled 100k-point line stays
bounded, and a 24-entry legend in a short panel wraps without leaving the panel.

## Scene serialization

The optional `serde` feature derives `Serialize`/`Deserialize` for `Scene`,
`Primitive`, `PathOp`, `Rect`, `Dash`, `StrokeStyle`, `Color` and `Anchor`, and
enables `mathtext/serde` for `TextRun` and `FontFace`. Enum tags and field names
are `snake_case`; unknown fields are errors. A cached scene sits in a versioned
`ScenePayload` (`version: 1`), and `ScenePayload::into_scene` rejects a version
this build does not know.

A Python-built fixture (`scripts/scene_reference.py`, 3,498 B) uses a dashed
cubic path, a translucent rect, two mixed text runs and a clipped group with two
children; the Rust test deserializes it, checks the typed values and serializes
it back to an equal JSON value. All eighteen golden figures also survive
`ScenePayload → JSON → ScenePayload → Scene`: the scene stays `PartialEq` and
both backends produce byte-identical SVG and PDF. That test covers every
primitive in the golden scenes.

The first run failed by one least-significant bit in a path coordinate because
`serde_json` does not preserve every `f64` by default. Plotforge's tests enable
`serde_json/float_roundtrip`; without it, a cached scene can move by 1 ULP and
the byte goldens fail. Callers that parse scene JSON need the same feature. The
`serde` feature is off by default, so the normal build gains no dependency. 773
tests pass by default and 777 with `--features serde`.

## Minor ticks and grid

`Axes::minor_ticks(true)` places minor ticks on a linear axis. The positions
follow matplotlib 3.11.2's `AutoMinorLocator`: 5 subdivisions when the major
step is 1, 2.5, 5 or 10 times a power of ten, and 4 otherwise. The helper is
`scale::minor_ticks`; it anchors at the first major, excludes positions that
coincide with a major, and returns only positions inside the view. Log axes
keep their default `2…9` minors; explicit ticks suppress minors; geo and polar
panels are unchanged.

`Axes::minor_grid(true)` draws grid lines at the minor positions, after the
major grid and before the marks. The lines use half the major grid width and
55 % alpha of `Theme::grid`; on a linear axis the switch also enables the minor
ticks. Both switches are off by default, so the eleven existing goldens did not
change.

The reference (`scripts/minortick_reference.py`, run with `--check` before a
merge) fixes 11 major sets with steps from 0.1 to 50, including a negative
range, a view between majors and majors beyond the view; all 193 minor
positions match matplotlib 3.11.2 within `1e-12`. A scene test counts 16
minors per axis for a `0…10`/`0…1` figure, and the new golden is 12,964 B SVG /
10,535 B PDF. It was rasterised once with Quick Look and inspected: major grid
at 2.5 and 0.25, minor grid at 0.5 and 0.05, ticks on both spines.

## Colour bars

`Layer::colorbar()` draws a vertical bar by default (use
`Layer::colorbar_orientation(ColorbarOrientation::Horizontal)` or
`Axes::colorbar_orientation` for the horizontal form below) for a heatmap, 2D
histogram, hexbin, contour or value-coloured geographic scatter layer on an axes
with a projection; `Axes::colorbar()` attaches it to the first usable layer. The
bar uses that layer's range and colour map (the theme map unless `Layer::cmap`
overrides it), shares the panel's top and bottom, and reserves a right-hand strip for the bar, its tick
marks and the measured labels. The panel shrinks by that strip; if it would
become smaller than the minimum panel, the bar is skipped and the panel keeps
its width. A constant-valued layer or unprojected geographic scatter draws no
bar. One bar per axes is drawn, from the first flagged usable layer; other
marks ignore the flag, and a polar panel has no bar.

`Layer::colorbar_label()` and `Axes::colorbar_label()` add one rotated label to
the right of the tick labels. Units are part of the string, for example
`"Temperature (K)"`. The plan measures the label's ascent and descent and adds
its height plus a `6 pt` gap to the strip; the text is centered on the bar and
rotated counter-clockwise. A bar without a label keeps the old width and draws
no extra primitive; an empty or whitespace-only label clears it.

The reference (`scripts/colorbar_reference.py`, run with `--check` before a
merge) builds matplotlib 3.11.2's default vertical `Colorbar` for 11 ranges
from `0…1` to `1…1000`, including a negative range. The 74 visible tick
positions match `nice_ticks(..., 8)` at `1e-12`; labels follow `fmt::tick`, so
trailing zeros are trimmed where matplotlib prints `0.50` or `1.00`. The new
golden is 87,895 B SVG / 66,576 B PDF, with four bars. It was rasterised once
with Quick Look and inspected: every bar shares its panel's top and bottom, the
gradients are smooth, and no tick label is clipped. An automatic contour's
value range is the first-to-last resolved level, so its line colours and the key
use the same span (the z range is not used as the colour range).

The labelled golden is 16,444 B SVG / 13,916 B PDF and was rasterised and
inspected: the `Temperature (K)` label is rotated on the far right, clear of
the tick labels, centered on the bar, and inside the figure. Placement tests
assert those gaps and that a label widens the strip; an empty label leaves the
panel and bar geometry unchanged. A label taller than the panel is dropped, and
a label that would squeeze the panel below the minimum falls back to the
unlabelled bar.

## Colour norms and per-layer maps

`Layer::cmap(ColorMap)` sets the colour map for one heatmap, 2D-histogram,
hexbin, contour or value-coloured geographic scatter layer;
`Layer::color_norm(ColorNorm)` selects `Linear` (the default) or `Log`. The
existing public `LayerKind::Heatmap`/`Contour` `cmap` fields stay and are
honoured with lower priority than `Layer::cmap`; public `Layer::color_range()`
returns the effective painted range. A colour bar attached to the layer uses
the same map and norm. Linear output is unchanged, so the fourteen existing
goldens did not move. Other marks and an unvalued `GeoScatter` ignore both
settings.

`ColorNorm::Log` maps values through `log10` and clamps to `0..1`. It omits
non-positive values: a heatmap cell with `z <= 0`, a zero-count histogram or
hexbin cell, and a non-positive contour level draw nothing, leaving the panel
background visible. The colour range is the positive part of the data, so
hist2d and hexbin autoscale from their smallest positive count and contour
levels ignore non-positive blocks; positive explicit `vmin`/`vmax` overrides
still win, while non-positive overrides are ignored. This matches matplotlib's
`LogNorm` autoscale and masking. The log colour bar uses a `Log10` scale and
major decade ticks labelled through `fmt::general`; a sub-decade range with no
decade inside it draws no tick labels, as matplotlib's default log bar does.
Wide ranges thin the decades with a uniform stride to the same height-based
tick budget as linear bars (`clamp(3, 8)` labels), so labels do not overlap.
The wide-range checks also exposed `fmt::general`/`fmt::scientific` snapping
positive values below `5e-13` to zero; both now preserve finite small values,
so `1e-18` labels print correctly.

The reference (`scripts/colornorm_reference.py`, run with `--check` before a
merge) records 31 `LogNorm` mapping outputs over four ranges, five
`autoscale_None` grids with zeros or negatives, the visible decade ticks on
twelve narrow log colour bars (36 ticks), and eight wide ranges (`1e-8..1e8` to
`1e-18..1e18`). `ColorNorm::Log::normalize`, public `Layer::color_range()` and
`scale::log_ticks` match matplotlib 3.11.2 within `1e-12`; wide log bars show
at most eight labels, at least two decades apart, and never more labels than
matplotlib's short default bar (`tests/colornorm.rs`). The new two-panel golden
is 30,192 B SVG / 23,873 B PDF and was rasterised with Quick Look and
inspected: the empty histogram bins and the zero heatmap cell are blank, the log
gradients cover their decades evenly, the bar ticks sit at `0.1`…`1000` and
`1`, `10`, and both rotated labels clear the ticks.

## GeoScatter colour scales

`Axes::geo_scatter_values(points, values)` colours geographic points by value;
values match points by index and the shorter length wins. `Axes::geo_scatter`
remains the flat-colour mark. `Layer::cmap` and `Layer::color_norm` now apply
to value-coloured geographic scatter: linear maps the finite value minimum to
maximum, and `ColorNorm::Log` maps the positive range and omits non-positive or
non-finite points. An unvalued `GeoScatter` ignores the map and norm.
`Layer::color_range()` returns the painted range for value-coloured points and
`None` when they have no usable range.

A colour bar supports a value-coloured `GeoScatter` on an axes with an active
geographic projection and a usable non-zero colour range; unprojected,
constant, all-non-finite and all-non-positive log layers draw none. The bar
uses the layer's range, map and norm. `Axes::colorbar()` skips an unvalued or
otherwise unusable geographic-scatter layer and selects a later usable layer.
The bar's label, fit rules and strip geometry are unchanged.

The reference (`scripts/colornorm_reference.py`, run with `--check` before a
merge) adds five matplotlib 3.11.2 `scatter(c=values)` cases for three log and
two linear value sets (23 values). `tests/colornorm.rs` matches every layer
range and mapped coordinate within `1e-12`, with non-positive log values
masked, and checks consecutive decade ticks on the log ranges. The new golden
`geoscatter_colors` has two Robinson panels: linear Magma with a
`Temperature (°C)` bar and log Plasma with a `Flux (W)` bar. It is 132,185 B
SVG / 124,589 B PDF, rasterised once with Quick Look and inspected: both
colour ramps are distinct, the log bar shows decades `1`, `10`, `100`, and both
rotated labels clear the ticks. The sixteen existing goldens remain
byte-identical. Integration tests cover linear and log fills, non-finite and
non-positive omission, length truncation, a custom map and norm reaching the
bar, gradient band colours sampled from that map, `Axes::colorbar()` skipping
unvalued and unusable layers, unprojected/constant/non-finite no-bar cases, and
an all-non-positive log layer drawing nothing.

## Horizontal colour bars

`Layer::colorbar_orientation(ColorbarOrientation::{Vertical, Horizontal})` and
`Axes::colorbar_orientation` select the strip side; vertical remains the
default, so existing output is unchanged. A horizontal bar sits in a fixed
strip below the panel and its x-axis labels, shares the panel width, and shrinks
the panel height. The optional label is centred below the ticks; it is dropped
first when the panel would become too small, and the whole bar is skipped when
the panel still cannot fit. Linear ticks use `nice_ticks` and log bars use
`log_ticks`; adjacent tick labels are kept at least 4 pt apart, reducing the
tick target or thinning decades uniformly on narrow bars. Both tick labels and
the optional label stay inside the cell.

The reference (`scripts/colorbar_reference.py`, run with `--check` before a
merge) records 11 horizontal matplotlib 3.11.2 colour bars on a 7.2 in figure
(401.76 pt; 74 ticks), 10 narrow 3.2 in bars (178.56 pt; 54 ticks; `0…3` is
omitted because matplotlib picks 1-unit ticks there while plotforge's 6-tick
budget picks 0.5-unit ticks), and 3 horizontal `LogNorm` bars (12 ticks). All
tick values and normalized positions match at `1e-12`; the width budget is
`3.5 × tick size` points per label. Narrow-bar unit tests keep linear and log
labels non-overlapping, and an axes test checks that the bar shares the panel
width, sits below the x label, keeps ticks ordered and labels clear. A geometry
test covers all five supported marks, including value-coloured geographic
scatter. The new golden `colorbar_horizontal` has a linear Magma panel and a log
Plasma panel with a blank non-positive cell, both with centred labels. It is
31,923 B SVG / 24,912 B PDF, rasterised once with Quick Look and inspected: the
bars span their panels, sit below the x labels, the seven linear tick labels
(`1.5`…`4.5`) and four log decade labels clear the bars and each other, and the
centred labels clear the ticks. The seventeen existing goldens remain
byte-identical.

## PNG spike

2026-12-14: PNG export was a spike, not a feature. An in-crate writer (adaptive
PNG filters, fixed-Huffman deflate, 2× scanline rasteriser) with an 8×8 bitmap
font was compared with a `resvg` 0.51 bridge on one 5.2 × 3.3 in figure. The
bitmap path was rejected: the text is blocky at 300 DPI, the layout's
Times/Helvetica advances cannot be honoured, and 11 of 19 probed math symbols
(`∑ ∫ √ ≠ ≈ ∂ ∇ ∞ → ← ∏`) have no glyph. The bridge renders clean text, but it
needs system fonts (an empty font database silently drops all text) and adds 62
crates, 3.4 MB and 9.3 s to a clean build. It stays a documented recipe
(`docs/png-bridge.md`); `plotforge` gains no dependency and no PNG API.
Measured: 300 DPI PNG 65,252 B in 19.7 ms warm; the same pixels re-encoded with
the own deflate were 98,374 B. Full method and numbers:
`docs/plans/plotforge-png.md`.

## Verification

Unit, integration and doc tests, 773 tests (777 with `serde`), 0 failures.
Eighteen SVG and eighteen PDF goldens compared byte-for-byte (line/scatter
with mathtext, grouped bar, boxplot, violin, stream graph, stream baselines, 2D
histogram and hexbin, polar panel, legend solver, heatmap, colour bars,
labelled colour bar, horizontal colour bars, colour norms, log–log, geo,
geographic scatter colours, minor grid). The linear minor
reference matches matplotlib 3.11.2 within `1e-12`
(`scripts/minortick_reference.py --check`), and the vertical and horizontal
colour-bar tick references (wide, narrow and log) match at the same tolerance
(`scripts/colorbar_reference.py --check`). The
stream reference matches all four `stackplot` baselines at the same tolerance
(`scripts/stream_reference.py --check`), and the colour-norm reference matches
five geographic-scatter value sets at `1e-12` (`scripts/colornorm_reference.py
--check`).
PDF structural assertions (header, xref offsets, page
count, balanced q/Q) still run on every render. Determinism test: two renders
are byte-identical. The batched scatter path is compared with the old per-marker
ops bit-for-bit for all seven shapes, and the rasterised line+scatter golden
differs from the previous render by 24 pixels of at most one channel step.
`cargo clippy --all-targets --no-deps -- -D warnings` clean. The serde tests run
with `cargo test -p plotforge --features serde`; the Python fixture check runs
with `scripts/scene_reference.py --check`.

Gallery: 10 figures, both formats, 2.41–2.90 ms total across six runs (median
2.55 ms), 115,204 B SVG / 116,098 B PDF — identical bytes on every run.

## Measured

| Workload | Measured |
| --- | ---: |
| scene build, 100k line | 0.68 ms |
| SVG, 100k line | 2.33 ms |
| PDF, 100k line | 5.78 ms |
| SVG, 10k heatmap | 1.50 ms |
| SVG, 50k scatter | 14.0 ms |
| 10k scatter, SVG size | 2,128,296 B |
| 10k scatter, PDF size | 2,136,809 B |

The scatter figures are now one path (10,008 paths and 2,398,269 B SVG /
2,446,778 B PDF before batching).

criterion medians on 2026-12-07 (`cargo bench -p plotforge --bench render`); the
cross-language table, with matplotlib's side, is `docs/benchmarks.md`.

## Bugs found and fixed during the build

1. Log axes lost three decades: the linear 5% pad went negative and fell back to
   `high*1e-3`. Now padded multiplicatively.
2. PDF rotated text scattered: run offsets were applied in page space instead of
   along the rotated baseline.
3. `ColorMap::stops()` returned a reference to a temporary.
4. `nice_ticks` could shrink inside the data range; now floors/ceils to bracket.
5. PDF `45°` lost its digits: a mixed run switched to Symbol at the degree sign
   and cleared the text before it. WinAnsi is now preferred, so `45°` stays in
   the text font.
6. `Scale::forward` could return an infinite device coordinate for a finite but
   extreme value, so an overflowing stream band drew `-inf`. It now rejects
   non-finite input and output; the proptest seed is committed.

## Limitations (also in crate docs)

No built-in raster output; the documented `resvg` bridge is the supported path
(system fonts required, output font-dependent); base-14 fonts only; legend
placement is confined to the panel on a 2 pt grid; type shrinks only to 50 %,
after which rows that do not fit are dropped, and a label can still be wider
than the panel; linear minor ticks and the minor grid are opt-in and carry no
labels, the minor grid uses half the major width and 55 % alpha, and polar
panels keep their own grid; colour bars are vertical by default or horizontal
with `Layer::colorbar_orientation`, carry one optional label string (units
included; not wrapped, and omitted if it does not fit), and are limited to one
per axes with fixed strip geometry (no discrete colour boundaries or log minor
ticks);
bar category labels come from the first bar layer only. Histograms and hexbins
support a per-layer map and a log colour norm, but there is no `mincnt`, `C`
reduction or discrete colour boundaries; value-coloured geographic scatter
supports one layer map/norm and a bar on a geographic axes with a non-zero
range, and its legend key stays the flat series colour; the log norm omits non-positive values and has no separate masked-cell
colour, and wide log colour bars thin major decades with a uniform stride
instead of minor log ticks. Stream graphs support matplotlib's four `stackplot`
baselines; samples join with straight segments and there is no curve
smoothing. Polar panels support line, scatter and step only: samples join with
straight chords,
partial theta wedges and bar sectors are not implemented, samples outside the
radial range (or negative radii) are omitted rather than clipped at the rim,
and marks clip to the panel square rather than the circle.

## Deviation from the contract

`Figure::scene()` returns an owned `Scene` rather than `&Scene`: safe Rust cannot
hand out a reference to a lazily-built scene. `svg()`/`pdf()`/`save_*` are
unchanged.
