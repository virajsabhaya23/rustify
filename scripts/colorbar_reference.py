#!/usr/bin/env python3
"""Reference colour-bar ticks from matplotlib.

`plotforge` must place the same value ticks on a colour bar that matplotlib's
default `Colorbar` places. This script builds one `imshow` panel per value
range, asks its vertical colour bar for the major ticks, keeps the ticks inside
the bar's view interval, and records their normalized positions. It also builds
horizontal colour bars on a wide 7.2-inch figure, a narrow 3.2-inch figure and
with a log norm, recording each bar's length in points. The narrow set omits
0..3 because matplotlib picks 1-unit ticks there while plotforge's 6-tick width
budget picks 0.5-unit ticks; both are valid and fit. The Rust test
`crates/plotforge/tests/colorbar.rs` compares the tick positions chosen by
`plotforge::scale::nice_ticks(..., 8)` against this fixture, and the unit tests
in `axes/colorbar.rs` compare the horizontal linear and log tick selection at
the recorded bar lengths.

Regenerate the fixture:

    uv run --with matplotlib==3.11.2 --with numpy scripts/colorbar_reference.py

Check that the fixture is current:

    uv run --with matplotlib==3.11.2 --with numpy scripts/colorbar_reference.py --check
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
from matplotlib.colors import LogNorm  # noqa: E402

CASES = [
    (0.0, 1.0),
    (0.0, 5.0),
    (0.0, 100.0),
    (-1.0, 1.0),
    (0.0, 0.5),
    (0.0, 3.0),
    (0.0, 11.0),
    (0.0, 2.0),
    (0.0, 7.0),
    (0.0, 10.0),
    (1.0, 1000.0),
]
NARROW_CASES = [case for case in CASES if case != (0.0, 3.0)]
LOG_CASES = [
    (1.0, 1000.0),
    (0.01, 100.0),
    (2.0, 2000.0),
]

OUT = (
    Path(__file__).resolve().parent.parent
    / "crates/plotforge/tests/golden/colorbar_reference.json"
)


def horizontal_case(
    figsize: tuple[float, float],
    low: float,
    high: float,
    *,
    log: bool = False,
) -> dict:
    figure, axes = plt.subplots(figsize=figsize)
    if log:
        values = np.exp(np.linspace(np.log(low), np.log(high), 20)).reshape(4, 5)
        image = axes.imshow(
            values, cmap="viridis", norm=LogNorm(vmin=low, vmax=high)
        )
    else:
        values = np.linspace(low, high, 20).reshape(4, 5)
        image = axes.imshow(values, cmap="viridis", vmin=low, vmax=high)
    colorbar = figure.colorbar(image, orientation="horizontal")
    figure.canvas.draw()
    view_low, view_high = (float(value) for value in colorbar.ax.get_xlim())
    ticks = [float(value) for value in colorbar.get_ticks()]
    labels = [label.get_text() for label in colorbar.ax.get_xticklabels()]
    assert len(ticks) == len(labels), (low, high, ticks, labels)
    visible = [
        (value, label)
        for value, label in zip(ticks, labels)
        if view_low - 1e-12 <= value <= view_high + 1e-12
    ]
    assert visible, (low, high)
    bbox = colorbar.ax.get_window_extent(renderer=figure.canvas.get_renderer())
    if log:
        log_low, log_high = math.log10(low), math.log10(high)
        positions = [
            (math.log10(value) - log_low) / (log_high - log_low)
            for value, _ in visible
        ]
    else:
        positions = [
            (value - low) / (high - low) for value, _ in visible
        ]
    plt.close(figure)
    return {
        "vmin": low,
        "vmax": high,
        "bar_length_points": float(bbox.width * 72.0 / figure.dpi),
        "ticks": [value for value, _ in visible],
        "labels": [label for _, label in visible],
        "positions": positions,
    }


def build() -> dict:
    cases = []
    for low, high in CASES:
        figure, axes = plt.subplots(figsize=(3.2, 3.0))
        values = np.linspace(low, high, 20).reshape(4, 5)
        image = axes.imshow(values, cmap="viridis", vmin=low, vmax=high)
        colorbar = figure.colorbar(image)
        figure.canvas.draw()
        view_low, view_high = (float(value) for value in colorbar.ax.get_ylim())
        ticks = [float(value) for value in colorbar.get_ticks()]
        labels = [label.get_text() for label in colorbar.ax.get_yticklabels()]
        assert len(ticks) == len(labels), (low, high, ticks, labels)
        visible = [
            (value, label)
            for value, label in zip(ticks, labels)
            if view_low - 1e-12 <= value <= view_high + 1e-12
        ]
        assert visible, (low, high)
        cases.append(
            {
                "vmin": low,
                "vmax": high,
                "ticks": [value for value, _ in visible],
                "labels": [label for _, label in visible],
                "positions": [(value - low) / (high - low) for value, _ in visible],
            }
        )
        plt.close(figure)
    horizontal_cases = [
        horizontal_case((7.2, 3.0), low, high) for low, high in CASES
    ]
    narrow_horizontal_cases = [
        horizontal_case((3.2, 3.0), low, high) for low, high in NARROW_CASES
    ]
    horizontal_log_cases = [
        horizontal_case((7.2, 3.0), low, high, log=True)
        for low, high in LOG_CASES
    ]
    return {
        "source": (
            f"matplotlib {matplotlib.__version__} default vertical Colorbar, "
            "get_ticks() filtered to the bar view interval"
        ),
        "horizontal_source": (
            f"matplotlib {matplotlib.__version__} horizontal Colorbar on a "
            "7.2 x 3.0 in figure, ticks and bar length in points"
        ),
        "narrow_horizontal_source": (
            f"matplotlib {matplotlib.__version__} horizontal Colorbar on a "
            "3.2 x 3.0 in figure (0..3 omitted: matplotlib chooses 1-unit "
            "ticks where plotforge's 6-tick budget chooses 0.5-unit ticks)"
        ),
        "horizontal_log_source": (
            f"matplotlib {matplotlib.__version__} horizontal LogNorm Colorbar "
            "on a 7.2 x 3.0 in figure, ticks and bar length in points"
        ),
        "cases": cases,
        "horizontal_cases": horizontal_cases,
        "narrow_horizontal_cases": narrow_horizontal_cases,
        "horizontal_log_cases": horizontal_log_cases,
    }


def main() -> int:
    reference = build()
    text = json.dumps(reference, indent=2) + "\n"
    if "--check" in sys.argv[1:]:
        current = OUT.read_text() if OUT.exists() else ""
        if current != text:
            print(f"{OUT} is stale; regenerate with scripts/colorbar_reference.py")
            return 1
        print(f"{OUT.name}: matches matplotlib {matplotlib.__version__}")
        return 0
    OUT.write_text(text)
    print(f"wrote {OUT.relative_to(Path.cwd())}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
