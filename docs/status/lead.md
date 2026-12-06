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
* Docs: README, ROADMAP, AGENTS, api-contracts, six design docs, this status dir.

## Verification

`cargo fmt --check` clean · `cargo clippy --workspace --all-targets -D warnings`
clean · `cargo test --workspace` = **526 passed, 0 failed** · golden files
committed for mathtext and six plotforge figures.

## Known problems

* Four benchmark losses (100k-line SVG, spline eval, HC3, binomial GLM) are
  documented rather than hidden; all four are in `ROADMAP.md` 0.2.
* `learnforge` differentiation is thin per the gap analysis. Decision requested
  from the user; options are in `ROADMAP.md`.
* PDF is base-14 only; Greek maps to Symbol, non-WinAnsi becomes `?` (documented).

## Next

Python bindings verification, CI, repository publication, then the 0.2 debt list.
