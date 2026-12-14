#!/usr/bin/env python3
"""Reference colour-bar ticks from matplotlib.

`plotforge` must place the same value ticks on a vertical colour bar that
matplotlib's default `Colorbar` places. This script builds one `imshow` panel
per value range, asks its colour bar for the major ticks, keeps the ticks inside
the bar's view interval, and records their normalized positions. The Rust test
`crates/plotforge/tests/colorbar.rs` compares the tick positions chosen by
`plotforge::scale::nice_ticks(..., 8)` against this fixture.

Regenerate the fixture:

    uv run --with matplotlib==3.11.2 --with numpy scripts/colorbar_reference.py

Check that the fixture is current:

    uv run --with matplotlib==3.11.2 --with numpy scripts/colorbar_reference.py --check
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402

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

OUT = (
    Path(__file__).resolve().parent.parent
    / "crates/plotforge/tests/golden/colorbar_reference.json"
)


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
    return {
        "source": (
            f"matplotlib {matplotlib.__version__} default vertical Colorbar, "
            "get_ticks() filtered to the bar view interval"
        ),
        "cases": cases,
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
