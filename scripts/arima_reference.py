#!/usr/bin/env python3
"""Regenerate `crates/statforge/tests/golden/arima_reference.json`.

Two independent oracles:

1. `statsmodels.tsa.arima.model.ARIMA` fits five models on deterministic series
   built from the same 64-bit LCG as the Rust test. The series use uniform
   innovations only, so Python and Rust generate bit-identical data without a
   libm-dependent normal draw. The recorded values are the coefficients,
   `cov_type="approx"` standard errors (observed information, the quantity
   `statforge` reports), `llf`, `AIC`, `sigma2` and four forecast means.
2. A dense Toeplitz exact likelihood, built from a truncated ARMA impulse
   response and evaluated in NumPy, at fixed coefficients for four short
   models. This part does not use statsmodels at all.

Run in the benchmark virtualenv:

    .venv-bench/bin/python scripts/arima_reference.py

`--check` regenerates the values and compares them with the committed fixture
(1e-6 relative for the fits, 1e-9 for the fixed likelihoods, 1e-12 for the data
checksums). CI uses that mode.
"""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path

import numpy as np
import statsmodels.api as sm

ROOT = Path(__file__).resolve().parent.parent
FIXTURE = ROOT / "crates" / "statforge" / "tests" / "golden" / "arima_reference.json"
MASK = (1 << 64) - 1
MULTIPLIER = 6_364_136_223_846_793_005


class Lcg:
    """The 64-bit LCG used by `scripts/glm_reference.py` and the Rust tests."""

    def __init__(self, seed: int) -> None:
        self.state = seed

    def next(self) -> float:
        self.state = (self.state * MULTIPLIER + 1) & MASK
        return (self.state >> 11) / float(1 << 53)


def ar1(n: int = 300, seed: int = 20_261_209) -> list[float]:
    rng = Lcg(seed)
    out: list[float] = []
    previous = 2.0
    for _ in range(n):
        previous = 2.0 + 0.7 * (previous - 2.0) + 2.0 * (rng.next() - 0.5)
        out.append(previous)
    return out


def ma2(n: int = 300, seed: int = 20_261_210) -> list[float]:
    rng = Lcg(seed)
    out: list[float] = []
    first = 0.0
    second = 0.0
    for _ in range(n):
        error = 2.0 * (rng.next() - 0.5)
        out.append(2.0 + error + 0.6 * first + 0.35 * second)
        second, first = first, error
    return out


def arma21(n: int = 350, seed: int = 20_261_211) -> list[float]:
    rng = Lcg(seed)
    out: list[float] = []
    lag1 = 0.0
    lag2 = 0.0
    error1 = 0.0
    for _ in range(n):
        error = 2.0 * (rng.next() - 0.5)
        value = 0.5 + 0.6 * lag1 - 0.2 * lag2 + error + 0.4 * error1
        out.append(value)
        error1 = error
        lag2, lag1 = lag1, value
    return out


def walk(n: int = 250, seed: int = 20_261_212) -> list[float]:
    rng = Lcg(seed)
    out: list[float] = []
    previous = 100.0
    for _ in range(n):
        previous = previous + 0.3 + 2.0 * (rng.next() - 0.5)
        out.append(previous)
    return out


SHORT = [0.3, -0.2, 1.1, 0.7, -0.4, 0.9, 0.1, -1.2, 0.5, 0.8, -0.3, 0.2]

DATASETS = {
    "ar1": ar1(),
    "ma2": ma2(),
    "arma21": arma21(),
    "walk": walk(),
}

FITS = [
    ("ar1", "ar1", (1, 0, 0), "c"),
    ("ma2", "ma2", (0, 0, 2), "c"),
    ("arma21", "arma21", (2, 0, 1), "c"),
    ("ari1", "walk", (1, 1, 0), "t"),
    ("ima1", "walk", (0, 1, 1), "t"),
]

FIXED = [
    ("ar1", 0.4, [0.5], []),
    ("ma1", -0.2, [], [0.45]),
    ("ma2", 0.1, [], [0.5, -0.3]),
    ("arma21", 0.4, [0.5, -0.2], [0.3]),
]


def autocovariance(ar: list[float], ma: list[float], lag_max: int) -> np.ndarray:
    """ARMA autocovariances from a truncated impulse response."""
    terms = 4_000
    psi = np.zeros(terms)
    psi[0] = 1.0
    for j in range(1, terms):
        value = 0.0
        for i in range(1, len(ar) + 1):
            if j - i >= 0:
                value += ar[i - 1] * psi[j - i]
        if 1 <= j <= len(ma):
            value += ma[j - 1]
        psi[j] = value
    return np.array([np.sum(psi[: terms - k] * psi[k:]) for k in range(lag_max + 1)])


def toeplitz_loglik(
    y: list[float], mu: float, ar: list[float], ma: list[float]
) -> tuple[float, float]:
    """Independent exact Gaussian likelihood of a stationary ARMA with unit noise."""
    values = np.asarray(y, dtype=float)
    n = len(values)
    gamma = autocovariance(ar, ma, n - 1)
    index = np.arange(n)
    covariance = gamma[np.abs(index[:, None] - index[None, :])]
    sign, log_det = np.linalg.slogdet(covariance)
    if sign <= 0:
        raise ValueError("Toeplitz covariance is not positive definite")
    centered = values - mu
    quadratic = float(centered @ np.linalg.solve(covariance, centered))
    sigma2 = quadratic / n
    loglik = -0.5 * (
        n * math.log(2.0 * math.pi) + log_det + n * math.log(sigma2) + n
    )
    return loglik, sigma2


def build() -> dict:
    datasets = {}
    for name, series in DATASETS.items():
        datasets[name] = {
            "n": len(series),
            "first": series[0],
            "last": series[-1],
            "sum": sum(series),
        }

    fits = {}
    for label, dataset, order, trend in FITS:
        series = DATASETS[dataset]
        model = sm.tsa.arima.ARIMA(series, order=order, trend=trend)
        fit = model.fit()
        covariance = model.fit(cov_type="approx")
        forecast = [float(v) for v in fit.get_forecast(4).predicted_mean]
        fits[label] = {
            "order": list(order),
            "trend": trend,
            "param_names": list(fit.param_names),
            "params": [float(v) for v in fit.params],
            "se": [float(v) for v in covariance.bse],
            "loglik": float(fit.llf),
            "aic": float(fit.aic),
            "sigma2": float(fit.params[-1]),
            "forecast": forecast,
            "nobs": int(fit.nobs),
        }

    fixed = []
    for name, mu, ar, ma in FIXED:
        loglik, sigma2 = toeplitz_loglik(SHORT, mu, ar, ma)
        fixed.append(
            {
                "name": name,
                "y": SHORT,
                "mu": mu,
                "ar": ar,
                "ma": ma,
                "loglik": loglik,
                "sigma2": sigma2,
            }
        )

    return {
        "statsmodels_version": sm.__version__,
        "numpy_version": np.__version__,
        "datasets": datasets,
        "fits": fits,
        "fixed_likelihoods": fixed,
    }


def leaves(value, prefix: str = ""):
    if isinstance(value, dict):
        for key in value:
            yield from leaves(value[key], f"{prefix}.{key}" if prefix else key)
    elif isinstance(value, list):
        for index, item in enumerate(value):
            yield from leaves(item, f"{prefix}[{index}]")
    else:
        yield prefix, value


def tolerance(path: str) -> float:
    if path.startswith("fixed_likelihoods"):
        return 1e-9
    if path.startswith("fits"):
        return 1e-6
    if path.startswith("datasets"):
        return 1e-12
    return 0.0


def check(generated: dict) -> int:
    committed = json.loads(FIXTURE.read_text(encoding="utf-8"))
    stale = []
    committed_leaves = dict(leaves(committed))
    generated_leaves = dict(leaves(generated))
    for key in sorted(set(committed_leaves) | set(generated_leaves)):
        want = committed_leaves.get(key)
        got = generated_leaves.get(key)
        if want is None or got is None:
            stale.append((key, want, got, math.inf))
            continue
        if isinstance(want, str) or isinstance(got, str):
            if want != got:
                stale.append((key, want, got, math.inf))
            continue
        if not (math.isfinite(want) and math.isfinite(got)):
            stale.append((key, want, got, math.inf))
            continue
        difference = abs(want - got) / max(abs(want), 1e-12)
        if difference > tolerance(key):
            stale.append((key, want, got, difference))
    if stale:
        for key, want, got, difference in stale[:20]:
            print(
                f"{key}: committed {want!r} vs generated {got!r} ({difference:.3e})",
                file=sys.stderr,
            )
        print(f"{FIXTURE} is stale: regenerate it with scripts/arima_reference.py", file=sys.stderr)
        return 1
    print(
        f"ok: {len(committed_leaves)} values within tolerance of {FIXTURE.name}",
        file=sys.stderr,
    )
    return 0


def main() -> int:
    fixture = build()
    if "--check" in sys.argv[1:]:
        return check(fixture)
    FIXTURE.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {FIXTURE}", file=sys.stderr)
    for label, values in fixture["fits"].items():
        print(
            f"# {label}: llf {values['loglik']:.10f} params {values['params']}",
            file=sys.stderr,
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
