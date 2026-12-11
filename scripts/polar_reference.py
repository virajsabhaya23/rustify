#!/usr/bin/env python3
"""Reference polar geometry for `plotforge`.

`plotforge`'s polar panel maps `(theta, r)` with theta in radians,
counter-clockwise from the right, and r from 0 at the centre to `rmax` at the
rim. This script records matplotlib 3.11.2's own `transData` positions for
several data sets, normalized by the panel centre and rim radius, so the Rust
test compares the drawn points without depending on plotforge's layout. It also
pins the default theta ticks and an explicit set of radial ticks.

Regenerate:

    .venv-bench/bin/python scripts/polar_reference.py

Check before a merge:

    python scripts/polar_reference.py --check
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
    / "crates/plotforge/tests/golden/polar_reference.json"
)


def cases() -> dict[str, tuple[np.ndarray, np.ndarray, float, float]]:
    """Deterministic angle/radius sets, each with its own radial range."""
    spiral_theta = np.linspace(0.0, 4.0 * np.pi, 41)
    spiral_r = np.linspace(0.0, 4.6, 41)
    rose_theta = np.linspace(0.0, 2.0 * np.pi, 73)
    rose_r = 2.0 + 1.2 * np.cos(5.0 * rose_theta)
    # Negative and greater-than-turn angles must wrap to the same direction.
    wrap_theta = np.array(
        [-np.pi / 2, -np.pi / 4, 0.0, np.pi / 4, 7 * np.pi / 4, 2 * np.pi + np.pi / 2, 5 * np.pi]
    )
    wrap_r = np.array([1.0, 2.0, 3.0, 4.0, 2.5, 1.5, 3.5])
    uneven_theta = np.array([0.0, 0.2, 2.5, 3.1, 5.8, 6.0])
    uneven_r = np.array([1.0, 4.0, 2.0, 3.5, 0.5, 4.5])
    # A positive radial minimum becomes the centre, as matplotlib does.
    offset_theta = np.array([0.0, np.pi / 3, np.pi, 3 * np.pi / 2, 2 * np.pi - 0.4])
    offset_r = np.array([2.0, 3.5, 1.0, 4.5, 2.5])
    return {
        "spiral": (spiral_theta, spiral_r, 0.0, 4.8),
        "rose": (rose_theta, rose_r, 0.0, 3.4),
        "wrap": (wrap_theta, wrap_r, 0.0, 4.0),
        "uneven": (uneven_theta, uneven_r, 0.0, 5.0),
        "offset": (offset_theta, offset_r, 1.0, 5.0),
    }


def axes() -> tuple[plt.Figure, plt.Axes]:
    figure = plt.figure(figsize=(4.0, 4.0), dpi=100)
    polar = figure.add_axes([0.1, 0.1, 0.8, 0.8], projection="polar")
    return figure, polar


def point_geometry(
    theta: np.ndarray, radius: np.ndarray, rmin: float, rmax: float
) -> dict:
    figure, polar = axes()
    polar.set_ylim(rmin, rmax)
    (line,) = polar.plot(theta, radius)
    figure.canvas.draw()

    raw = np.asarray(line.get_path().vertices, dtype=float)
    assert raw.shape == (len(theta), 2), (raw.shape, len(theta))
    display = polar.transData.transform(raw)
    centre = polar.transData.transform((0.0, rmin))
    rim = polar.transData.transform((0.0, rmax))
    scale = float(np.hypot(rim[0] - centre[0], rim[1] - centre[1]))
    normalized = np.column_stack(
        ((display[:, 0] - centre[0]) / scale, -(display[:, 1] - centre[1]) / scale)
    )
    # Display y grows up; the recorded points use the scene's y-down axis.
    fraction = (radius - rmin) / (rmax - rmin)
    expected = np.column_stack(
        (
            fraction * np.cos(theta),
            -fraction * np.sin(theta),
        )
    )
    assert np.allclose(normalized, expected, rtol=0.0, atol=1e-9), "polar transform"
    plt.close(figure)
    return {
        "theta": [float(value) for value in theta],
        "radius": [float(value) for value in radius],
        "rmin": float(rmin),
        "rmax": float(rmax),
        "points": [[float(px), float(py)] for px, py in normalized],
    }


def ticks() -> dict:
    figure, polar = axes()
    polar.set_ylim(0.0, 5.0)
    polar.set_yticks([1.0, 2.0, 3.0, 4.0, 5.0])
    figure.canvas.draw()
    theta_radians = [float(value) for value in polar.get_xticks()]
    theta_labels = [label.get_text() for label in polar.get_xticklabels()]
    radial_values = [float(value) for value in polar.get_yticks()]
    radial_labels = [label.get_text() for label in polar.get_yticklabels()]
    polar.set_xticks([0.0, 0.5, 1.0, 2.0 * np.pi])
    figure.canvas.draw()
    explicit_radians = [float(value) for value in polar.get_xticks()]
    explicit_labels = [label.get_text() for label in polar.get_xticklabels()]
    plt.close(figure)
    assert theta_labels == ["0°", "45°", "90°", "135°", "180°", "225°", "270°", "315°"]
    assert radial_labels == ["1", "2", "3", "4", "5"]
    assert explicit_labels == ["0°", "29°", "57°", "360°"]
    return {
        "theta": {"radians": theta_radians, "labels": theta_labels},
        "radial": {"values": radial_values, "labels": radial_labels},
        "explicit_theta": {"radians": explicit_radians, "labels": explicit_labels},
    }


def build() -> dict:
    records = []
    for name, (theta, radius, rmin, rmax) in cases().items():
        record = {"name": name, **point_geometry(theta, radius, rmin, rmax)}
        records.append(record)
    return {
        "source": f"matplotlib {matplotlib.__version__} polar transData",
        "cases": records,
        "ticks": ticks(),
    }


def main() -> int:
    reference = build()
    text = json.dumps(reference, indent=2) + "\n"
    if "--check" in sys.argv[1:]:
        current = OUT.read_text() if OUT.exists() else ""
        if current != text:
            print(f"{OUT} is stale; regenerate with scripts/polar_reference.py")
            return 1
        print(f"{OUT.name}: matches matplotlib {matplotlib.__version__} polar transform")
        return 0
    OUT.write_text(text)
    print(f"wrote {OUT.relative_to(Path.cwd())}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
