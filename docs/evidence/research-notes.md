# Research notes — what was checked, and what was not

Date: 2026-12-06.

This file exists because a gap analysis is only as good as its weakest citation.
It records the process, including the parts that failed.

## What was collected mechanically

All of it is reproducible with `scripts/collect_evidence.sh`, and the snapshot is
committed in [`snapshot-2026-12-06.md`](snapshot-2026-12-06.md):

* PyPI 30-day downloads for 25 packages (pypistats JSON API, one request per
  second, documented `User-Agent`).
* crates.io version, last-release date, 90-day and lifetime downloads for 41
  crates (crates.io JSON API).
* GitHub stars, last push and archived flag for 21 repositories (`gh api`).

These numbers are primary data. They are also the only numbers used in the
scoring table.

## What was read directly (not summarised)

* `dataviz` README — <https://github.com/dataviz-rs/dataviz>
* `inferust` README — <https://github.com/rogerneal/inferust>
* arewelearningyet.com — <https://www.arewelearningyet.com/> (category grades,
  data refreshed 2026-11-30)

The first two changed conclusions:

* `dataviz` is **more** capable than a crates.io description suggests: 120+ chart
  types, PNG/SVG/PDF/JPEG/WebP/HTML/WASM, TeX math, nine projections, bundled
  country outlines, windowed interactivity. The gap analysis was corrected from
  "feature-complete newcomer" to "feature-maximal, unadopted, no published
  verification", and `plotforge`'s differentiation was rewritten around
  verification/composability/server rather than features.
* `inferust` is **less** capable than its summary suggests: no formula interface,
  and logistic regression, ridge/lasso, Durbin–Watson, Breusch–Pagan, ARIMA,
  ACF/PACF and WLS are still unchecked roadmap items. Its coverage score dropped
  from 0.70 to 0.45 and the statistics gap rose from 4.0 to 4.5.

## What was not verified (and is not relied on)

* **Specific Reddit / users.rust-lang.org threads.** The automated research pass
  was truncated before producing a verified list. No thread is quoted in
  `docs/gap-analysis.md`; §7 uses arewelearningyet category grades instead, and
  those were read directly.
* **Full source audits of competitor crates.** Coverage is judged from each
  crate's own documentation. A documented feature may be poorly implemented;
  that is exactly why this project ships parity tests rather than trusting docs.
* **Absolute user counts.** Downloads are not users (CI, mirrors, containers).
  Every comparison is between like measurements, never an absolute claim.
* **`shapely` download data.** The pypistats request returned HTTP 429 and was
  not retried; it is omitted rather than guessed.

## A note on the scoring

The rubric is in `docs/gap-analysis.md` §2.2. It was written **before** the
per-area numbers were computed, and the inputs are printed next to the outputs so
a reader can substitute their own judgement. Two scores are engineering
judgement and are labelled as such: difficulty and differentiation.
