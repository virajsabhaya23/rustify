#!/usr/bin/env python3
"""Reference legend placement from matplotlib for `plotforge`.

`plotforge`'s `LegendPos::Best` first tries the ten positions that matplotlib's
`loc="best"` tries, in the same order, and takes the first with no mark ink
under it. This script fixes eight line patterns that leave one anchor region
empty and records which anchor matplotlib 3.11.2 chooses. A ninth pattern is a
frame of data around an empty centre: every anchor except the centre covers a
line, and both matplotlib and the solver choose the centre. A tenth pattern
adds a central cross, so no matplotlib position is clean; the solver must find
an empty quadrant instead.

Regenerate:

    .venv-bench/bin/python scripts/legend_reference.py

Check before a merge:

    .venv-bench/bin/python scripts/legend_reference.py --check
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

ROOT = Path(__file__).resolve().parent.parent
FIXTURE = ROOT / "crates/plotforge/tests/golden/legend_reference.json"
FIGURE = (4.8, 3.6)
ANCHORS = [
    ["upper left", "upper center", "upper right"],
    ["center left", "center", "center right"],
    ["lower left", "lower center", "lower right"],
]


def anchor_of(ax, legend) -> str:
    """Classify the legend centre by thirds of the axes box, y top-down."""
    figure = ax.figure
    figure.canvas.draw()
    box = legend.get_window_extent(figure.canvas.get_renderer())
    axes = ax.get_window_extent()
    fraction_x = ((box.x0 + box.x1) / 2 - axes.x0) / axes.width
    fraction_y = (axes.y1 - (box.y0 + box.y1) / 2) / axes.height
    column = 0 if fraction_x < 0.4 else (2 if fraction_x > 0.6 else 1)
    row = 0 if fraction_y < 0.4 else (2 if fraction_y > 0.6 else 1)
    return ANCHORS[row][column]


def series_from(arrays: list[tuple[str, np.ndarray, np.ndarray]]) -> list[dict]:
    return [
        {
            "label": label,
            "x": [round(float(value), 6) for value in x],
            "y": [round(float(value), 6) for value in y],
        }
        for label, x, y in arrays
    ]


def cases() -> dict[str, list[tuple[str, np.ndarray, np.ndarray]]]:
    t = np.linspace(0.0, 1.0, 40)
    span = np.linspace(0.05, 0.95, 40)
    return {
        "upper_left": [
            ("right", 0.90 + 0.03 * np.sin(9 * t), np.linspace(0.15, 0.95, 40)),
            ("bottom", np.linspace(0.10, 0.95, 40), np.full(40, 0.10)),
        ],
        "upper_right": [
            ("left", 0.10 + 0.02 * np.sin(7 * t), np.linspace(0.15, 0.95, 40)),
            ("bottom", span, np.full(40, 0.10)),
        ],
        "lower_left": [
            ("top", span, np.full(40, 0.90)),
            ("right", 0.90 + 0.03 * np.cos(8 * t), np.linspace(0.20, 0.90, 40)),
        ],
        "lower_right": [
            ("top", span, np.full(40, 0.90)),
            ("left", 0.10 + 0.02 * np.cos(8 * t), np.linspace(0.20, 0.90, 40)),
        ],
        "center_left": [
            ("right", 0.90 + 0.03 * np.sin(6 * t), np.linspace(0.10, 0.90, 40)),
            ("top left", np.linspace(0.05, 0.30, 20), np.full(20, 0.92)),
            ("bottom left", np.linspace(0.05, 0.30, 20), np.full(20, 0.08)),
        ],
        "center_right": [
            ("left", 0.10 + 0.02 * np.sin(6 * t), np.linspace(0.10, 0.90, 40)),
            ("top right", np.linspace(0.70, 0.95, 20), np.full(20, 0.92)),
            ("bottom right", np.linspace(0.70, 0.95, 20), np.full(20, 0.08)),
        ],
        "lower_center": [
            ("top", span, np.full(40, 0.92)),
            ("left", np.full(30, 0.10), np.linspace(0.10, 0.85, 30)),
            ("right", np.full(30, 0.90), np.linspace(0.10, 0.85, 30)),
        ],
        "upper_center": [
            ("bottom", span, np.full(40, 0.08)),
            ("left", np.full(30, 0.10), np.linspace(0.15, 0.90, 30)),
            ("right", np.full(30, 0.90), np.linspace(0.15, 0.90, 30)),
        ],
    }


def frame_case() -> list[tuple[str, np.ndarray, np.ndarray]]:
    edge = np.linspace(0.05, 0.95, 30)
    return [
        ("top", edge, np.full(30, 0.95)),
        ("bottom", edge, np.full(30, 0.05)),
        ("left", np.full(30, 0.05), edge),
        ("right", np.full(30, 0.95), edge),
    ]


def pocket_case() -> list[tuple[str, np.ndarray, np.ndarray]]:
    edge = np.linspace(0.05, 0.95, 30)
    middle = np.linspace(0.10, 0.90, 30)
    return [
        *(frame_case()),
        ("vertical", np.full(30, 0.5), middle),
        ("horizontal", middle, np.full(30, 0.5)),
    ]


def chosen(arrays: list[tuple[str, np.ndarray, np.ndarray]]) -> tuple[str, dict]:
    figure, ax = plt.subplots(figsize=FIGURE)
    for label, x, y in arrays:
        ax.plot(x, y, label=label, linewidth=1.4)
    legend = ax.legend(loc="best")
    anchor = anchor_of(ax, legend)
    record = {"anchor": anchor, "series": series_from(arrays)}
    plt.close(figure)
    return anchor, record


def build() -> dict:
    result = {
        "source": f"matplotlib {matplotlib.__version__} legend loc=best",
        "figure_inches": list(FIGURE),
        "anchor_cases": [],
        "frame_case": {},
        "pocket_case": {},
    }
    for name, arrays in cases().items():
        anchor, record = chosen(arrays)
        result["anchor_cases"].append({"name": name, **record})
    anchor, record = chosen(frame_case())
    result["frame_case"] = {"matplotlib_anchor": anchor, **record}
    anchor, record = chosen(pocket_case())
    record["matplotlib_anchor"] = anchor
    result["pocket_case"] = record
    return result


def main() -> int:
    reference = build()
    text = json.dumps(reference, indent=2) + "\n"
    if "--check" in sys.argv:
        expected = FIXTURE.read_text(encoding="utf-8")
        if text != expected:
            print("legend_reference.json is stale", file=sys.stderr)
            return 1
        print(f"{FIXTURE.name}: matches matplotlib {matplotlib.__version__} loc=best")
        return 0
    FIXTURE.write_text(text, encoding="utf-8")
    print(f"wrote {FIXTURE}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
