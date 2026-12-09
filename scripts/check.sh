#!/usr/bin/env bash
# Local quality gate. GitHub Actions is disabled; run this before a commit.
set -euo pipefail
cd "$(dirname "$0")/.."

echo "==> cargo fmt"
cargo fmt --all --check
echo "==> clippy (deny warnings)"
cargo clippy --workspace --all-targets -- -D warnings
echo "==> tests"
cargo test --workspace
echo "==> rustdoc (deny warnings)"
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
echo "==> benchmark table"
python3 scripts/check_benchmarks.py

if [ -x .venv-bench/bin/python ]; then
    echo "==> statsmodels fixtures"
    .venv-bench/bin/python scripts/glm_reference.py --check
    .venv-bench/bin/python scripts/contrasts_reference.py --check
    .venv-bench/bin/python scripts/arima_reference.py --check
else
    echo "warning: .venv-bench is missing; statsmodels fixture checks were skipped" >&2
fi

if command -v cargo-deny >/dev/null 2>&1; then
    echo "==> cargo deny"
    cargo deny check
else
    echo "warning: cargo-deny is not installed; licence and advisory check skipped" >&2
fi

if rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown; then
    echo "==> wasm32 build"
    cargo build -p mathtext -p geoproj --target wasm32-unknown-unknown
else
    echo "warning: wasm32-unknown-unknown is not installed; WASM build skipped" >&2
fi

if command -v maturin >/dev/null 2>&1; then
    echo "==> Python bindings"
    (cd bindings/python && maturin build --out ../../dist)
else
    echo "warning: maturin is not installed; Python bindings build skipped" >&2
fi

echo "==> local gate passed"
