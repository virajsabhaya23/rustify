# Contributing to rustify

Thanks for helping improve `rustify`. Bug reports, documentation fixes, and
focused pull requests are welcome.

## Before you start

- Read [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) and [`AGENTS.md`](AGENTS.md).
- Open an issue before a large API change or a new dependency so the design can
  be agreed before you write code.
- Keep changes focused: one logical change per pull request. The repository
  uses Conventional Commits and squash merges; the pull request title becomes
  the commit subject.
- `unsafe` is forbidden workspace-wide. Do not add a dependency without a
  reason in the pull request description.
- Do not weaken a test to make it pass. If a golden changes, explain why and
  regenerate it explicitly.

## Local setup

Requirements:

- Rust 1.85 or newer. `rust-toolchain.toml` selects the stable toolchain with
  `rustfmt` and `clippy`.
- Python 3.12 or newer for the reference scripts and Python bindings. The Rust
  workspace itself does not need Python.

Run the Rust checks:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features
cargo test --workspace
cargo test --workspace --features serde
cargo run --quiet -p plotforge --example showcase -- --check
cargo deny check
python3 scripts/check_benchmarks.py
python3 scripts/check_site.py
```

Check every committed Python reference fixture against its pinned scientific
stack:

```bash
uv run --python 3.12 \
  --with numpy==2.5.5 --with pandas==3.1.2 --with scipy==1.18.1 \
  --with statsmodels==0.15.0 --with matplotlib==3.11.2 \
  python - <<'PY'
import glob
import subprocess
import sys

for script in sorted(glob.glob("scripts/*_reference.py")):
    print("checking", script, flush=True)
    subprocess.run([sys.executable, script, "--check"], check=True)
PY
```

Build and smoke-test the Python bindings:

```bash
cd bindings/python
python3 -m venv .venv
. .venv/bin/activate
pip install "maturin>=1.16,<2"
maturin develop --release
python test_bindings.py
```

## Tests and goldens

The test strategy is described in [`AGENTS.md`](AGENTS.md) and each crate's
documentation. Every new public capability needs a doc comment with a runnable
example, a regression test (unit, integration, golden, or property), and an
honest limitation note when it does not cover the general case.

Golden files are regenerated only on purpose:

```bash
UPDATE_GOLDEN=1 cargo test -p plotforge --test render
UPDATE_GOLDEN=1 cargo test -p mathtext --test layout
```

## Pull requests

1. Branch from `main`: `feat/<crate>-<topic>`, `fix/<crate>-<topic>`, or
   `docs/<topic>`.
2. Run the checks above before pushing. CI runs the same set on every pull
   request and every push to `main`.
3. Give the pull request a Conventional Commit title and describe the *why*.
   Include before/after measurements if the change affects a hot path, and
   name any new dependency and why it is needed.
4. Wait for CI to pass. Pull requests are squash-merged.

For security issues, follow [`SECURITY.md`](SECURITY.md) instead of opening a
public issue.
