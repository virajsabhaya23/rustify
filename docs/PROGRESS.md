# Progress log

One line per merged unit: item, PR, merge SHA, key numbers.

| Date | Item | PR | Merge | Key numbers |
| --- | --- | --- | --- | --- |
| 2026-12-09 | `plotforge`: draw minor log ticks | #50 | `fc115e1` | 8 intervals match matplotlib 3.11.2 at `1e-12`; log–log golden +2 batched paths, 5,758 → 8,682 B SVG |
| 2026-12-09 | `mathtext`: `\sqrt[n]` root indices | #51 | `e9cd919` | index 0.49 em, matplotlib 4.9/10; width ratios 1.0/1.18/1.65 vs 1.0/1.2/1.6 |
| 2026-12-09 | `mathtext`: `\left…\right` delimiters | #52 | `ee9fdce` | glyph sequence and normalized positions match matplotlib 3.11.2 within 0.01 |
| 2026-12-09 | `plotforge`: split `axes.rs` into ticks, legend, marks | #53 | `192c26e` | 1,840 → 933 lines plus 527/223/207; 12 goldens byte-identical; 158 tests unchanged |
| 2026-12-09 | CI: manual-only workflow, checks run locally | #54 | `406bf7a` | push/PR triggers removed; workflow disabled; no Actions minutes per push |
| 2026-12-09 | `plotforge`: violin marks (SciPy-matched KDE) | #55 | `fe2c6f2` | scipy 1.18.1 at 1e-12 over 75 values; 10,323 B SVG / 10,986 B PDF; 3 filled violins; 610 tests |
| 2026-12-10 | `plotforge`: 2D histogram and hexbin marks | #57 | `fbfcac8` | numpy 2.5.5 counts exact, edges 1e-12 (5 cases, 216 cells); matplotlib 3.11.2 centres, polygons, count range at 1e-12 (4 cases, 481 cells); 44,384 B SVG / 36,472 B PDF; 629 tests |
| 2026-12-11 | `plotforge`: stream graph marks (matplotlib wiggle baseline) | #59 | `6b7588c` | matplotlib 3.11.2 at 1e-12 (7 cases, 256 edges); 9,490 B SVG / 10,937 B PDF; 4 bands; 646 tests |
| 2026-12-11 | `plotforge`: polar axes (matplotlib polar transform) | #62 | `700f37b` | matplotlib 3.11.2 at 1e-9 (5 cases, 131 points); explicit theta labels and a positive radial minimum; 13,721 B SVG / 14,271 B PDF; 666 tests |
| 2026-12-14 | `plotforge`: legend solver (ink grid, ten matplotlib positions) | #64 | `8dd1113` | matplotlib 3.11.2 anchors (8 cases), centre frame and off-anchor pocket; 11,522 B SVG / 12,047 B PDF; 4 goldens moved; 678 tests |
| 2026-12-14 | `plotforge`: versioned serde scene payload | #66 | `febf275` | optional `serde`; strict version and unknown fields; 3,498 B Python fixture; 11 golden scenes byte-identical after round-trip; 678 default / 682 feature tests |
| 2026-12-14 | `plotforge`: PNG export spike (no raster backend) | #68 | `0db203a` | bitmap: blocky at 300 DPI, 11/19 math glyphs missing; bridge: 62 crates / +3.4 MB, system fonts, not byte-stable; recipe 16,377 B at 96 DPI, 65,252 B at 300 DPI |
| 2026-12-14 | `plotforge`: linear minor ticks and minor grid | #70 | `21f3abd` | matplotlib 3.11.2 `AutoMinorLocator` (11 sets, 193 positions at 1e-12); 12,964 B SVG / 10,535 B PDF; 16 minors/axis; 690 tests (694 serde) |
| 2026-12-14 | `plotforge`: colour bars for heatmap, hist2d, hexbin and contour | #72 | `7daf724` | matplotlib 3.11.2 tick values (11 ranges, 74 ticks at 1e-12); 87,895 B SVG / 66,576 B PDF; 12 existing goldens unchanged; 703 tests (707 serde) |
| 2026-12-14 | `plotforge`: optional colour-bar labels | #74 | `ee7dee6` | one rotated label with units; 16,444 B SVG / 13,916 B PDF; 13 existing goldens unchanged; 712 tests (716 serde) |
| 2026-12-15 | `plotforge`: per-layer colour maps and log colour norm | #76 | `3020f2c` | 31 `LogNorm` mappings, 5 autoscale grids and 36 narrow ticks match matplotlib 3.11.2 at `1e-12`; 8 wide bars thinned; 30,192 B SVG / 23,873 B PDF; 14 existing goldens unchanged; 734 tests (738 serde) |
| 2026-12-16 | `plotforge`: stream graph baselines | #78 | `652e98b` | matplotlib 3.11.2 `stackplot` zero, sym, wiggle and weighted_wiggle at `1e-12` (9 datasets, 36 cases, 1,092 edges); 20,270 B SVG / 20,311 B PDF; 15 existing goldens unchanged; 745 tests (749 serde) |
| 2026-12-17 | `plotforge`: geographic scatter colour scales and colour bars | #80 | `7e894e5` | five matplotlib 3.11.2 `scatter(c=values)` cases (23 values) at `1e-12`; 132,185 B SVG / 124,589 B PDF; 16 existing goldens unchanged; 757 tests (761 serde) |
| 2026-12-17 | `plotforge`: horizontal colour bars | #82 | `2448ac8` | 74 wide, 54 narrow linear and 12 horizontal log ticks match matplotlib 3.11.2 at `1e-12`; 31,923 B SVG / 24,912 B PDF; 17 existing goldens unchanged; 773 tests (777 serde) |
