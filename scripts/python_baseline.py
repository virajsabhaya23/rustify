#!/usr/bin/env python3
"""Python baselines for the rustify benchmark table.

Every workload mirrors `crates/benchcmp/src/main.rs`. Run in the benchmark
virtualenv:

    .venv-bench/bin/python scripts/python_baseline.py

Output: one `name<TAB>nanoseconds` line per workload on stdout.
"""

from __future__ import annotations

import math
import time
from pathlib import Path
from typing import Callable

import numpy as np

ROOT = Path(__file__).resolve().parent.parent


def best_of(samples: int, iters: int, fn: Callable[[], None]) -> float:
    """Return the best mean nanoseconds-per-op over `samples` runs."""
    best = float("inf")
    for _ in range(samples):
        start = time.perf_counter()
        for _ in range(iters):
            fn()
        elapsed = time.perf_counter() - start
        best = min(best, elapsed * 1e9 / iters)
    return best


def main() -> None:
    rows: list[tuple[str, float]] = []

    n = 100_000
    xs = np.arange(n) * 0.001
    ys = np.sin(xs * 7.0) * np.sqrt(xs) + 0.1 * np.cos(xs * 40.0)

    import matplotlib

    matplotlib.use("Agg")
    import matplotlib.pyplot as plt

    def svg_100k() -> None:
        fig, ax = plt.subplots(figsize=(6.0, 4.0))
        ax.plot(xs, ys, linewidth=1.0, label="signal")
        fig.savefig("/tmp/rustify-bench.svg", format="svg")
        plt.close(fig)

    rows.append(("matplotlib.svg_100k_line", best_of(3, 3, svg_100k)))

    def pdf_100k() -> None:
        fig, ax = plt.subplots(figsize=(6.0, 4.0))
        ax.plot(xs, ys, linewidth=1.0)
        fig.savefig("/tmp/rustify-bench.pdf", format="pdf")
        plt.close(fig)

    rows.append(("matplotlib.pdf_100k_line", best_of(3, 3, pdf_100k)))

    sx = np.arange(10_000) * 0.01
    sy = np.sin(sx)

    def svg_scatter() -> None:
        fig, ax = plt.subplots(figsize=(6.0, 4.0))
        ax.scatter(sx, sy)
        fig.savefig("/tmp/rustify-bench-scatter.svg", format="svg")
        plt.close(fig)

    rows.append(("matplotlib.svg_10k_scatter", best_of(3, 3, svg_scatter)))

    from scipy import integrate, interpolate

    gauss = lambda x: math.exp(-x * x)  # noqa: E731
    rows.append(
        (
            "scipy.quad_gaussian",
            best_of(3, 200, lambda: integrate.quad(gauss, 0, np.inf)[0]),
        )
    )

    spline_x = np.linspace(0.0, 1.0, 1_000)
    spline_y = np.sin(spline_x)
    rows.append(
        (
            "scipy.spline_build_1k",
            best_of(3, 20, lambda: interpolate.CubicSpline(spline_x, spline_y)),
        )
    )
    spline = interpolate.CubicSpline(spline_x, spline_y)
    qs = np.linspace(0.0, 1.0, 10_000)
    rows.append(("scipy.spline_eval_10k", best_of(3, 50, lambda: spline(qs))))

    gamma_values = np.arange(1, 1_000_001) * 0.001 + 0.5

    def scalar_lgamma() -> None:
        total = 0.0
        for value in gamma_values:
            total += math.lgamma(value)
        return None

    # One operation = one lgamma call, so divide the 1e6-call run by 1e6.
    rows.append(("scipy.ln_gamma_1m_scalar", best_of(3, 1, scalar_lgamma) / 1e6))

    def vector_gammaln() -> None:
        from scipy.special import gammaln

        gammaln(gamma_values)

    rows.append(("scipy.gammaln_1m_vector", best_of(3, 3, vector_gammaln)))

    def ode() -> None:
        integrate.solve_ivp(
            lambda _t, y: [-0.5 * y[0]],
            (0.0, 10.0),
            [1.0],
            rtol=1e-8,
            atol=1e-10,
        )

    rows.append(("scipy.solve_ivp", best_of(3, 20, ode)))

    # ---------- statsmodels ----------
    import pandas as pd
    import statsmodels.api as sm
    import statsmodels.formula.api as smf

    rng = np.random.default_rng(7)
    n_rows, n_cols = 100_000, 10
    data = {f"x{i}": rng.random(n_rows) * 10.0 for i in range(n_cols)}
    frame = pd.DataFrame(data)
    frame["y"] = sum((i + 1) * 0.1 * frame[f"x{i}"] for i in range(n_cols)) + rng.normal(
        0, 0.1, n_rows
    )
    formula = "y ~ " + " + ".join(f"x{i}" for i in range(n_cols))

    rows.append(("statsmodels.ols_100k_x10", best_of(3, 1, lambda: smf.ols(formula, data=frame).fit())))

    # get_robustcov_results caches the covariance on the results instance, so
    # timing repeated calls would measure a dict lookup. Give each sample its
    # own fitted model and fit outside the timed region.
    hc3_models = [smf.ols(formula, data=frame).fit() for _ in range(5)]
    hc3_ns = float("inf")
    for model in hc3_models:
        start = time.perf_counter()
        robust = model.get_robustcov_results(cov_type="HC3")
        hc3_ns = min(hc3_ns, (time.perf_counter() - start) * 1e9)
        assert robust.bse[0] > 0.0
    rows.append(("statsmodels.hc3_100k_x10", hc3_ns))

    # ---------- scikit-learn ----------
    from sklearn.ensemble import RandomForestClassifier
    from sklearn.metrics import roc_auc_score
    from sklearn.preprocessing import StandardScaler

    X = rng.random((100_000, 20)) * 10.0
    rows.append(
        (
            "sklearn.scaler_100k_x20",
            best_of(3, 1, lambda: StandardScaler().fit_transform(X)),
        )
    )

    labels = (rng.random(1_000_000) < 0.3).astype(int)
    scores = np.where(labels == 1, 0.6 + 0.4 * rng.random(1_000_000), 0.4 * rng.random(1_000_000))
    rows.append(("sklearn.roc_auc_1m", best_of(3, 3, lambda: roc_auc_score(labels, scores))))

    rf_rows, rf_cols = 5_000, 20
    rf_X = rng.random((rf_rows, rf_cols)) * 4.0 - 2.0
    rf_signal = sum(rf_X[:, c] * (c + 1) for c in range(5))
    rf_y = (rf_signal > 0).astype(int)
    rows.append(
        (
            "sklearn.rf50_5k_x20",
            best_of(
                3,
                2,
                lambda: RandomForestClassifier(
                    n_estimators=50, n_jobs=1, random_state=0
                ).fit(rf_X, rf_y),
            ),
        )
    )

    # ---------- GLM: the same bytes benchcmp fits ----------
    # This section comes last because it reads the fixture `benchcmp` wrote
    # instead of drawing from `rng`: every row above must keep generating the
    # data it was recorded on, and a draw here or there would shift all of it.
    logit_path = ROOT / "target" / "benchcmp-logit.csv"
    if not logit_path.exists():
        raise SystemExit(
            f"{logit_path} is missing: run `cargo run --release -p benchcmp` first "
            "so both sides fit the same GLM data"
        )
    logit_frame = pd.read_csv(logit_path)
    rows.append(
        (
            "statsmodels.logit_100k_x10",
            best_of(
                3,
                1,
                lambda: smf.glm(
                    formula, data=logit_frame, family=sm.families.Binomial()
                ).fit(),
            ),
        )
    )

    for name, ns in rows:
        print(f"{name}\t{ns:.1f}")


if __name__ == "__main__":
    main()
