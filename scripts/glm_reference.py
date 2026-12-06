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

import numpy as np
import statsmodels.api as sm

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


def se_report(name: str, x: np.ndarray, y: np.ndarray, family, weight_of) -> None:
    result = sm.GLM(y, x, family=family).fit()
    mu = result.fittedvalues
    weight = weight_of(mu)
    cross = (x * weight[:, None]).T @ x
    direct = np.sqrt(np.diag(np.linalg.inv(cross)))
    print(f"# {name}: cond(X'WX) = {np.linalg.cond(cross):.4g}")
    print(f"# {name}: statsmodels bse vs direct inv(X'WX) at its own mu:")
    for j, value in enumerate(result.bse):
        print(f"#   [{j}] {abs(value - direct[j]) / direct[j]:.3e}")
    print(f"# {name}: params = {[repr(float(v)) for v in result.params]}")


def main() -> None:
    x1, x2, y = binomial_data()
    exog = sm.add_constant(np.column_stack([x1, x2]))
    binomial = sm.GLM(y, exog, family=sm.families.Binomial()).fit()
    se_report("binomial", exog, y, sm.families.Binomial(), lambda mu: mu * (1.0 - mu))

    px, py = poisson_data()
    pexog = sm.add_constant(px)
    poisson = sm.GLM(py, pexog, family=sm.families.Poisson()).fit()
    se_report("poisson", pexog, py, sm.families.Poisson(), lambda mu: mu)

    gx, gy = gamma_data()
    gexog = sm.add_constant(gx)
    gamma = sm.GLM(gy, gexog, family=sm.families.Gamma(sm.families.links.Log())).fit()
    # The Gamma weight is `1 / (V(mu) (deta/dmu)^2) = 1`. statsmodels multiplies
    # its covariance by the estimated dispersion; `statforge` reports the
    # scale-free covariance, so the fixture records `bse / sqrt(scale)`.
    se_report("gamma", gexog, gy, sm.families.Gamma(sm.families.links.Log()),
              lambda mu: np.ones_like(mu))
    print(f"# gamma: statsmodels scale {gamma.scale:.17e} (ours is scale-free)")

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
        "gamma_se_intercept": float(gamma.bse[0]) / math.sqrt(gamma.scale),
        "gamma_se_x": float(gamma.bse[1]) / math.sqrt(gamma.scale),
        "gamma_deviance": float(gamma.deviance),
        "gamma_loglik": float(gamma.llf),
    }
    print(json.dumps(fixture, indent=2))
    print("# iterations: binomial", binomial.fit_history["iteration"],
          "poisson", poisson.fit_history["iteration"],
          "gamma", gamma.fit_history["iteration"])
    literals = ", ".join(str(int(v)) for v in y)
    print("const BINOMIAL_Y: [u8; 200] = [")
    for start in range(0, 200, 32):
        print("    " + ", ".join(str(int(v)) for v in y[start : start + 32]) + ",")
    print("];")
    print(f"# length check: {len(y)} rows; {int(y.sum())} ones")


if __name__ == "__main__":
    main()
