#!/usr/bin/env python3
"""Reference stream-graph layout for `plotforge`.

`plotforge::stats::stream_bands` must reproduce matplotlib's `stackplot`
baseline="wiggle": with `m` series the baseline is
`-(1/m) * sum_i y_i * (m - 0.5 - i)`, and each series is filled between its
cumulative lower and upper edge. The script records, for seven sample sets,
every band edge and the filled polygon matplotlib actually drew. The Rust test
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


def datasets() -> dict[str, tuple[np.ndarray, list[np.ndarray]]]:
    """Seven deterministic series sets, including mixed signs and zero ends."""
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
    # Mixed signs make some bands run downward: upper < lower is legal.
    tm = np.linspace(0.0, 6.0, 15)
    mixed = [
        np.sin(tm),
        np.cos(1.3 * tm),
        0.5 * np.sin(2.0 * tm + 1.0),
    ]
    # A zero first and last sample collapses the polygon's end vertices.
    tz = np.array([0.0, 1.0, 2.0, 3.0, 4.0])
    zero_ends = [
        np.array([0.0, 1.0, 2.0, 1.0, 0.0]),
        np.full(5, 2.0),
    ]
    return {
        "three": (t3, three),
        "four-skew": (t4, four),
        "two": (t2, two),
        "single": (t1, one),
        "uneven": (uneven_x, uneven),
        "mixed": (tm, mixed),
        "zero-ends": (tz, zero_ends),
    }


def band_polygon(collection) -> np.ndarray:
    """The drawn polygon with consecutive duplicate vertices removed.

    matplotlib's path starts at the second edge, walks the first edge forward,
    crosses at the right, walks the second edge back, and closes on its first
    vertex. A zero-thickness sample repeats a vertex, so drop exact consecutive
    duplicates before checking the shape.
    """
    vertices = np.asarray(collection.get_paths()[0].vertices, dtype=float)
    unique = [vertices[0]]
    for vertex in vertices[1:]:
        if not np.array_equal(vertex, unique[-1]):
            unique.append(vertex)
    return np.asarray(unique)


def case(name: str, x: np.ndarray, series: list[np.ndarray]) -> dict:
    figure, axes = plt.subplots(figsize=(3.0, 3.0), dpi=100)
    collections = axes.stackplot(x, *series, baseline="wiggle")
    plt.close(figure)
    assert len(collections) == len(series), (name, len(collections))

    n = len(x)
    records = []
    for index, collection in enumerate(collections):
        raw = np.asarray(collection.get_paths()[0].vertices, dtype=float)
        # The path is fixed: second edge at x0, the first edge forward, the
        # second edge at xN, a repeated last point, the second edge backward,
        # and a repeated first point.
        assert raw.shape == (2 * n + 3, 2), (name, index, raw.shape)
        lower = raw[1 : 1 + n, 1]
        upper_back = [raw[1 + n, 1]]
        for value in raw[2 + n : 1 + 2 * n + 1, 1]:
            if value != upper_back[-1]:
                upper_back.append(value)
        upper = np.asarray(upper_back[::-1])
        assert len(upper) == n, (name, index, len(upper))
        scale = max(1.0, float(np.max(np.abs(series[index]))))
        assert np.allclose(
            upper - lower, series[index], rtol=0.0, atol=1e-12 * scale
        ), (name, index, "band thickness")

        polygon = band_polygon(collection)
        assert np.array_equal(polygon[0], polygon[-1]), (name, index, "not closed")
        assert 2 * n - 1 <= len(polygon) <= 2 * n + 1, (name, index, len(polygon))
        records.append(
            {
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

    if name == "mixed":
        assert any(
            float(record["upper"][sample]) < float(record["lower"][sample])
            for record in records
            for sample in range(n)
        ), "the mixed case must contain a negative band"
    if name == "zero-ends":
        assert any(
            abs(float(record["upper"][sample]) - float(record["lower"][sample])) <= 1e-15
            for record in records
            for sample in range(n)
        ), "the zero case must contain a zero-thickness sample"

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
