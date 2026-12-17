#!/usr/bin/env python3
"""Regenerate `crates/statforge/tests/golden/pvalue_reference.json`.

The 142 distribution values come from the SciPy distributions that statsmodels
0.15.0 uses for every t, F and chi-square tail (SciPy 1.18.1 on the benchmark
machine). Three more values go through statsmodels' own public tests, so the
fixture is not only the library statsmodels delegates to. Keys encode the
call: `t|df|statistic`, `f|d1|d2|statistic`, `chi2|df|statistic`, `norm|z`,
`tcrit|df`, plus `sm_t|df|statistic`, `sm_chi2|df|statistic` and
`sm_f|d1|d2|statistic`.

Run in the benchmark virtualenv from the repository root:

    .venv-bench/bin/python scripts/pvalue_reference.py
    .venv-bench/bin/python scripts/pvalue_reference.py --check
"""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path

import numpy as np
import scipy
import statsmodels
import statsmodels.api as sm
from scipy import stats
from statsmodels.stats.anova import anova_lm
from statsmodels.stats.proportion import proportions_chisquare
from statsmodels.stats.weightstats import DescrStatsW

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


def encode_crosscheck(name: str, *args: float) -> str:
    """Key for statsmodels-computed arguments, stable across BLAS builds.

    An end-to-end statsmodels statistic can differ in the last bits between
    platforms, which would change a `.17g` key even though the p-value agrees
    to 1e-12. Twelve significant digits keep the case id stable; the Rust test
    recomputes the p-value from the key's arguments at 1e-10 relative.
    """
    return "|".join([name, *[format(float(value), ".12g") for value in args]])


def add_statsmodels_crosschecks(fixture: dict[str, float]) -> None:
    """Add three p-values computed by statsmodels end to end.

    A one-sample t test, a two-proportion chi-square test and a nested-model
    ANOVA F test all pass through statsmodels' public API; the Rust kernel is
    checked against the number statsmodels returns, not only against SciPy.
    """
    sample = np.array([2.1, 1.8, 2.5, 2.9, 2.2, 1.9, 3.1, 2.4])
    t_stat, p_value, df = DescrStatsW(sample).ttest_mean(0.0)
    fixture[encode_crosscheck("sm_t", float(df), float(t_stat))] = float(p_value)

    chi2_stat, p_value, _ = proportions_chisquare([18, 22], [40, 40])
    fixture[encode_crosscheck("sm_chi2", 1.0, float(chi2_stat))] = float(p_value)

    rng = np.random.default_rng(20261209)
    x1 = rng.normal(size=60)
    x2 = rng.normal(size=60)
    y = 1.0 + 0.4 * x1 + 0.8 * rng.normal(size=60)
    reduced = sm.OLS(y, sm.add_constant(x1)).fit()
    full = sm.OLS(y, sm.add_constant(np.column_stack([x1, x2]))).fit()
    row = anova_lm(reduced, full).iloc[-1]
    fixture[encode_crosscheck(
        "sm_f", float(row["df_diff"]), float(full.df_resid), float(row["F"])
    )] = float(row["Pr(>F)"])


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

    add_statsmodels_crosschecks(fixture)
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
    note(f"# {len(fixture)} p-values (142 SciPy distributions + 3 statsmodels tests)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
