#!/usr/bin/env python3
"""Regenerate `crates/statforge/tests/golden/contrasts_reference.json`.

The same four-level factor is fitted four times with
`statsmodels.formula.api.ols`, once per reduced-rank contrast coding. The
reference values come from statsmodels 0.15.0 / patsy 1.0.3, not from
`statforge`. The observations match the ones the Rust test builds, so the
fixture proves that the design matrices — including the polynomial basis —
agree with the encoder statsmodels uses.

Run in the benchmark virtualenv:

    .venv-bench/bin/python scripts/contrasts_reference.py

`--check` refits the models and diffs the committed values (1e-10 relative, so
a different BLAS is not a failure); CI uses that mode.
"""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path

import pandas as pd
import statsmodels.formula.api as smf

ROOT = Path(__file__).resolve().parent.parent
FIXTURE = ROOT / "crates" / "statforge" / "tests" / "golden" / "contrasts_reference.json"

# Five observations per level. The last level jumps, so the quadratic and cubic
# polynomial columns both carry signal instead of being zero on a straight line.
Y = [
    1.0, 2.0, 3.0, 4.0, 5.0,
    3.0, 4.0, 5.0, 6.0, 7.0,
    5.0, 6.0, 7.0, 8.0, 9.0,
    10.0, 11.0, 12.0, 13.0, 14.0,
]
GROUPS = ["a"] * 5 + ["b"] * 5 + ["c"] * 5 + ["d"] * 5
CASES = [
    ("treatment", "C(g)"),
    ("sum", "C(g, Sum)"),
    ("helmert", "C(g, Helmert)"),
    ("poly", "C(g, Poly)"),
]
# The Rust test hardcodes these names; assert them here too so a statsmodels
# rename fails this check instead of silently drifting away from the fixture.
EXPECTED_NAMES = {
    "treatment": ["Intercept", "C(g)[T.b]", "C(g)[T.c]", "C(g)[T.d]"],
    "sum": ["Intercept", "C(g, Sum)[S.a]", "C(g, Sum)[S.b]", "C(g, Sum)[S.c]"],
    "helmert": [
        "Intercept",
        "C(g, Helmert)[H.b]",
        "C(g, Helmert)[H.c]",
        "C(g, Helmert)[H.d]",
    ],
    "poly": [
        "Intercept",
        "C(g, Poly).Linear",
        "C(g, Poly).Quadratic",
        "C(g, Poly).Cubic",
    ],
}


def build() -> dict[str, float]:
    frame = pd.DataFrame(
        {
            "y": Y,
            "g": pd.Categorical(GROUPS, categories=["a", "b", "c", "d"]),
        }
    )
    fixture: dict[str, float] = {}
    for label, term in CASES:
        fit = smf.ols(f"y ~ {term}", frame).fit()
        names = list(fit.model.exog_names)
        if names != EXPECTED_NAMES[label]:
            raise SystemExit(
                f"{label}: statsmodels column names changed: {names} "
                f"(expected {EXPECTED_NAMES[label]})"
            )
        for kind, values in (("param", fit.params), ("se", fit.bse)):
            for index, value in enumerate(values):
                fixture[f"{label}_{kind}_{index}"] = float(value)
        fixture[f"{label}_r2"] = float(fit.rsquared)
        print(f"# {label}: {names}", file=sys.stderr)
    return fixture


def main() -> int:
    fixture = build()
    if "--check" in sys.argv[1:]:
        committed = json.loads(FIXTURE.read_text(encoding="utf-8"))
        worst = 0.0
        stale = []
        for key in sorted(set(committed) | set(fixture)):
            if key not in committed or key not in fixture:
                stale.append((key, committed.get(key), fixture.get(key), math.inf))
                continue
            if not (math.isfinite(committed[key]) and math.isfinite(fixture[key])):
                stale.append((key, committed[key], fixture[key], math.inf))
                continue
            difference = abs(committed[key] - fixture[key]) / max(abs(committed[key]), 1e-12)
            worst = max(worst, difference)
            if difference > 1e-10:
                stale.append((key, committed[key], fixture[key], difference))
        if stale:
            for key, want, got, difference in stale:
                print(f"{key}: committed {want!r} vs generated {got!r} ({difference:.3e})", file=sys.stderr)
            print(
                f"{FIXTURE} is stale: regenerate it with scripts/contrasts_reference.py",
                file=sys.stderr,
            )
            return 1
        print(
            f"ok: {len(fixture)} reference values within 1e-10 of {FIXTURE.name} "
            f"(worst {worst:.1e})",
            file=sys.stderr,
        )
        return 0
    print(json.dumps(fixture, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
