#!/usr/bin/env python3
"""Reference extents for `\\sqrt[n]{...}` from matplotlib's mathtext engine.

matplotlib's mathtext is an independent TeX-subset layout implementation. This
script records the advance width it gives a plain and an indexed radical at
10 pt, plus the scriptscript size it uses for the index. The Rust test
`crates/mathtext/tests/sqrt_index.rs` compares `mathtext`'s width *ratios* with
these values (ratios, not absolute widths: matplotlib uses DejaVu metrics and
this crate uses base-14 Times/Helvetica metrics, so only the relative growth is
comparable).

Regenerate:

    .venv-bench/bin/python scripts/mathtext_sqrt_reference.py

Check in CI:

    python scripts/mathtext_sqrt_reference.py --check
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
    r"$\sqrt{x}$",
    r"$\sqrt[3]{x}$",
    r"$\sqrt[10]{x}$",
    r"$\sqrt[n+1]{x}$",
]
OUT = (
    Path(__file__).resolve().parent.parent
    / "crates/mathtext/tests/golden/sqrt_index_reference.json"
)


def measure(parser: MathTextParser, tex: str) -> dict:
    width, height, depth, glyphs, _rects = parser.parse(
        tex, dpi=72, prop=FontProperties(size=BASE)
    )
    small = [glyph for glyph in glyphs if float(glyph[1]) < BASE - 1e-9]
    return {
        "tex": tex,
        "width": float(width),
        "height": float(height),
        "depth": float(depth),
        "index_size": float(small[0][1]) if small else None,
        "index_x": float(min(glyph[4] for glyph in small)) if small else None,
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
            print(f"{OUT} is stale; regenerate with scripts/mathtext_sqrt_reference.py")
            return 1
        print(f"{OUT.name}: matches matplotlib {matplotlib.__version__}")
        return 0
    OUT.write_text(text)
    print(f"wrote {OUT.relative_to(Path.cwd())}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
