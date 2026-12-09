# Blocked on a user decision

Actions the lead engineer must not take without explicit approval. Nothing else
in the backlog is blocked by these.

## 1. `learnforge` keep/drop decision

`ROADMAP.md` ranks `learnforge` last in the gap analysis (gap 3.5,
differentiation 4/10) because `anofox-ml` already covers pipeline + CV + grid
search. Three options, in preference order:

1. Add a `linfa` adapter and position it as the sklearn-shaped façade over Rust
   estimators.
2. Fold the useful parts (metrics, CV, `Table`) into `statforge` and archive the
   estimators.
3. Keep as-is, with the README stating the differentiation is educational.

No work starts on `learnforge` until the user picks one.

## 2. Publish to crates.io

Every crate has `publish = false`. Publishing `0.1.0` under `MIT OR Apache-2.0`
needs an API review and the user's approval. Not started.

## 3. Rewrite committed build artifacts out of git history

`docs/status/lead.md` records 69 MB of build artifacts in the history. Removing
them is an irreversible history rewrite, so it needs approval. Not started.
