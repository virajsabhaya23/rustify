#!/usr/bin/env python3
"""Reference log-axis tick positions from matplotlib's own axis.

`plotforge::scale::log_ticks` must place the same major and minor ticks that a
matplotlib log axis places. This script draws a log axis over a set of view
intervals and asks the axis for the ticks it would draw (`get_xticks()` and
`get_xticks(minor=True)`, which matplotlib filters to the view interval). The
positions go to a JSON fixture that `crates/plotforge/tests/log_ticks.rs`
compares `log_ticks` against.

Regenerate the fixture:

    .venv-bench/bin/python scripts/logtick_reference.py

Check that the fixture is current (CI does this):

    python scripts/logtick_reference.py --check
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

CASES = [
    (0.9523809523809523, 1050.0),  # `log_pad(1, 1000)`: the padded auto limits
    (1.0, 1000.0),
    (1.0, 1.0e6),
    (3.0, 40.0),  # one decade tick only
    (1.0e-9, 1.0e-6),
    (0.37, 810.0),  # non-round bounds
    (1.0e12, 1.0e15),
    (2.5, 7.5),  # no decade tick inside the view
]

OUT = (
    Path(__file__).resolve().parent.parent
    / "crates/plotforge/tests/golden/log_ticks_reference.json"
)


def build() -> dict:
    figure, axes = plt.subplots()
    axes.set_xscale("log")
    cases = []
    for lo, hi in CASES:
        axes.set_xlim(lo, hi)
        figure.canvas.draw()

        def inside(values):
            # `get_xticks` returns the locator's full set; the axis only draws
            # the ones in the view interval. Filter the same way.
            return [
                float(value)
                for value in values
                if lo * (1 - 1e-12) <= value <= hi * (1 + 1e-12)
            ]

        cases.append(
            {
                "min": lo,
                "max": hi,
                "major": inside(axes.get_xticks()),
                "minor": inside(axes.get_xticks(minor=True)),
            }
        )
    plt.close(figure)
    return {
        "source": (
            f"matplotlib {matplotlib.__version__} log axis "
            "(get_xticks filtered to the view interval)"
        ),
        "cases": cases,
    }


def main() -> int:
    reference = build()
    text = json.dumps(reference, indent=2) + "\n"
    if "--check" in sys.argv[1:]:
        current = OUT.read_text() if OUT.exists() else ""
        if current != text:
            print(f"{OUT} is stale; regenerate with scripts/logtick_reference.py")
            return 1
        print(f"{OUT.name}: matches matplotlib {matplotlib.__version__}")
        return 0
    OUT.write_text(text)
    print(f"wrote {OUT.relative_to(Path.cwd())}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
