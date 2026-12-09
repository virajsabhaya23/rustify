#!/usr/bin/env python3
"""Regenerate the high-precision fixtures in `crates/numforge/tests/golden/`.

Reference values are computed with mpmath at 40 significant digits and rounded
to the nearest f64, so a Rust test compares against the best double-precision
value rather than a truncated decimal literal.

Usage:  python3 scripts/gen_fixtures.py      (run from `crates/numforge`)
"""

import json
import pathlib

import mpmath as mp

mp.mp.dps = 40

SPECIAL = []
DIST = []


def add(table, name, args, value, tol):
    table.append([name, *[float(a) for a in args], float(value), tol])


def sp(name, args, fn, tol=1e-13):
    add(SPECIAL, name, args, fn(*[mp.mpf(a) for a in args]), tol)


# --- gamma family -----------------------------------------------------------
# `ln_gamma` is ln|Gamma(x)| for negative x (the crate documents this convention),
# because Gamma(x) < 0 there and the real logarithm would be complex.
def log_abs_gamma(x):
    return mp.log(abs(mp.gamma(x)))


for x in [0.1, 0.5, 1.0, 1.5, 2.5, 7.3, 20.0, 150.0, -0.5, -2.3]:
    sp("ln_gamma", [x], log_abs_gamma)
for x in [0.5, 1.0, 3.7, -0.5, -1.5]:
    sp("gamma", [x], mp.gamma, 1e-12)
for x in [0.5, 1.0, 2.7, 10.0, -0.5]:
    sp("digamma", [x], mp.digamma)

for a, b in [(2.0, 3.0), (0.5, 0.5), (10.0, 0.7), (1.0e4, 0.5), (5.0e5, 0.5), (1.0e6, 1.0)]:
    sp("ln_beta", [a, b], lambda x, y: mp.log(mp.beta(x, y)))
    sp("beta", [a, b], mp.beta)

for a, b, x in [(2.0, 3.0, 0.37), (0.5, 0.5, 0.2), (10.0, 0.7, 0.9), (1.0, 1.0, 0.5)]:
    sp("betainc", [a, b, x], lambda aa, bb, xx: mp.betainc(aa, bb, 0, xx, regularized=True))
for a, b, x in [(2.0, 3.0, 0.5), (0.5, 0.5, 0.2), (5.0e5, 0.5, 0.9999)]:
    sp("betainc_q", [a, b, x], lambda aa, bb, xx: mp.betainc(aa, bb, xx, 1, regularized=True), 1e-12)

for a, x in [(1.0, 2.0), (2.5, 1.0), (10.0, 3.0), (0.5, 5.0), (3.0, 0.1)]:
    sp("gammainc_p", [a, x], lambda aa, xx: mp.gammainc(aa, 0, xx, regularized=True))
    sp("gammainc_q", [a, x], lambda aa, xx: mp.gammainc(aa, xx, mp.inf, regularized=True))

# --- error function ---------------------------------------------------------
for x in [0.1, 0.5, 1.0, 2.0, 3.0, 5.0, -1.3]:
    sp("erf", [x], mp.erf)
for x in [0.1, 0.25, 1.0, 2.0, 3.0, 5.0, 10.0, -1.3]:
    sp("erfc", [x], mp.erfc)

# --- Bessel -----------------------------------------------------------------
for x in [0.5, 1.0, 2.5, 5.0, 10.0]:
    sp("bessel_j0", [x], lambda v: mp.besselj(0, v), 2e-7)
for x in [0.5, 1.0, 2.5, 5.0, 10.0]:
    sp("bessel_j1", [x], lambda v: mp.besselj(1, v), 2e-7)
for n, x in [(2, 1.0), (3, 4.0), (5, 2.0)]:
    sp("bessel_jn", [n, x], lambda nn, vv: mp.besselj(int(nn), vv), 5e-7)
for x in [1.0, 2.5, 5.0, 10.0]:
    sp("bessel_y0", [x], lambda v: mp.bessely(0, v), 5e-7)
for x in [1.0, 2.5, 5.0, 10.0]:
    sp("bessel_y1", [x], lambda v: mp.bessely(1, v), 5e-7)

# --- zeta / Lambert W -------------------------------------------------------
for x in [2.0, 3.0, 4.0, 0.5, -1.0, -3.0, 10.0]:
    sp("zeta", [x], mp.zeta, 1e-12)
for x in [0.1, 1.0, 10.0, -0.2]:
    sp("lambert_w0", [x], lambda v: mp.lambertw(v, 0), 1e-14)
for x in [-0.05, -0.1, -0.3]:
    sp("lambert_wm1", [x], lambda v: mp.lambertw(v, -1), 1e-13)

# --- distributions (cdf) ----------------------------------------------------
def normal_cdf(mu, sigma, x):
    return mp.ncdf((x - mu) / sigma)


def student_cdf(v, x):
    v, x = mp.mpf(v), mp.mpf(x)
    tail = mp.betainc(v / 2, mp.mpf(1) / 2, 0, v / (v + x * x), regularized=True) / 2
    return tail if x <= 0 else 1 - tail


def chi2_cdf(k, x):
    return mp.gammainc(mp.mpf(k) / 2, 0, mp.mpf(x) / 2, regularized=True)


def gamma_cdf(a, b, x):
    return mp.gammainc(a, 0, b * x, regularized=True)


def beta_cdf(a, b, x):
    return mp.betainc(a, b, 0, x, regularized=True)


def poisson_cdf(lam, k):
    return mp.gammainc(k + 1, lam, mp.inf, regularized=True)


def binomial_cdf(n, p, k):
    return mp.betainc(n - k, k + 1, 0, 1 - p, regularized=True)


def f_cdf(d1, d2, x):
    d1, d2, x = mp.mpf(d1), mp.mpf(d2), mp.mpf(x)
    return mp.betainc(d1 / 2, d2 / 2, 0, d1 * x / (d1 * x + d2), regularized=True)


# --- distributions (survival) -----------------------------------------------
# Direct upper tails, including values where `1 - cdf` would lose every digit.
def normal_sf(mu, sigma, x):
    return mp.ncdf(-(x - mu) / sigma)


def student_sf(v, x):
    v, x = mp.mpf(v), mp.mpf(x)
    tail = mp.betainc(v / 2, mp.mpf(1) / 2, 0, v / (v + x * x), regularized=True) / 2
    return tail if x >= 0 else 1 - tail


def chi2_sf(k, x):
    return mp.gammainc(mp.mpf(k) / 2, mp.mpf(x) / 2, mp.inf, regularized=True)


def gamma_sf(a, b, x):
    return mp.gammainc(a, b * x, mp.inf, regularized=True)


def beta_sf(a, b, x):
    return mp.betainc(b, a, 0, 1 - x, regularized=True)


def f_sf(d1, d2, x):
    d1, d2, x = mp.mpf(d1), mp.mpf(d2), mp.mpf(x)
    return mp.betainc(d2 / 2, d1 / 2, 0, d2 / (d2 + d1 * x), regularized=True)


for mu, sigma, x in [(0.0, 1.0, 1.96), (2.0, 0.5, 2.3), (-1.0, 2.0, 0.0), (0.0, 1.0, -3.0)]:
    add(DIST, "normal_cdf", [mu, sigma, x], normal_cdf(mu, sigma, x), 1e-12)
for v, x in [(10.0, 2.2281388519862744), (1.0, 1.0), (5.0, -0.5), (30.0, 0.0)]:
    add(DIST, "student_cdf", [v, x], student_cdf(v, x), 1e-11)
for k, x in [(3.0, 7.814727903251179), (1.0, 0.5), (10.0, 12.0)]:
    add(DIST, "chi2_cdf", [k, x], chi2_cdf(k, x), 1e-12)
for a, b, x in [(2.0, 1.0, 3.0), (0.5, 2.0, 1.0)]:
    add(DIST, "gamma_cdf", [a, b, x], gamma_cdf(a, b, x), 1e-12)
for a, b, x in [(2.0, 3.0, 0.5), (0.5, 0.5, 0.2)]:
    add(DIST, "beta_cdf", [a, b, x], beta_cdf(a, b, x), 1e-12)
for lam, k in [(3.0, 2), (0.5, 0)]:
    add(DIST, "poisson_cdf", [lam, k], poisson_cdf(lam, k), 1e-12)
for n, p, k in [(10, 0.3, 3), (50, 0.5, 20)]:
    add(DIST, "binomial_cdf", [n, p, k], binomial_cdf(n, p, k), 1e-11)
for d1, d2, x in [(3.0, 10.0, 3.708), (1.0, 1.0, 1.0), (10.0, 5.0, 4.73506306969342)]:
    add(DIST, "f_cdf", [d1, d2, x], f_cdf(d1, d2, x), 1e-12)

for mu, sigma, x in [(0.0, 1.0, 1.96), (0.0, 1.0, 10.0), (0.0, 1.0, 37.0)]:
    # At 5.7e-300 the erfc asymptote is 1.1e-13 relative; 2e-13 is the honest
    # fixture tolerance, not a number loosened until a failure disappeared.
    add(DIST, "normal_sf", [mu, sigma, x], normal_sf(mu, sigma, x), 2e-13)
for v, x in [(10.0, 2.2281388519862744), (10.0, 10.0), (1.0, 100.0)]:
    add(DIST, "student_sf", [v, x], student_sf(v, x), 1e-12)
for k, x in [(3.0, 7.814727903251179), (2.0, 100.0)]:
    add(DIST, "chi2_sf", [k, x], chi2_sf(k, x), 1e-13)
for a, b, x in [(2.0, 1.0, 3.0), (0.5, 2.0, 100.0)]:
    add(DIST, "gamma_sf", [a, b, x], gamma_sf(a, b, x), 1e-13)
for a, b, x in [(2.0, 3.0, 0.5), (0.5, 0.5, 0.2)]:
    add(DIST, "beta_sf", [a, b, x], beta_sf(a, b, x), 1e-13)
for d1, d2, x in [(3.0, 10.0, 3.708), (1.0, 1.0, 1.0), (3.0, 10.0, 100.0)]:
    add(DIST, "f_sf", [d1, d2, x], f_sf(d1, d2, x), 1e-12)

out = pathlib.Path("tests/golden")
out.mkdir(parents=True, exist_ok=True)
for name, table in [("special.json", SPECIAL), ("dist.json", DIST)]:
    (out / name).write_text(
        "[\n" + ",\n".join(json.dumps(row) for row in table) + "\n]\n"
    )
    print(f"{name}: {len(table)} rows")
