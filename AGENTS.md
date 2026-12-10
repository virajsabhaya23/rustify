# Working in this repository (humans and agents)

This file is the contract for anyone — person or coding agent — changing code
here. It is short on purpose.

## Ground rules

1. **One owner per crate.** `crates/<name>` has a single owner at a time. Do not
   edit another crate to make yours compile; propose the change in an issue or
   PR and let the owner make it.
2. **`docs/api-contracts.md` is the coordination surface.** Shared types and the
   public façades are frozen for a milestone. A change requires updating that
   file in the same commit as the code that needs it.
3. **`unsafe` is forbidden** workspace-wide (`unsafe_code = "forbid"`). If a
   crate genuinely needs it, that is a design discussion, not a lint exception.
4. **No new dependency without a reason in the PR description.** The dependency
   budget is deliberate: `mathtext` and `geoproj` have zero, `plotforge` has two
   path dependencies, and `numforge` has only `nalgebra`.
5. **Do not weaken a test to make it pass.** If a golden changes, say why in the
   commit and regenerate it with `UPDATE_GOLDEN=1`.
6. **Do not commit generated artifacts**: `target/`, `.venv-bench/`, `*.pdf`
   produced by examples, temporary HTML. The nested bindings workspace has its
   own `target/` (ignored separately); do not add a `dist/` or a wheel.
7. **Never push to `main` directly.** Every change goes through a branch and a
   PR. The only exception in this repository's history was the initial import
   (`78ab511`, plus `4a956f5` which followed it), which had to be pushed before
   a base branch existed to open a PR against; it left `main` briefly
   unbuildable. Recorded so it is not repeated: if a repo has no base branch
   yet, create one with a minimal commit first, then PR everything else.

## Definition of done

Every crate, every PR:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check            # licences, advisories, duplicates, sources
```

Plus, for a new public capability:

* doc comment with a runnable example (`cargo test --doc` must cover it);
* a test that would fail if the capability regressed (unit, golden or property);
* a benchmark entry if it is on a hot path, and a line in `docs/benchmarks.md`
  if it changes a measured number;
* an honest limitation note if it does not cover the general case.

## Lint policy

`clippy::all` and `clippy::pedantic` are warnings; the local gate denies
warnings. Four
crates carry a crate-level allow list for numeric/graphics code (casts,
`match_same_arms` in dispatch tables, `struct_excessive_bools` in layout
contexts, `write_with_newline` in line-oriented backends). The allow block is
commented where it appears. Anything not in that list must be fixed, not
suppressed.

GitHub Actions is disabled. `scripts/check.sh` is the gate: it runs fmt,
clippy, tests, rustdoc, the benchmark table and the statsmodels fixtures, and
the optional cargo-deny, WASM and bindings builds when their tools exist. Run
`scripts/check.sh --strict` before a PR: it fails if one of those tools is
missing instead of skipping the check.

## Tests

| Kind | Where | What it proves |
| --- | --- | --- |
| Unit | `src/**` `#[cfg(test)]` | formulas, edge cases, error paths |
| Integration | `tests/*.rs` | public API behaves as documented |
| Golden | `tests/golden/*` | output did not change silently (SVG bytes, PDF structure, layout dumps, reference values) |
| Property | `proptest` in `tests/` | no panic and invariants over arbitrary input |
| Doc | crate docs | every example compiles and runs |
| Benchmark | `benches/*.rs` + `crates/benchcmp` | performance claims are measured |

Golden regeneration is always explicit:

```bash
UPDATE_GOLDEN=1 cargo test -p plotforge --test render
UPDATE_GOLDEN=1 cargo test -p mathtext --test layout
```

## Commits and branches

Conventional Commits, one logical unit:

```
feat(plotforge): add contour marks via marching squares
fix(mathtext): subtract up-positive baselines when assembling text
docs(gap-analysis): record the dataviz 1.0 competitor
```

Work on `feat/<crate>-<topic>` and open a PR into `main`. A PR needs: the
description of *why*, the measured effect if it changes performance, and
`scripts/check.sh` green. Squash-merge; the PR title is the commit subject.

## Layout

```
crates/          one crate per capability, no cross-crate cycles
docs/            gap analysis, contracts, per-crate design docs, benchmarks
docs/status/     per-agent progress logs, newest entry first
scripts/         evidence collection and Python baselines (reproducible)
bindings/python/ PyO3 bindings (separate workspace, not a member)
```

## Performance work

Measure before and after with the same command on the same machine, and put both
numbers in the PR. `crates/benchcmp` is the cross-language harness;
`crates/*/benches` is the fine-grained one. A speedup claim without a
before/after pair is rejected.

## Reporting

An agent finishing a unit of work reports: files changed, what is tested and how,
the exact command output for the checks, what does **not** work, and any decision
the lead must make. "Done" is not a report.
