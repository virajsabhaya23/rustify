#!/usr/bin/env python3
"""Reference minor tick positions from matplotlib's `AutoMinorLocator`.

`plotforge::scale::minor_ticks` must place the same minor ticks that a
matplotlib linear axis places. This script fixes the major ticks for a set of
evenly spaced steps and view intervals, then asks the axis for the minor ticks
it would draw (`get_xticks(minor=True)`, which excludes major positions and is
filtered to the view interval). The positions go to a JSON fixture that
`crates/plotforge/tests/minor_ticks.rs` compares `minor_ticks` against.

Regenerate the fixture:

    uv run --with matplotlib==3.11.2 scripts/minortick_reference.py

Check that the fixture is current:

    uv run --with matplotlib==3.11.2 scripts/minortick_reference.py --check
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
from matplotlib.ticker import AutoMinorLocator, FixedLocator  # noqa: E402

CASES = [
    # 2 is not 1, 2.5, 5 or 10, so matplotlib uses 4 parts: 0.5.
    ([0.0, 2.0, 4.0, 6.0, 8.0, 10.0], (0.0, 10.0)),
    # The same majors with a view that starts and ends between majors.
    ([0.0, 2.0, 4.0, 6.0, 8.0, 10.0], (0.3, 9.7)),
    # 2.5 is in the list, so 5 parts: 0.5.
    ([0.0, 2.5, 5.0, 7.5, 10.0], (0.0, 10.0)),
    # Negative majors, 2 again.
    ([-3.0, -1.0, 1.0, 3.0], (-3.0, 3.0)),
    # Step 1: 5 parts, 0.2.
    ([0.0, 1.0, 2.0, 3.0, 4.0], (0.0, 4.0)),
    # Step 20 has mantissa 2: 4 parts, 5.
    ([0.0, 20.0, 40.0, 60.0, 80.0, 100.0], (0.0, 100.0)),
    # Step 0.1 has mantissa 1: 5 parts, 0.02.
    ([0.0, 0.1, 0.2, 0.3, 0.4, 0.5], (0.0, 0.5)),
    # Majors extend beyond the view; only view positions are recorded.
    ([-2.0, 0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 12.0], (0.0, 10.0)),
    # Step 0.5: mantissa 5, 5 parts of 0.1.
    ([0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 4.5, 5.0], (0.0, 5.0)),
    # Step 0.25: mantissa 2.5, 5 parts of 0.05.
    ([0.0, 0.25, 0.5, 0.75, 1.0], (0.0, 1.0)),
    # Step 50: mantissa 5, 5 parts of 10.
    ([0.0, 50.0, 100.0, 150.0, 200.0], (0.0, 200.0)),
]

OUT = (
    Path(__file__).resolve().parent.parent
    / "crates/plotforge/tests/golden/minor_ticks_reference.json"
)


def build() -> dict:
    figure, axes = plt.subplots()
    axes.xaxis.set_minor_locator(AutoMinorLocator())
    cases = []
    for majors, (lo, hi) in CASES:
        axes.set_xlim(lo, hi)
        axes.xaxis.set_major_locator(FixedLocator(majors))
        figure.canvas.draw()
        minor = [
            float(value)
            for value in axes.get_xticks(minor=True)
            if lo - 1e-12 <= value <= hi + 1e-12
        ]
        cases.append(
            {
                "min": lo,
                "max": hi,
                "major": [float(value) for value in majors],
                "minor": minor,
            }
        )
    plt.close(figure)
    return {
        "source": (
            f"matplotlib {matplotlib.__version__} AutoMinorLocator "
            "(FixedLocator majors, get_xticks(minor=True))"
        ),
        "cases": cases,
    }


def main() -> int:
    reference = build()
    text = json.dumps(reference, indent=2) + "\n"
    if "--check" in sys.argv[1:]:
        current = OUT.read_text() if OUT.exists() else ""
        if current != text:
            print(f"{OUT} is stale; regenerate with scripts/minortick_reference.py")
            return 1
        print(f"{OUT.name}: matches matplotlib {matplotlib.__version__}")
        return 0
    OUT.write_text(text)
    print(f"wrote {OUT.relative_to(Path.cwd())}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
