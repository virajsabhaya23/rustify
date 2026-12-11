#!/usr/bin/env bash
# Local quality gate. GitHub Actions is removed; run this before a commit.
# With --strict, a missing optional tool is an error instead of a warning.
set -euo pipefail
cd "$(dirname "$0")/.."

strict=0
if [ "${1:-}" = "--strict" ]; then
    strict=1
elif [ -n "${1:-}" ]; then
    echo "usage: $0 [--strict]" >&2
    exit 2
fi

skip() {
    echo "warning: $2; $1 skipped" >&2
    if [ "$strict" -eq 1 ]; then
        echo "error: --strict requires $1" >&2
        exit 1
    fi
}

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
    echo "==> reference fixtures"
    .venv-bench/bin/python scripts/glm_reference.py --check
    .venv-bench/bin/python scripts/contrasts_reference.py --check
    .venv-bench/bin/python scripts/arima_reference.py --check
    .venv-bench/bin/python scripts/logtick_reference.py --check
    .venv-bench/bin/python scripts/mathtext_sqrt_reference.py --check
    .venv-bench/bin/python scripts/mathtext_delim_reference.py --check
    .venv-bench/bin/python scripts/violin_reference.py --check
    .venv-bench/bin/python scripts/hist2d_reference.py --check
    .venv-bench/bin/python scripts/stream_reference.py --check
    .venv-bench/bin/python scripts/pvalue_reference.py --check
    .venv-bench/bin/python scripts/linalg_reference.py --check
else
    skip "the reference fixture checks" ".venv-bench is missing"
fi

if command -v cargo-deny >/dev/null 2>&1; then
    echo "==> cargo deny"
    cargo deny check
else
    skip "the licence and advisory check" "cargo-deny is not installed"
fi

if rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown; then
    echo "==> wasm32 build"
    cargo build -p mathtext -p geoproj --target wasm32-unknown-unknown
else
    skip "the WASM build" "wasm32-unknown-unknown is not installed"
fi

if command -v maturin >/dev/null 2>&1; then
    echo "==> Python bindings"
    (cd bindings/python && maturin build --out ../../dist)
else
    skip "the Python bindings build" "maturin is not installed"
fi

echo "==> local gate passed"
