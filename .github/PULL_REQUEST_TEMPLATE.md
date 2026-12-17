## Why

<!-- What problem does this change solve? -->

## What changed

<!-- A short summary of the change and the crates or docs it touches. -->

## Tests

- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`
- [ ] `cargo test --workspace`
- [ ] `cargo test --workspace --features serde`
- [ ] `cargo deny check`
- [ ] `python3 scripts/check_benchmarks.py`
- [ ] Relevant `scripts/*_reference.py --check` runs and golden updates explained

## Performance

<!-- If this changes a hot path, include before/after numbers and the command. -->

## Notes

<!-- New dependencies, API contract changes, or follow-up work. -->
