#!/usr/bin/env python3
"""Numeric-tolerant comparison for committed JSON reference fixtures.

Reference scripts historically compared their generated JSON with the committed
file byte-for-byte. Matplotlib, NumPy and SciPy can differ in the last bit
between platforms (for example macOS ARM and Linux x86), so `--check` compares
structure, strings and exact integers strictly, and finite numbers with a
small relative/absolute tolerance instead.
"""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path


def _is_number(value: object) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def _differences(
    committed: object,
    generated: object,
    path: str,
    rtol: float,
    atol: float,
    out: list[tuple[str, object, object]],
) -> None:
    if isinstance(committed, bool) or isinstance(generated, bool):
        if type(committed) is not type(generated) or committed != generated:
            out.append((path, committed, generated))
        return
    if _is_number(committed) and _is_number(generated):
        if isinstance(committed, int) and isinstance(generated, int):
            if committed != generated:
                out.append((path, committed, generated))
            return
        want = float(committed)
        got = float(generated)
        if not (math.isfinite(want) and math.isfinite(got)):
            if want != got:
                out.append((path, committed, generated))
            return
        if abs(want - got) > max(atol, rtol * max(abs(want), abs(got))):
            out.append((path, committed, generated))
        return
    if type(committed) is not type(generated):
        out.append((path, committed, generated))
        return
    if isinstance(committed, dict):
        for key in sorted(set(committed) | set(generated)):
            child = f"{path}.{key}"
            if key not in committed or key not in generated:
                out.append((child, committed.get(key), generated.get(key)))
            else:
                _differences(
                    committed[key], generated[key], child, rtol, atol, out
                )
        return
    if isinstance(committed, list):
        if len(committed) != len(generated):
            out.append((f"{path}.length", len(committed), len(generated)))
            return
        for index, (want, got) in enumerate(zip(committed, generated)):
            _differences(want, got, f"{path}[{index}]", rtol, atol, out)
        return
    if committed != generated:
        out.append((path, committed, generated))


def check_file(
    path: Path,
    generated: object,
    regenerate: str,
    *,
    rtol: float = 1e-10,
    atol: float = 1e-12,
) -> bool:
    """Return True when the committed fixture matches `generated`."""
    if not path.exists():
        print(f"{path}: missing; regenerate with {regenerate}", file=sys.stderr)
        return False
    try:
        committed = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as error:
        print(
            f"{path}: invalid JSON ({error}); regenerate with {regenerate}",
            file=sys.stderr,
        )
        return False
    differences: list[tuple[str, object, object]] = []
    _differences(committed, generated, "$", rtol, atol, differences)
    if differences:
        for pointer, want, got in differences[:8]:
            print(
                f"{path}: {pointer}: committed {want!r} vs generated {got!r}",
                file=sys.stderr,
            )
        if len(differences) > 8:
            print(f"{path}: {len(differences) - 8} more differences", file=sys.stderr)
        print(f"{path} is stale; regenerate with {regenerate}", file=sys.stderr)
        return False
    return True
