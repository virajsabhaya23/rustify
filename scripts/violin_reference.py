#!/usr/bin/env python3
"""Reference Gaussian KDE values from SciPy for `plotforge` violins.

`plotforge::stats::gaussian_kde` must place the same density values that
`scipy.stats.gaussian_kde` produces with its default Scott bandwidth. This
script fixes three sample sets, evaluates SciPy on a 25-point linear grid from
the sample minimum to its maximum, and records the samples, grid and density in
a JSON fixture. The Rust test `crates/plotforge/tests/violin.rs` recomputes the
grid and density from the samples and compares both.

Regenerate:

    .venv-bench/bin/python scripts/violin_reference.py

Check before a merge:

    python scripts/violin_reference.py --check
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

import numpy as np
import scipy
from scipy.stats import gaussian_kde

OUT = (
    Path(__file__).resolve().parent.parent
    / "crates/plotforge/tests/golden/violin_kde.json"
)
POINTS = 25


def build() -> dict:
    rng = np.random.default_rng(20261209)
    cases = [
        ("normal", rng.normal(0.0, 1.0, 40)),
        ("skewed", rng.gamma(2.0, 1.0, 30)),
        (
            "bimodal",
            np.concatenate([rng.normal(-1.2, 0.35, 25), rng.normal(1.1, 0.45, 25)]),
        ),
    ]
    out = []
    for name, samples in cases:
        samples = np.asarray(samples, dtype=float)
        kde = gaussian_kde(samples)
        grid = np.linspace(samples.min(), samples.max(), POINTS)
        out.append(
            {
                "name": name,
                "samples": [float(value) for value in samples],
                "grid": [float(value) for value in grid],
                "density": [float(value) for value in kde(grid)],
            }
        )
    return {
        "source": f"scipy {scipy.__version__} gaussian_kde (Scott bandwidth), dpi n/a",
        "points": POINTS,
        "cases": out,
    }


def main() -> int:
    reference = build()
    text = json.dumps(reference, indent=2) + "\n"
    if "--check" in sys.argv[1:]:
        current = OUT.read_text() if OUT.exists() else ""
        if current != text:
            print(f"{OUT} is stale; regenerate with scripts/violin_reference.py")
            return 1
        print(f"{OUT.name}: matches scipy {scipy.__version__}")
        return 0
    OUT.write_text(text)
    print(f"wrote {OUT.relative_to(Path.cwd())}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
