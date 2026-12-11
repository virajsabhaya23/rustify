#!/usr/bin/env python3
"""Regenerate `crates/statforge/tests/golden/glm_reference.json`.

The reference values come from `statsmodels.GLM(...).fit()`, not from
`statforge`. The observations are rebuilt with the same 64-bit LCG the Rust test
uses (`lattice` below), so both sides see bit-identical predictors; the response
is drawn from the same stream, which keeps the logit non-separable (a
deterministic boundary would be quasi-separated, and statsmodels' standard
errors are then unstable).

Run in the benchmark virtualenv:

    .venv-bench/bin/python scripts/glm_reference.py

It prints the JSON fixture and the `BINOMIAL_Y` literal the regression test
embeds, plus the conditioning of `X'WX` and how far statsmodels' own `bse` is
from a direct inverse (its IRLS whiteners lag the reported coefficients).
"""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path
from typing import Any

import numpy as np
import statsmodels.api as sm

ROOT = Path(__file__).resolve().parent.parent
FIXTURE = ROOT / "crates" / "statforge" / "tests" / "golden" / "glm_reference.json"
MASK = (1 << 64) - 1
MULTIPLIER = 6_364_136_223_846_793_005


class Lcg:
    def __init__(self, seed: int) -> None:
        self.state = seed

    def next(self) -> float:
        self.state = (self.state * MULTIPLIER + 1) & MASK
        return (self.state >> 11) / float(1 << 53)


def binomial_data() -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    rng = Lcg(11)
    rows = 200
    x1 = np.empty(rows)
    x2 = np.empty(rows)
    y = np.empty(rows)
    margin = 1.0
    for i in range(rows):
        x1[i] = rng.next() * 4.0 - 2.0
        x2[i] = rng.next() * 4.0 - 2.0
        score = -0.4 + 0.9 * x1[i] - 0.6 * x2[i]
        probability = 1.0 / (1.0 + math.exp(-score))
        draw = rng.next()
        margin = min(margin, abs(draw - probability))
        y[i] = 1.0 if draw < probability else 0.0
    print(f"# closest draw to its probability: {margin:.3e} (want > 1e-9)")
    return x1, x2, y


def poisson_data() -> tuple[np.ndarray, np.ndarray]:
    x = np.array([i * 0.5 for i in range(40)])
    y = np.array([float((i * 7) % 5) for i in range(40)])
    return x, y


def gamma_data() -> tuple[np.ndarray, np.ndarray]:
    x = np.array([i * 0.25 for i in range(60)])
    y = np.array([math.exp(0.3 + 0.1 * v) * (1.0 + 0.2 * ((i * 7) % 5)) for i, v in enumerate(x)])
    return x, y


def note(message: str) -> None:
    """Diagnostics go to stderr, so stdout stays a clean JSON document."""
    print(message, file=sys.stderr)


def direct_se(x: np.ndarray, weight: np.ndarray) -> np.ndarray:
    """`sqrt(diag(inv(X'WX)))`, computed without statsmodels."""
    cross = (x * weight[:, None]).T @ x
    return np.sqrt(np.diag(np.linalg.inv(cross)))


def se_report(
    name: str, x: np.ndarray, y: np.ndarray, family, weight_of
) -> tuple[Any, np.ndarray]:
    """Fit one family and return its result with the scale-free standard errors."""
    result = sm.GLM(y, x, family=family).fit()
    weight = weight_of(result.fittedvalues)
    direct = direct_se(x, weight)
    scaled = direct * math.sqrt(result.scale)
    note(f"# {name}: cond(X'WX) = {np.linalg.cond((x * weight[:, None]).T @ x):.4g}")
    note(f"# {name}: scale {float(result.scale):.17e}")
    note(f"# {name}: statsmodels bse vs sqrt(scale) * inv(X'WX) at its own mu:")
    for j, value in enumerate(result.bse):
        note(f"#   [{j}] {abs(value - scaled[j]) / scaled[j]:.3e}")
    note(f"# {name}: params = {[repr(float(v)) for v in result.params]}")
    return result, direct


def build() -> tuple[dict[str, float], list[int]]:
    x1, x2, y = binomial_data()
    exog = sm.add_constant(np.column_stack([x1, x2]))
    binomial, _ = se_report(
        "binomial", exog, y, sm.families.Binomial(), lambda mu: mu * (1.0 - mu)
    )

    px, py = poisson_data()
    pexog = sm.add_constant(px)
    poisson, _ = se_report("poisson", pexog, py, sm.families.Poisson(), lambda mu: mu)

    gx, gy = gamma_data()
    gexog = sm.add_constant(gx)
    # Every Gamma IRLS weight is `1 / (V(mu) (deta/dmu)^2) = 1`, so the
    # scale-free covariance is exactly `inv(X'X)` and the reported `bse` is that
    # inverse times the square root of the Pearson dispersion. `statforge`
    # applies the same factor, so the fixture records `bse` and `scale`.
    gamma, _ = se_report(
        "gamma",
        gexog,
        gy,
        sm.families.Gamma(sm.families.links.Log()),
        lambda mu: np.ones_like(mu),
    )

    fixture = {
        "binomial_intercept": float(binomial.params[0]),
        "binomial_x1": float(binomial.params[1]),
        "binomial_x2": float(binomial.params[2]),
        "binomial_se_intercept": float(binomial.bse[0]),
        "binomial_se_x1": float(binomial.bse[1]),
        "binomial_se_x2": float(binomial.bse[2]),
        "binomial_deviance": float(binomial.deviance),
        "binomial_null_deviance": float(binomial.null_deviance),
        "binomial_loglik": float(binomial.llf),
        "binomial_aic": float(binomial.aic),
        "poisson_intercept": float(poisson.params[0]),
        "poisson_x": float(poisson.params[1]),
        "poisson_se_intercept": float(poisson.bse[0]),
        "poisson_se_x": float(poisson.bse[1]),
        "poisson_deviance": float(poisson.deviance),
        "poisson_loglik": float(poisson.llf),
        "gamma_intercept": float(gamma.params[0]),
        "gamma_x": float(gamma.params[1]),
        "gamma_se_intercept": float(gamma.bse[0]),
        "gamma_se_x": float(gamma.bse[1]),
        "gamma_scale": float(gamma.scale),
        "gamma_p_intercept": float(gamma.pvalues[0]),
        "gamma_p_x": float(gamma.pvalues[1]),
        "gamma_deviance": float(gamma.deviance),
        "gamma_loglik": float(gamma.llf),
    }
    note(f"# iterations: binomial {binomial.fit_history['iteration']}, "
         f"poisson {poisson.fit_history['iteration']}, "
         f"gamma {gamma.fit_history['iteration']}")
    return fixture, [int(v) for v in y]


def main() -> int:
    fixture, response = build()
    if "--check" in sys.argv[1:]:
        committed = json.loads(FIXTURE.read_text(encoding="utf-8"))
        # A different BLAS or statsmodels patch release moves these values in the
        # last few bits, so the guard is a tolerance, not bit equality. 1e-10 is
        # orders below the 4.3e-7 `bse` lag the fixture documents.
        worst = 0.0
        stale = []
        for key in sorted(set(committed) | set(fixture)):
            if key not in committed or key not in fixture:
                stale.append((key, committed.get(key), fixture.get(key), math.inf))
                continue
            # A NaN compares false against every threshold, so it has to be
            # rejected before the subtraction, not after.
            if not (math.isfinite(committed[key]) and math.isfinite(fixture[key])):
                stale.append((key, committed[key], fixture[key], math.inf))
                continue
            # True relative error, so a tiny tail probability cannot hide
            # behind an absolute floor.
            denominator = abs(committed[key])
            if denominator == 0.0:
                difference = 0.0 if fixture[key] == 0.0 else math.inf
            else:
                difference = abs(committed[key] - fixture[key]) / denominator
            worst = max(worst, difference)
            if difference > 1e-10:
                stale.append((key, committed[key], fixture[key], difference))
        if stale:
            for key, want, got, difference in stale:
                note(f"{key}: committed {want!r} vs generated {got!r} ({difference:.3e})")
            note(f"{FIXTURE} is stale: regenerate it with scripts/glm_reference.py")
            return 1
        note(f"ok: {len(fixture)} reference values within 1e-10 of {FIXTURE.name} "
             f"(worst {worst:.1e})")
        return 0
    print(json.dumps(fixture, indent=2))
    print("const BINOMIAL_Y: [u8; 200] = [")
    for start in range(0, 200, 32):
        print("    " + ", ".join(str(v) for v in response[start : start + 32]) + ",")
    print("];")
    note(f"# length check: {len(response)} rows; {sum(response)} ones")
    return 0


if __name__ == "__main__":
    sys.exit(main())
