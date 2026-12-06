#!/usr/bin/env python3
"""Baseline timings for the Python equivalents of the `numforge` kernels.

The design doc compares against SciPy, so the numbers have to come from SciPy on
the same machine. Run this inside a virtualenv that has `numpy` and `scipy`:

    python -m venv .venv-bench
    .venv-bench/bin/pip install numpy scipy
    .venv-bench/bin/python crates/numforge/scripts/python_baseline.py

Each line prints nanoseconds per operation so it can be compared directly with
the criterion output of `cargo bench -p numforge`.
"""

import time

import numpy as np
from scipy import integrate, interpolate, optimize, special


def timeit(label, fn, repeat=3):
    best = float("inf")
    for _ in range(repeat):
        start = time.perf_counter()
        fn()
        best = min(best, time.perf_counter() - start)
    return label, best


def main():
    xs = np.linspace(0.5, 1.5, 10_000)

    def gammaln():
        for x in xs:
            special.gammaln(x)

    def gammaln_vec():
        special.gammaln(xs)

    def quads():
        for _ in range(100):
            integrate.quad(lambda x: np.exp(-x * x), 0.0, 10.0, epsabs=1e-14, epsrel=1e-12)

    grid = np.linspace(0.0, 1.0, 1_000)
    values = np.sin(3.0 * grid)

    def spline_build():
        for _ in range(10):
            interpolate.CubicSpline(grid, values)

    spline = interpolate.CubicSpline(grid, values)
    queries = np.linspace(0.0, 0.999, 10_000)

    def spline_eval():
        spline(queries)

    def solve_ivp():
        integrate.solve_ivp(
            lambda t, y: [y[1], -y[0]], (0.0, 20.0), [1.0, 0.0], rtol=1e-8, atol=1e-10
        )

    def brentq():
        for _ in range(1000):
            optimize.brentq(lambda x: np.cos(x) - x, 0.0, 1.0)

    rows = [
        timeit("scipy.special.gammaln (per call, Python loop, 10k)", gammaln),
        timeit("scipy.special.gammaln (vectorised, 10k)", gammaln_vec),
        timeit("scipy.integrate.quad (100 calls)", quads),
        timeit("scipy CubicSpline build (10x 1k points)", spline_build),
        timeit("scipy CubicSpline eval (10k)", spline_eval),
        timeit("scipy solve_ivp RK45 (harmonic oscillator, 20 s)", solve_ivp),
        timeit("scipy.optimize.brentq (1000 calls)", brentq),
    ]

    print(f"{'benchmark':52s} {'total':>10s} {'per op':>10s}")
    for label, seconds in rows:
        per_op = seconds
        if "10k" in label:
            per_op = seconds / 10_000
        elif "100 calls" in label:
            per_op = seconds / 100
        elif "10x" in label:
            per_op = seconds / 10
        elif "1000 calls" in label:
            per_op = seconds / 1000
        print(f"{label:52s} {seconds * 1e3:9.2f}ms {per_op * 1e9:9.1f}ns")


if __name__ == "__main__":
    main()
