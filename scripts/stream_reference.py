#!/usr/bin/env python3
"""Reference stream-graph layout for `plotforge`.

`plotforge::stats::stream_bands` must reproduce matplotlib's `stackplot`
baseline="wiggle": with `m` series the baseline is
`-(1/m) * sum_i y_i * (m - 0.5 - i)`, and each series is filled between its
cumulative lower and upper edge. The script records, for five sample sets, every
band edge and the filled polygon matplotlib actually drew. The Rust test
`crates/plotforge/tests/stream.rs` recomputes both from the values.

Regenerate:

    .venv-bench/bin/python scripts/stream_reference.py

Check before a merge:

    python scripts/stream_reference.py --check
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")

import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402

OUT = (
    Path(__file__).resolve().parent.parent
    / "crates/plotforge/tests/golden/stream_graph.json"
)


def datasets() -> dict[str, tuple[np.ndarray, list[np.ndarray], list[str]]]:
    """Five deterministic, positive series sets; no RNG, so the fixture is stable."""
    t3 = np.linspace(0.0, 8.0, 25)
    three = [
        2.2 + np.sin(t3),
        1.4 + 0.5 * np.cos(1.3 * t3),
        0.9 + 0.35 * np.sin(2.1 * t3 + 0.7),
    ]
    t4 = np.linspace(-1.0, 5.0, 18)
    four = [
        1.0 + 0.3 * np.sin(t4),
        2.6 + 0.7 * np.cos(0.8 * t4 + 0.2),
        0.6 + 0.2 * np.sin(1.9 * t4),
        3.4 + 0.9 * np.cos(0.5 * t4 + 1.1),
    ]
    t2 = np.linspace(0.0, 12.0, 12)
    two = [
        1.5 + 0.5 * np.sin(t2),
        1.5 + 0.5 * np.cos(t2),
    ]
    t1 = np.linspace(0.0, 4.0, 9)
    one = [1.0 + 0.6 * np.sin(0.9 * t1)]
    uneven_x = np.array([0.0, 0.3, 1.1, 2.0, 4.5, 4.6, 7.0])
    uneven = [
        1.0 + 0.2 * np.sin(uneven_x),
        2.0 + 0.4 * np.cos(uneven_x + 0.3),
        0.7 + 0.1 * uneven_x,
    ]
    return {
        "three": (t3, three, ["search", "social", "direct"]),
        "four-skew": (
            t4,
            four,
            ["alpha", "beta", "gamma", "delta"],
        ),
        "two": (t2, two, ["north", "south"]),
        "single": (t1, one, ["only"]),
        "uneven": (uneven_x, uneven, ["a", "b", "c"]),
    }


def band_polygon(collection) -> np.ndarray:
    """The drawn polygon with consecutive duplicate vertices removed.

    matplotlib's path starts at the top-left corner, walks the lower edge,
    crosses at the right, walks the upper edge back, and closes on its first
    vertex. `fill_between` repeats the last upper point and the closing point,
    so drop exact consecutive duplicates before checking the shape.
    """
    vertices = np.asarray(collection.get_paths()[0].vertices, dtype=float)
    unique = [vertices[0]]
    for vertex in vertices[1:]:
        if not np.array_equal(vertex, unique[-1]):
            unique.append(vertex)
    return np.asarray(unique)


def case(
    name: str, x: np.ndarray, series: list[np.ndarray], labels: list[str]
) -> dict:
    figure, axes = plt.subplots(figsize=(3.0, 3.0), dpi=100)
    collections = axes.stackplot(x, *series, baseline="wiggle")
    plt.close(figure)
    assert len(collections) == len(series), (name, len(collections))

    n = len(x)
    records = []
    for index, (collection, label) in enumerate(zip(collections, labels)):
        polygon = band_polygon(collection)
        assert polygon.shape == (2 * n + 1, 2), (name, index, polygon.shape)
        assert np.array_equal(polygon[0], polygon[-1]), (name, index, "not closed")
        assert np.allclose(polygon[1 : 1 + n, 0], x, rtol=0.0, atol=1e-12)
        assert np.allclose(
            polygon[1 + n : 1 + 2 * n, 0][::-1], x, rtol=0.0, atol=1e-12
        )
        lower = polygon[1 : 1 + n, 1]
        upper = polygon[1 + n : 1 + 2 * n, 1][::-1]
        assert np.all(lower <= upper), (name, index, "lower above upper")
        records.append(
            {
                "label": label,
                "values": [float(value) for value in series[index]],
                "lower": [float(value) for value in lower],
                "upper": [float(value) for value in upper],
                "polygon": [[float(px), float(py)] for px, py in polygon],
            }
        )

    for sample in range(n):
        total = sum(float(series[index][sample]) for index in range(len(series)))
        span = float(records[-1]["upper"][sample] - records[0]["lower"][sample])
        assert abs(span - total) <= 1e-12 * max(1.0, abs(total)), (name, sample)
        for index in range(1, len(series)):
            assert abs(
                float(records[index]["lower"][sample] - records[index - 1]["upper"][sample])
            ) <= 1e-12 * max(1.0, abs(total)), (name, sample, index)

    return {
        "name": name,
        "x": [float(value) for value in x],
        "series": records,
    }


def build() -> dict:
    data = datasets()
    cases = [case(name, *values) for name, values in data.items()]
    return {
        "source": f"matplotlib {matplotlib.__version__} stackplot baseline=wiggle",
        "cases": cases,
    }


def main() -> int:
    reference = build()
    text = json.dumps(reference, indent=2) + "\n"
    if "--check" in sys.argv[1:]:
        current = OUT.read_text() if OUT.exists() else ""
        if current != text:
            print(f"{OUT} is stale; regenerate with scripts/stream_reference.py")
            return 1
        print(f"{OUT.name}: matches matplotlib {matplotlib.__version__} stackplot")
        return 0
    OUT.write_text(text)
    print(f"wrote {OUT.relative_to(Path.cwd())}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
