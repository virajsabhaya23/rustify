#!/usr/bin/env python3
"""Reference 2D histogram and hexbin counts for `plotforge`.

`plotforge::stats::histogram2d` must reproduce `numpy.histogram2d` and
`plotforge::stats::hexbin` must reproduce matplotlib's `Axes.hexbin` geometry.
The script fixes three sample sets, records the edges and counts for four
histogram cases (one with Freedman–Diaconis bins) and the centres, counts and
extent of three hexbin cases, and writes them to a JSON fixture. The Rust test
`crates/plotforge/tests/hist2d.rs` recomputes both from the samples.

Regenerate:

    .venv-bench/bin/python scripts/hist2d_reference.py

Check before a merge:

    python scripts/hist2d_reference.py --check
"""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")

import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402

OUT = (
    Path(__file__).resolve().parent.parent
    / "crates/plotforge/tests/golden/hist2d_hexbin.json"
)


def datasets() -> dict[str, tuple[np.ndarray, np.ndarray]]:
    rng = np.random.default_rng(20261210)
    normal_x = rng.standard_normal(180)
    normal_y = 0.6 * normal_x + 0.8 * rng.standard_normal(180)
    skew_x = rng.gamma(2.0, 1.0, 150)
    skew_y = rng.exponential(1.5, 150)
    constant_x = np.full(40, 2.0)
    constant_y = np.full(40, -1.0)
    # Dense cases exercise matplotlib's min..max colour normalisation: every
    # cell is occupied, so the count minimum is not zero.
    dense_rng = np.random.default_rng(20261211)
    dense_x = dense_rng.uniform(0.0, 1.0, 400)
    dense_y = dense_rng.uniform(0.0, 1.0, 400)
    return {
        "normal": (normal_x, normal_y),
        "skew": (skew_x, skew_y),
        "constant": (constant_x, constant_y),
        "dense": (dense_x, dense_y),
    }


def hist_case(
    name: str, x: np.ndarray, y: np.ndarray, bins_x: int, bins_y: int
) -> dict:
    """One `histogram2d` case; `bins == 0` becomes NumPy's Freedman–Diaconis."""
    resolved_x = (
        np.histogram_bin_edges(x, bins="fd").size - 1 if bins_x == 0 else bins_x
    )
    resolved_y = (
        np.histogram_bin_edges(y, bins="fd").size - 1 if bins_y == 0 else bins_y
    )
    counts, x_edges, y_edges = np.histogram2d(
        x, y, bins=(int(resolved_x), int(resolved_y))
    )
    if name == "dense":
        assert counts.min() > 0.0, "the dense case must fill every cell"
    return {
        "name": name,
        "bins": [bins_x, bins_y],
        "x": [float(value) for value in x],
        "y": [float(value) for value in y],
        "x_edges": [float(value) for value in x_edges],
        "y_edges": [float(value) for value in y_edges],
        "counts": [[float(value) for value in row] for row in counts],
        "clim": [float(counts.min()), float(counts.max())],
    }


def hex_case(name: str, x: np.ndarray, y: np.ndarray, gridsize: int) -> dict:
    """One `hexbin` case, including its grid extent and every cell."""
    figure, axes = plt.subplots(figsize=(3.0, 3.0), dpi=100)
    collection = axes.hexbin(x, y, gridsize=gridsize)
    centers = np.asarray(collection.get_offsets(), dtype=float)
    counts = np.asarray(collection.get_array(), dtype=float)
    vertices = np.asarray(collection.get_paths()[0].vertices, dtype=float)
    plt.close(figure)

    ny = int(gridsize / math.sqrt(3))
    ny1 = ny + 1
    xmin, ymin = (float(value) for value in centers[0])
    sx = float(centers[ny1][0] - centers[0][0])
    sy = float(centers[1][1] - centers[0][1])
    xmax = xmin + gridsize * sx
    ymax = ymin + ny * sy
    # The centres must describe exactly the grid matplotlib binned.
    assert np.allclose(centers[0], [xmin, ymin], rtol=0.0, atol=1e-12)
    assert np.allclose(
        centers[(gridsize + 1) * ny1 - 1], [xmax, ymax], rtol=0.0, atol=1e-12
    )
    assert counts.sum() == len(x), (name, counts.sum(), len(x))
    if name == "dense":
        assert (counts == 0.0).sum() == 0, "the dense case must fill every cell"
    # The PolyCollection path is the hexagon in data units, relative to the
    # cell centre, closed by repeating its first vertex.
    assert len(vertices) >= 6
    assert np.allclose(vertices[0], vertices[-1], rtol=0.0, atol=1e-12)
    return {
        "name": name,
        "gridsize": gridsize,
        "x": [float(value) for value in x],
        "y": [float(value) for value in y],
        "extent": [xmin, xmax, ymin, ymax],
        "centers": [[float(cx), float(cy)] for cx, cy in centers],
        "counts": [float(value) for value in counts],
        "clim": [float(counts.min()), float(counts.max())],
        "polygon": [[float(vx), float(vy)] for vx, vy in vertices[:6]],
    }


def build() -> dict:
    data = datasets()
    hist2d = [
        hist_case("normal", *data["normal"], 7, 5),
        hist_case("skew", *data["skew"], 9, 4),
        hist_case("normal-fd", *data["normal"], 0, 0),
        hist_case("constant", *data["constant"], 3, 3),
        hist_case("dense", *data["dense"], 4, 4),
    ]
    hexbin = [
        hex_case("normal", *data["normal"], 10),
        hex_case("skew", *data["skew"], 16),
        hex_case("constant", *data["constant"], 5),
        hex_case("dense", *data["dense"], 4),
    ]
    return {
        "source": (
            f"numpy {np.__version__} histogram2d, "
            f"matplotlib {matplotlib.__version__} hexbin"
        ),
        "hist2d": hist2d,
        "hexbin": hexbin,
    }


def main() -> int:
    reference = build()
    text = json.dumps(reference, indent=2) + "\n"
    if "--check" in sys.argv[1:]:
        current = OUT.read_text() if OUT.exists() else ""
        if current != text:
            print(f"{OUT} is stale; regenerate with scripts/hist2d_reference.py")
            return 1
        print(f"{OUT.name}: matches numpy {np.__version__} and matplotlib {matplotlib.__version__}")
        return 0
    OUT.write_text(text)
    print(f"wrote {OUT.relative_to(Path.cwd())}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
