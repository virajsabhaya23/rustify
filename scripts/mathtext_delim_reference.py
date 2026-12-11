#!/usr/bin/env python3
"""Reference extents for `\\left…\\right` from matplotlib's mathtext engine.

matplotlib chooses a pre-built delimiter variant (a different glyph at a
different size); this crate scales the base glyph. The advance widths and font
sizes are therefore not comparable, but the *glyph sequence* and the
*normalised horizontal placement* are: where the body starts relative to the
total width, and where the closing delimiter starts. The fixture records those,
plus the total height of each expression. Coverage and growth are checked
against TeX's rule in the Rust test.

Regenerate:

    .venv-bench/bin/python scripts/mathtext_delim_reference.py

Check in CI:

    python scripts/mathtext_delim_reference.py --check
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
from matplotlib.font_manager import FontProperties  # noqa: E402
from matplotlib.mathtext import MathTextParser  # noqa: E402

BASE = 10.0
CASES = [
    r"$\left( x \right)$",
    r"$\left( \frac{a}{b} \right)$",
    r"$\left[ \frac{\frac{a}{b}}{c} \right]$",
    r"$\left\{ x \right\}$",
    r"$\left. x \right|$",
]
OUT = (
    Path(__file__).resolve().parent.parent
    / "crates/mathtext/tests/golden/delim_reference.json"
)


def measure(parser: MathTextParser, tex: str) -> dict:
    width, height, depth, glyphs, _rects = parser.parse(
        tex, dpi=72, prop=FontProperties(size=BASE)
    )
    return {
        "tex": tex,
        "width": float(width),
        "height": float(height) + float(depth),
        # Glyph tuple: (font, size, character code, glyph index, ox, oy).
        "glyphs": [
            {"ch": chr(glyph[2]), "ox": float(glyph[4])} for glyph in glyphs
        ],
    }


def build() -> dict:
    parser = MathTextParser("path")
    return {
        "source": f"matplotlib {matplotlib.__version__} mathtext (MathTextParser, dpi=72)",
        "base_size": BASE,
        "cases": [measure(parser, tex) for tex in CASES],
    }


def main() -> int:
    reference = build()
    text = json.dumps(reference, indent=2) + "\n"
    if "--check" in sys.argv[1:]:
        current = OUT.read_text() if OUT.exists() else ""
        if current != text:
            print(f"{OUT} is stale; regenerate with scripts/mathtext_delim_reference.py")
            return 1
        print(f"{OUT.name}: matches matplotlib {matplotlib.__version__}")
        return 0
    OUT.write_text(text)
    print(f"wrote {OUT.relative_to(Path.cwd())}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
