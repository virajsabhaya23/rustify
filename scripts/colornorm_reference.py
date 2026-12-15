#!/usr/bin/env python3
"""Reference LogNorm values and log colour-bar ticks from matplotlib.

`plotforge::ColorNorm::Log` must map values to colour coordinates like
matplotlib's `LogNorm`, and a colour bar with the log norm must place the same
visible decade ticks. This script records:

* normalized `LogNorm` outputs (clipped to `0..1`, masked non-positive values
  as `null`) for four value ranges;
* the visible major ticks and their normalized log positions on matplotlib
  3.11.2's default vertical `Colorbar` for twelve positive ranges.

The Rust test `crates/plotforge/tests/colornorm.rs` compares
`ColorNorm::Log::normalize` and `plotforge::scale::log_ticks` against this
fixture. The reference shares no arithmetic with the Rust code.

Regenerate the fixture:

    uv run --with matplotlib==3.11.2 --with numpy scripts/colornorm_reference.py

Check that the fixture is current:

    uv run --with matplotlib==3.11.2 --with numpy scripts/colornorm_reference.py --check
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

MAP_CASES = [
    (
        "unit_to_thousand",
        1.0,
        1000.0,
        [-1.0, 0.0, 0.5, 1.0, 2.0, 10.0, math.sqrt(1000.0), 100.0, 1000.0, 5000.0],
    ),
    (
        "hundredth_to_ten",
        0.01,
        10.0,
        [0.0, 0.001, 0.01, 0.05, 0.1, 0.5, 1.0, 10.0, 20.0],
    ),
    (
        "ten_to_hundred",
        10.0,
        100.0,
        [1.0, 5.0, 10.0, math.sqrt(1000.0), 100.0, 250.0],
    ),
    ("two_to_eight", 2.0, 8.0, [1.0, 2.0, 4.0, 6.0, 8.0, 16.0]),
]

BAR_CASES = [
    (1.0, 1000.0),
    (0.01, 100.0),
    (0.1, 1000.0),
    (0.5, 50.0),
    (1.0, 100.0),
    (2.0, 8.0),
    (2.0, 2000.0),
    (10.0, 100000.0),
    (0.001, 1.0),
    (1.0, 10.0),
    (3.0, 40.0),
    (5.0, 500.0),
]

OUT = (
    Path(__file__).resolve().parent.parent
    / "crates/plotforge/tests/golden/colornorm_reference.json"
)


def build() -> dict:
    mappings = []
    for name, vmin, vmax, values in MAP_CASES:
        norm = LogNorm(vmin=vmin, vmax=vmax)
        result = norm(np.array(values, dtype=float))
        mask = np.ma.getmaskarray(result)
        data = np.ma.getdata(result)
        mapped = [
            None if bool(mask[index]) else float(np.clip(data[index], 0.0, 1.0))
            for index in range(len(values))
        ]
        mappings.append(
            {
                "name": name,
                "vmin": vmin,
                "vmax": vmax,
                "values": values,
                "mapped": mapped,
            }
        )

    bars = []
    for low, high in BAR_CASES:
        figure, axes = plt.subplots(figsize=(3.2, 3.0))
        values = np.exp(np.linspace(np.log(low), np.log(high), 20)).reshape(4, 5)
        image = axes.imshow(
            values, norm=LogNorm(vmin=low, vmax=high), cmap="viridis"
        )
        colorbar = figure.colorbar(image)
        figure.canvas.draw()
        view_low, view_high = (float(value) for value in colorbar.ax.get_ylim())
        ticks = [float(value) for value in colorbar.get_ticks()]
        labels = [label.get_text() for label in colorbar.ax.get_yticklabels()]
        assert len(ticks) == len(labels), (low, high, ticks, labels)
        visible = [
            (value, label)
            for value, label in zip(ticks, labels)
            if view_low * (1.0 - 1e-12) <= value <= view_high * (1.0 + 1e-12)
        ]
        bars.append(
            {
                "vmin": low,
                "vmax": high,
                "ticks": [value for value, _ in visible],
                "labels": [label for _, label in visible],
                "positions": [
                    (math.log10(value) - math.log10(low))
                    / (math.log10(high) - math.log10(low))
                    for value, _ in visible
                ],
            }
        )
        plt.close(figure)

    return {
        "source": (
            f"matplotlib {matplotlib.__version__} LogNorm mapping (clipped to 0..1) "
            "and default vertical Colorbar with LogNorm, get_ticks() filtered to "
            "the bar view interval"
        ),
        "log_norm": mappings,
        "log_colorbars": bars,
    }


def main() -> int:
    reference = build()
    text = json.dumps(reference, indent=2) + "\n"
    if "--check" in sys.argv[1:]:
        current = OUT.read_text() if OUT.exists() else ""
        if current != text:
            print(f"{OUT} is stale; regenerate with scripts/colornorm_reference.py")
            return 1
        print(f"{OUT.name}: matches matplotlib {matplotlib.__version__}")
        return 0
    OUT.write_text(text)
    print(f"wrote {OUT.relative_to(Path.cwd())}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
