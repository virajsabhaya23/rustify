#!/usr/bin/env python3
"""Regenerate `crates/statforge/tests/golden/pvalue_reference.json`.

The reference values come from the SciPy distributions that statsmodels 0.15.0
uses for every t, F and chi-square tail (SciPy 1.18.1 on the benchmark
machine). Keys encode the call: `t|df|statistic`, `f|d1|d2|statistic`,
`chi2|df|statistic`, `norm|z`, `tcrit|df`.

Run in the benchmark virtualenv from the repository root:

    .venv-bench/bin/python scripts/pvalue_reference.py
    .venv-bench/bin/python scripts/pvalue_reference.py --check
"""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path

import scipy
import statsmodels
from scipy import stats

ROOT = Path(__file__).resolve().parent.parent
FIXTURE = ROOT / "crates" / "statforge" / "tests" / "golden" / "pvalue_reference.json"


def note(message: str) -> None:
    """Diagnostics go to stderr, so stdout stays a clean JSON document."""
    print(message, file=sys.stderr)


def encode(name: str, *args: float) -> str:
    """Key with every argument at full f64 precision.

    `:g` rounds to six significant digits by default, and `chi2|10|3.84146`
    silently changed the statistic by 1e-6 when a test parsed the key back.
    """
    return "|".join([name, *[format(float(value), ".17g") for value in args]])


def build() -> dict[str, float]:
    fixture: dict[str, float] = {}

    # Include a fractional df (Welch tests) and 1e6 (the largest df before the
    # normal-limit branch), with both moderate and extreme statistics.
    for df in [1.0, 2.5, 5.0, 10.0, 30.0, 100.0, 1e6]:
        for t in [0.0, 0.5, 1.0, 2.0, 3.0, 5.0, 10.0, 20.0]:
            fixture[encode("t", df, t)] = float(2.0 * stats.t.sf(abs(t), df))

    for d1, d2 in [(1.0, 1.0), (2.0, 10.0), (3.0, 20.0), (5.0, 100.0), (10.0, 5.0)]:
        for f in [0.0, 0.1, 1.0, 2.0, 5.0, 10.0, 50.0]:
            fixture[encode("f", d1, d2, f)] = float(stats.f.sf(f, d1, d2))

    for df in [1.0, 2.0, 5.0, 10.0, 100.0]:
        for x in [0.0, 0.1, 1.0, 3.841459, 10.0, 50.0, 100.0]:
            fixture[encode("chi2", df, x)] = float(stats.chi2.sf(x, df))

    for z in [0.0, 0.5, 1.0, 1.96, 3.0, 5.0, 10.0, 20.0, 37.0]:
        fixture[encode("norm", z)] = float(2.0 * stats.norm.sf(z))

    for df in [1.0, 2.0, 5.0, 10.0, 30.0, 100.0, 1e6]:
        fixture[encode("tcrit", df)] = float(stats.t.ppf(0.975, df))

    return fixture


def main() -> int:
    fixture = build()
    note(f"# statsmodels {statsmodels.__version__}, SciPy {scipy.__version__}")
    if "--check" in sys.argv[1:]:
        committed = json.loads(FIXTURE.read_text(encoding="utf-8"))
        worst = 0.0
        stale = []
        for key in sorted(set(committed) | set(fixture)):
            if key not in committed or key not in fixture:
                stale.append((key, committed.get(key), fixture.get(key), math.inf))
                continue
            difference = abs(committed[key] - fixture[key]) / max(abs(fixture[key]), 1e-300)
            worst = max(worst, difference)
            if difference > 1e-12:
                stale.append((key, committed[key], fixture[key], difference))
        if stale:
            for key, want, got, difference in stale:
                note(f"{key}: committed {want!r} vs generated {got!r} ({difference:.3e})")
            note(f"{FIXTURE} is stale: regenerate it with scripts/pvalue_reference.py")
            return 1
        note(
            f"ok: {len(fixture)} reference p-values within 1e-12 of {FIXTURE.name} "
            f"(worst {worst:.1e})"
        )
        return 0
    print(json.dumps(fixture, indent=2, sort_keys=True))
    note(f"# {len(fixture)} p-values")
    return 0


if __name__ == "__main__":
    sys.exit(main())
