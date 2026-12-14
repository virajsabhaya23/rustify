#!/usr/bin/env python3
"""Cross-language fixture for the versioned `plotforge` scene payload.

The optional `serde` feature gives `Scene`, `Primitive`, `PathOp`, `Rect`,
`Dash`, `StrokeStyle`, `Color` and `Anchor` `Serialize`/`Deserialize` impls;
`mathtext` supplies the same for `TextRun` and `FontFace`. This script builds a
payload that uses every primitive variant, including a nested group and two
mixed text runs, and writes it as JSON. Python's `json` produces the file; the
Rust test reads it, checks the typed values and requires that Rust serializes
the same value back. A field rename or tag change in Rust therefore fails that
test.

This `--check` run only guards the committed fixture against this script; it
does not read Rust output.

Regenerate:

    .venv-bench/bin/python scripts/scene_reference.py

Check before a merge:

    .venv-bench/bin/python scripts/scene_reference.py --check
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FIXTURE = ROOT / "crates/plotforge/tests/golden/scene_reference.json"


def colour(r: int, g: int, b: int, a: int = 255) -> dict:
    return {"r": r, "g": g, "b": b, "a": a}


def payload() -> dict:
    return {
        "version": 1,
        "scene": {
            "width": 240.0,
            "height": 160.0,
            "background": None,
            "primitives": [
                {
                    "path": {
                        "ops": [
                            {"move_to": [10.0, 20.0]},
                            {"line_to": [40.0, 20.0]},
                            {
                                "cubic_to": {
                                    "x1": 50.0,
                                    "y1": 20.0,
                                    "x2": 60.0,
                                    "y2": 40.0,
                                    "x": 70.0,
                                    "y": 40.0,
                                }
                            },
                            "close",
                        ],
                        "stroke": {
                            "width": 1.25,
                            "color": colour(0, 114, 178),
                            "dash": {"pattern": [3.0, 2.0], "offset": 0.5},
                        },
                        "fill": None,
                    }
                },
                {
                    "rect": {
                        "rect": {"x": 100.0, "y": 20.0, "w": 30.0, "h": 20.0},
                        "fill": colour(230, 159, 0, 128),
                        "stroke": None,
                    }
                },
                {
                    "text": {
                        "x": 120.0,
                        "y": 80.0,
                        "width": 86.5,
                        "runs": [
                            {
                                "x": 0.0,
                                "baseline": 7.0,
                                "text": "ΔT",
                                "face": "serif",
                                "size": 10.0,
                                "italic": False,
                                "bold": True,
                            },
                            {
                                "x": 18.0,
                                "baseline": 7.0,
                                "text": " (K)",
                                "face": "sans_serif",
                                "size": 8.0,
                                "italic": True,
                                "bold": False,
                            },
                        ],
                        "anchor": "middle",
                        "angle": 0.25,
                        "color": colour(17, 20, 24),
                    }
                },
                {
                    "group": {
                        "clip": {"x": 10.0, "y": 100.0, "w": 200.0, "h": 40.0},
                        "children": [
                            {
                                "rect": {
                                    "rect": {
                                        "x": 20.0,
                                        "y": 110.0,
                                        "w": 50.0,
                                        "h": 20.0,
                                    },
                                    "fill": colour(0, 158, 115),
                                    "stroke": None,
                                }
                            },
                            {
                                "path": {
                                    "ops": [
                                        {"move_to": [80.0, 120.0]},
                                        {"line_to": [130.0, 120.0]},
                                    ],
                                    "stroke": {
                                        "width": 0.75,
                                        "color": colour(213, 94, 0),
                                        "dash": None,
                                    },
                                    "fill": None,
                                }
                            },
                        ],
                    }
                },
            ],
        },
    }


def main() -> int:
    text = json.dumps(payload(), indent=2, ensure_ascii=False) + "\n"
    if "--check" in sys.argv:
        expected = FIXTURE.read_text(encoding="utf-8")
        if json.loads(text) != json.loads(expected):
            print("scene_reference.json is stale", file=sys.stderr)
            return 1
        print(f"{FIXTURE.name}: version 1 payload with all primitive variants")
        return 0
    FIXTURE.write_text(text, encoding="utf-8")
    print(f"wrote {FIXTURE}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
