# Status — Visualization agent (`plotforge`)

Updated 2026-12-06.

## Landed

`crates/plotforge` (7,606 lines): color (OKLab interpolation, Okabe-Ito,
viridis/magma/inferno/plasma), scales (linear/log/symlog/sqrt/reverse/
categorical), extended-Wilkinson ticks, `fmt` (fixed/scientific/SI/percent),
stats (histogram binning, quartiles, marching squares), 13 marks, two-pass axes
layout with measured labels, legend placement by data density, 5 themes, SVG and
PDF backends, faceting, geo axes via `geoproj`.

## Verification

96 unit + 18 integration + 24 doc tests, 0 failures. Six SVG goldens compared
byte-for-byte (line/scatter with mathtext, grouped bar, boxplot, heatmap,
log–log, geo). PDF structural assertions (header, xref offsets, page count,
balanced q/Q). Determinism test: two renders are byte-identical.
`cargo clippy --all-targets --no-deps -- -D warnings` clean.

Gallery: 10 figures, both formats, 7.7 ms total, 116 KB SVG / 117 KB PDF.

## Measured

| Workload | Time |
| --- | ---: |
| scene build, 100k line | 0.66 ms |
| SVG, 100k line | 16.4 ms |
| PDF, 100k line | 16.1 ms |
| SVG, 10k heatmap | 4.05 ms |
| SVG, 50k scatter | 108 ms |

## Bugs found and fixed during the build

1. Log axes lost three decades: the linear 5% pad went negative and fell back to
   `high*1e-3`. Now padded multiplicatively.
2. PDF rotated text scattered: run offsets were applied in page space instead of
   along the rotated baseline.
3. `ColorMap::stops()` returned a reference to a temporary.
4. `nice_ticks` could shrink inside the data range; now floors/ceils to bracket.

## Limitations (also in crate docs)

No raster output; base-14 fonts only; legend placement is a heuristic; minor log
ticks computed but not drawn; 50k scatter is one path per marker (batching is the
obvious 0.2 win); bar category labels come from the first bar layer only.

## Deviation from the contract

`Figure::scene()` returns an owned `Scene` rather than `&Scene`: safe Rust cannot
hand out a reference to a lazily-built scene. `svg()`/`pdf()`/`save_*` are
unchanged.
