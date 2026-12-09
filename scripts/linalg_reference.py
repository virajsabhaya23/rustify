#!/usr/bin/env python3
"""Regenerate `crates/numforge/tests/golden/linalg.json`.

The reference values come from NumPy, not from `numforge`:
`np.linalg.cholesky` for the factor, `np.linalg.solve` (LU) for the solution
and `np.linalg.inv` for `L⁻¹`. The matrices are fixed and symmetric
positive-definite; the last case is a scaled Hilbert matrix, the worst
conditioning in the set.

Run in the benchmark virtualenv:

    .venv-bench/bin/python scripts/linalg_reference.py

The row layout is `[name, n, matrix, rhs, lower, solve, inverse_lower, tol]`,
with matrices flattened row-major. `--check` recomputes the fixture and
compares it with the committed file at 1e-12 relative, or absolutely below 1,
so a different BLAS or NumPy release does not turn a last-bit difference into
a failure. LAPACK leaves rounding noise in the upper triangle of `L` and of
`L⁻¹`; that noise is zeroed before the fixture is written, because the Rust
side never produces or compares it.
"""

from __future__ import annotations

import json
import math
import sys
from fractions import Fraction
from pathlib import Path
from typing import Any

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
FIXTURE = ROOT / "crates" / "numforge" / "tests" / "golden" / "linalg.json"


def case(
    name: str, matrix: list[list[float]], rhs: list[float], tol: float = 1e-13
) -> list[Any]:
    a = np.asarray(matrix, dtype=float)
    n = a.shape[0]
    assert a.shape == (n, n), f"{name}: matrix must be square"
    assert len(rhs) == n, f"{name}: right-hand side must have n entries"
    lower = np.linalg.cholesky(a)
    inverse = np.linalg.inv(lower)
    above = np.triu_indices(n, 1)
    lower[above] = 0.0
    inverse[above] = 0.0
    return [
        name,
        float(n),
        [float(value) for value in a.ravel()],
        [float(value) for value in rhs],
        [float(value) for value in lower.ravel()],
        [float(value) for value in np.linalg.solve(a, np.asarray(rhs, dtype=float))],
        [float(value) for value in inverse.ravel()],
        tol,
    ]


def hilbert(n: int) -> list[list[float]]:
    return [[float(Fraction(1, i + j + 1)) for j in range(n)] for i in range(n)]


def build() -> list[list[Any]]:
    return [
        case("spd_1", [[4.0]], [8.0]),
        case("spd_2", [[4.0, 2.0], [2.0, 3.0]], [1.0, 2.0]),
        case(
            "spd_3",
            [[4.0, 2.0, 0.5], [2.0, 5.0, 1.0], [0.5, 1.0, 3.0]],
            [1.0, 2.0, 3.0],
        ),
        case(
            "spd_5",
            [
                [10.0, 2.0, 1.0, 0.5, 0.25],
                [2.0, 8.0, 1.5, 0.75, 0.5],
                [1.0, 1.5, 6.0, 1.0, 0.75],
                [0.5, 0.75, 1.0, 5.0, 1.25],
                [0.25, 0.5, 0.75, 1.25, 4.0],
            ],
            [1.0, -1.0, 2.0, -2.0, 0.5],
        ),
        # cond ≈ 1.5e4. The factor, LU solve and triangular inverse each lose a
        # few digits, so this case gets a looser tolerance than the rest.
        case("hilbert_4", hilbert(4), [1.0, 1.0, 1.0, 1.0], tol=1e-10),
    ]


def numbers(value: Any) -> list[float]:
    if isinstance(value, list):
        out: list[float] = []
        for item in value:
            out.extend(numbers(item))
        return out
    return [float(value)]


def check(committed: list[list[Any]], generated: list[list[Any]]) -> int:
    if len(committed) != len(generated):
        print(
            f"{FIXTURE} has {len(committed)} cases, expected {len(generated)}",
            file=sys.stderr,
        )
        return 1
    worst = 0.0
    for want, got in zip(generated, committed):
        if want[0] != got[0]:
            print(f"case name {got[0]!r} != {want[0]!r}", file=sys.stderr)
            return 1
        if len(want) != len(got):
            print(f"{want[0]}: row has {len(got)} fields, expected {len(want)}", file=sys.stderr)
            return 1
        for field, (a, b) in enumerate(zip(want[2:7], got[2:7])):
            for left, right in zip(numbers(a), numbers(b)):
                if not (math.isfinite(left) and math.isfinite(right)):
                    print(f"{want[0]}[{field}]: non-finite value", file=sys.stderr)
                    return 1
                difference = abs(left - right) / max(abs(left), 1.0)
                worst = max(worst, difference)
                if difference > 1e-12:
                    print(
                        f"{want[0]}[{field}]: committed {right!r} vs generated {left!r} "
                        f"({difference:.3e})",
                        file=sys.stderr,
                    )
                    return 1
        if float(want[7]) != float(got[7]):
            print(f"{want[0]}: tolerance changed", file=sys.stderr)
            return 1
    print(
        f"ok: {len(generated)} linalg cases within 1e-12 of {FIXTURE.name} "
        f"(worst {worst:.1e})"
    )
    return 0


def main() -> int:
    generated = build()
    if "--check" in sys.argv[1:]:
        committed = json.loads(FIXTURE.read_text(encoding="utf-8"))
        return check(committed, generated)
    FIXTURE.write_text(json.dumps(generated, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {len(generated)} cases to {FIXTURE}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
