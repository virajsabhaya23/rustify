# Showcase figures: research notes and design decisions

The first public site used synthetic demo figures. They looked like generic
chart-library samples and did not show what `plotforge` is for. This note
records the research behind the replacement figures and the choices that
followed.

## Research

Research ran through parallel web-research subagents and direct checks of the
source datasets. **54 research agents returned findings; the platform's
research-agent limit then blocked further runs**, so the original target of at
least 100 research agents was not met. The findings below come from the
completed runs plus verification of each data file and licence by hand.

Recurring findings from editorial and scientific chart guidance:

- Lead with the finding, not the chart type. A title should state the
  takeaway; the subtitle should name the measure, place and period.
- Label series directly where space allows. Keep legends only when direct
  labels would collide.
- Use a small, restrained palette with enough contrast for labels and marks.
  Avoid bevels, shadows, gradients and decorative chart junk.
- Match the visual grammar to the question: lines for continuous change, bars
  for annual values around a zero baseline, scatter for groups in two
  dimensions, a heatmap for a month-by-year matrix.
- Show data provenance (source, period, transform, licence) next to the figure
  and keep a reproducible path from raw data to rendered file.
- Design for the reading width. Phone layouts need larger type and fewer
  tick labels, not a shrunken desktop figure.

## Figure decisions

| Figure | Data | Takeaway | Form |
| --- | --- | --- | --- |
| Keeling Curve | NOAA Mauna Loa monthly CO2, 1958–2026 | CO2 keeps climbing; latest seasonally corrected value is 431.13 ppm | Two lines (monthly mean in muted blue, trend in dark blue) with one end-point annotation |
| Temperature anomaly | NASA GISTEMP v4, 1880–2025 | The last decade (2016–2025 mean 1.015 °C) is the warmest on record | Bars around a zero line plus a 10-year running mean |
| Penguin bill shape | Palmer Penguins, 342 complete birds | Bill length and depth separate three species | Scatter with colour and marker shape; direct species labels |
| Damped pendulum | Damped Pendulum Dataset, 0.330 m, one run per condition | Paper baffles drain the swing faster | Three normalised decay curves with end labels |
| CO2 seasonal swing | NOAA Mauna Loa, 1959–2025 | The seasonal swing is growing | Month-by-year heatmap of monthly mean minus trend |

Shared visual choices:

- `Theme::press()`: warm off-white sheet, near-black ink, dark blue primary,
  magenta accent, ochre third series, light horizontal grid, no frame.
- Titles are short takeaway statements. Desktops get the fuller sentence;
  narrow screens get a compact form.
- Each figure has a desktop SVG (embedded in the page), a PDF of the same
  scene, and a mobile SVG with larger type, fewer ticks and shorter labels.
- CSV inputs live in `site/data/` with sources, licences, checksums and a
  pendulum extraction script. `site/data/README.md` records the details.

## Limitations and honesty

- The charts are descriptive. The penguin scatter shows separation between
  species, not a causal claim; the pendulum figure shows one run per condition.
- The heatmap uses 1959–2025 so the year axis is complete; 1958 is omitted.
- Monthly mean and trend values follow the NOAA columns as published. Values
  from December 2022 to July 2023 come from the Maunakea Observatories site.
- The mobile variants are separate layouts with fixed tick choices, not an
  automatic responsive layout engine.

## Verification

- `plotforge` library tests cover the new theme contrast, grid switches
  (major and minor), custom tick labels, annotation offsets and subtitle
  layout. Golden renders are unchanged.
- `cargo run -p plotforge --example showcase -- --check` compares all 15
  committed outputs byte for byte and runs in pull-request CI and the Pages
  workflow.
- `site/index.html` links every figure PDF and data source; local references
  were checked, and the site was viewed at desktop, tablet and phone widths.
