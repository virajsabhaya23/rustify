# Showcase data

Frozen copies of open datasets used by `crates/plotforge/examples/showcase.rs`.
The example reads these files and renders the five figures in `site/figures/`,
plus narrow-screen SVG variants (`*-mobile.svg`) with larger type for the
site's mobile layout. Snapshots taken on 2026-12-17. Do not edit the CSV values
by hand.

## `co2_mm_mlo.csv`

- Source: NOAA Global Monitoring Laboratory, Trends in Atmospheric Carbon
  Dioxide, Mauna Loa monthly mean.
  <https://gml.noaa.gov/webdata/ccgg/trends/co2/co2_mm_mlo.csv>
- Coverage: March 1958 to November 2026 (825 monthly rows, no gaps).
- Use in the showcase:
  - Keeling curve: `decimal date` on x, `average` (monthly mean) and
    `deseasonalized` (seasonally corrected trend) on y.
  - Seasonal heatmap: `average - deseasonalized` for 1959–2025, arranged as
    12 months by 67 years.
- Credit: NOAA GML. Data from March 1958 through April 1974 come from the
  Scripps Institution of Oceanography (C. David Keeling). Cite the NOAA GML
  data page in publications.
- The original file header and comments are kept unchanged. NOAA reports that
  Mauna Loa measurements were suspended from 29 November 2022 and resumed in
  July 2023; values from December 2022 to July 2023 come from the Maunakea
  Observatories site.

## `gistemp_glb.csv`

- Source: NASA Goddard Institute for Space Studies, GISS Surface Temperature
  Analysis (GISTEMP), version 4, global land-ocean temperature index.
  <https://data.giss.nasa.gov/gistemp/tabledata_v4/GLB.Ts+dSST.csv>
- Coverage: 1880–2026 rows; the 2026 annual value is marked `***` (incomplete)
  and is omitted, leaving 146 complete years (1880–2025).
- Use in the showcase: the `J-D` column (annual mean anomaly in degrees Celsius
  relative to the 1951–1980 average). The figure adds a trailing 10-year mean
  computed from the same column.
- Credit: GISTEMP Team, 2026. GISS Surface Temperature Analysis (GISTEMP),
  version 4. NASA Goddard Institute for Space Studies. Dataset accessed
  2026-12-17 at <https://data.giss.nasa.gov/gistemp/>.
- The original file is unchanged, including its `***` missing-value markers.

## `penguins.csv`

- Source: Allison Horst, `palmerpenguins`, `inst/extdata/penguins.csv`.
  <https://raw.githubusercontent.com/allisonhorst/palmerpenguins/main/inst/extdata/penguins.csv>
  (pinned to commit `8957207b78d6ccd1b4654a9dd9c9041b657478ab`).
- Coverage: 344 penguins observed on three islands in 2007–2009.
- Use in the showcase: `species`, `bill_length_mm` and `bill_depth_mm`. Rows
  with `NA` in either bill column are skipped, leaving 342 birds (151 Adelie,
  68 Chinstrap, 123 Gentoo).
- License: CC0 1.0 public domain dedication.
- Citation: Gorman KB, Williams TD, Fraser WR (2014). Ecological Sexual
  Dimorphism and Environmental Variability within a Community of Antarctic
  Penguins (Genus *Pygoscelis*). PLoS ONE 9(3): e90081.
  <https://doi.org/10.1371/journal.pone.0090081>

## `pendulum_peaks.csv`

- Source: Enze Xu et al., Damped Pendulum Dataset.
  <https://github.com/EnzeXu/Damped_Pendulum_Dataset>
  (pinned to commit `cbf82673641ecd65e902ad5c38a048387649a2a0`).
- Files used: `cleaned_data/len2_cond1_1.csv`, `len2_cond2_1.csv` and
  `len2_cond3_1.csv` (0.330 m pendulum, first repeat, 6,000 samples every
  0.01 s).
- Conditions: `air` = air only; `small_baffle` = air plus a small paper
  baffle; `large_baffle` = air plus a large paper baffle.
- Transform: keep rows where `is_peak == 1`, take the absolute value of
  `angle` (radians), keep the original `time` (seconds) and number the peaks
  from 1. The example divides each run by its first peak amplitude. Rebuild
  the derived file with `scripts/extract_pendulum_peaks.py` (see Rebuild).
- Counts: 100 peaks for `air`, 100 for `small_baffle`, 101 for
  `large_baffle`.
- License: Apache License 2.0.
- Citation: Xu E, Tran T, Zhao H, Wang Y, Huai M, Shao H (2026). Identifying
  Invariant Physical Dynamics Across Multiple Environments. Transactions on
  Machine Learning Research. <https://openreview.net/forum?id=xvQYvYEGhj>

## Frozen checksums

SHA-256 of the committed CSV files:

```text
6b9fb4b215dfc1b83c5248c37c2b6b2d87728600bbd920aaee7bc67b144a52a6  co2_mm_mlo.csv
013cf13e48b738c7a15e702c780d85bcc35bb16903e3ad98e88c74850d739b6a  gistemp_glb.csv
4912bb13e55e8a41e5d06ec6a56da7b906fefdf7370398e3b1f957ceb7edd1bc  pendulum_peaks.csv
f204db2c753b0937caac3cb35258562c14f073e4bbc76be24b4c51ce22767a93  penguins.csv
```

Check them from the repository root with `shasum -a 256 site/data/*.csv`
(macOS) or `sha256sum site/data/*.csv` (Linux). The NOAA and NASA endpoints
serve the latest release, so the checksums identify the exact frozen copies
used here; the penguins and pendulum files are pinned to the commits above.

## Rebuild

Rebuild the derived pendulum peaks from the pinned upstream commit:

```text
git clone https://github.com/EnzeXu/Damped_Pendulum_Dataset.git /tmp/damped
git -C /tmp/damped checkout cbf82673641ecd65e902ad5c38a048387649a2a0
python3 scripts/extract_pendulum_peaks.py /tmp/damped/cleaned_data site/data/pendulum_peaks.csv
```

Rebuild and verify the figures:

```text
cargo run -p plotforge --example showcase -- --write
cargo run -p plotforge --example showcase -- --check
```

`--write` regenerates `site/figures/`, including the five mobile SVGs.
`--check` compares all ten SVGs and five PDFs against the committed files
without writing, and runs in pull-request CI and the Pages workflow.
