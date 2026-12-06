# Status — lead (mathtext, geoproj, integration, docs, release)

Updated 2026-12-06.

## Landed

* Workspace skeleton: seven library crates + `benchcmp`, resolver 3, edition
  2024, `unsafe_code = "forbid"`, `missing_docs`, clippy `all` + `pedantic`.
* `mathtext` (2,254 lines): TeX-subset parser, AFM metrics, box layout,
  fractions/radicals/accents/scripts, mixed prose+math, strict mode, golden file.
* `geoproj` (1,038 lines): 8 projections with inverses, graticule, great-circle
  densification, antimeridian clipping, goldens for Robinson edges.
* Integration: fixed two reported workspace blockers (missing
  `plotforge-live/benches/protocol.rs`, lint-group priority), fixed the
  `assemble` sign bug, added documented crate-level lint allows, wired
  `benchcmp`.
* Evidence: PyPI/crates.io/GitHub snapshot (2026-12-06), gap analysis with an
  explicit scoring rubric, measured Python-vs-Rust benchmark table.
* `numforge::interp::CubicSpline::eval_many`: one validating pass, then a
  forward-cursor (sorted) or binary-search (unsorted) evaluation loop, measured
  at 87.5 µs → 22.6 µs for 10k points against the per-point API.
* `plotforge-live` no longer stops serving when `accept` fails transiently
  (ECONNABORTED from a reset client, EMFILE, EINTR), and a connection thread
  that cannot spawn drops only that connection. Found by a flaky full-workspace
  run under load: one aborted client killed the listener, and every later
  request was reset.
* Docs: README, ROADMAP, AGENTS, api-contracts, six design docs, this status dir.

## Verification

`cargo fmt --check` clean · `cargo clippy --workspace --all-targets -D warnings`
clean · `cargo test --workspace` = **538 passed, 0 failed** · golden files
committed for mathtext and six plotforge figures.

## Known problems

* Three benchmark losses (100k-line SVG, HC3, binomial GLM) are documented
  rather than hidden; all three are in `ROADMAP.md` 0.2. The fourth, spline
  evaluation, turned out to be a harness artefact: SciPy was called once on a
  vector while we called `eval` per point. `CubicSpline::eval_many` now measures
  2.5× faster than SciPy on the same vector-to-vector workload.
* `learnforge` differentiation is thin per the gap analysis. Decision requested
  from the user; options are in `ROADMAP.md`.
* PDF is base-14 only; Greek maps to Symbol, non-WinAnsi becomes `?` (documented).

## Next

Python bindings verification, CI, repository publication, then the 0.2 debt list.
