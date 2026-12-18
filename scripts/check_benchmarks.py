#!/usr/bin/env python3
"""Check that the published benchmark tables are honest and in sync.

`docs/benchmarks.md` is the canonical table. `README.md` mirrors twelve of its
rows and `site/index.html` mirrors ten. Each restates a ratio derived from two
measured numbers, so each can drift: a re-measured value can leave a stale ratio,
and a re-measured mirrored row can stop matching the canonical one. This script
parses all three tables, recomputes every ratio from the stated values (within
display rounding), and requires every README and site row to match exactly one
canonical row.

Run in CI. No third-party dependencies.
"""

from __future__ import annotations

import re
import sys
from html import unescape
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CANONICAL = ROOT / "docs" / "benchmarks.md"
README = ROOT / "README.md"
SITE = ROOT / "site" / "index.html"

UNITS = {"ns": 1e-9, "µs": 1e-6, "ms": 1e-3, "s": 1.0}
# A ratio stated to two decimals can differ from the recomputed one by ~1%.
RATIO_TOLERANCE = 0.02


def numbers(cell: str) -> tuple[float, str, str] | None:
    """First `<number><unit>` in a cell: the printed value, its unit, its digits."""
    match = re.search(r"([0-9]+(?:\.[0-9]+)?)\s*(ns|µs|ms|s)\b", cell)
    if not match:
        return None
    return float(match.group(1)), match.group(2), match.group(1)


def seconds(measured: tuple[float, str, str]) -> float:
    return measured[0] * UNITS[measured[1]]


def significant_digits(token: str) -> int:
    """Digits shown by a display token: `0.64` -> 2, `16.4` -> 3, `130` -> 3."""
    whole, _, fraction = token.partition(".")
    return len(whole.lstrip("0")) + len(fraction)


def stated_ratio(cell: str) -> float | None:
    match = re.search(r"([0-9]+(?:\.[0-9]+)?)\s*×", cell.replace("*", ""))
    return float(match.group(1)) if match else None


def rows(
    path: Path,
) -> list[tuple[str, tuple[float, str, str], tuple[float, str, str], float | None]]:
    """Rows of the form `| workload | Rust | Python | ratio | ...` with both sides."""
    parsed = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.startswith("|"):
            continue
        cells = [cell.strip() for cell in line.strip().strip("|").split("|")]
        if len(cells) < 4:
            continue
        rust, python, ratio = numbers(cells[1]), numbers(cells[2]), stated_ratio(cells[3])
        if rust is None or python is None:
            continue
        parsed.append((cells[0], rust, python, ratio))
    return parsed


def renders_as(canonical: float, token: str) -> bool:
    """True when the canonical value rounds to a mirrored table's displayed value."""
    rounded = float(f"{canonical:.{significant_digits(token)}g}")
    return rounded == float(token)


def site_rows(
    path: Path,
) -> list[tuple[str, tuple[float, str, str], tuple[float, str, str], float | None]]:
    """Rows of the site's HTML benchmark table with the same shape as `rows`."""
    parsed = []
    for row in re.findall(r"<tr>(.*?)</tr>", path.read_text(encoding="utf-8"), flags=re.S):
        if 'scope="row"' not in row:
            continue
        raw_cells = re.findall(r"<t[hd][^>]*>(.*?)</t[hd]>", row, flags=re.S)
        if len(raw_cells) < 4:
            continue
        cells = [
            " ".join(unescape(re.sub(r"<[^>]+>", " ", cell)).split()) for cell in raw_cells
        ]
        rust, python, ratio = numbers(cells[1]), numbers(cells[2]), stated_ratio(cells[3])
        if rust is None or python is None:
            continue
        parsed.append((cells[0], rust, python, ratio))
    return parsed


def main() -> int:
    canonical = rows(CANONICAL)
    readme = rows(README)
    site = site_rows(SITE)
    errors: list[str] = []

    if len(canonical) < 10:
        errors.append(f"{CANONICAL}: parsed only {len(canonical)} measured rows")
    if len(readme) < 10:
        errors.append(f"{README}: parsed only {len(readme)} measured rows")
    if len(site) < 8:
        errors.append(f"{SITE}: parsed only {len(site)} measured rows")

    for source, table in ((CANONICAL, canonical), (README, readme), (SITE, site)):
        for label, rust, python, ratio in table:
            computed = seconds(python) / seconds(rust)
            if ratio is None:
                errors.append(f"{source.name}: '{label}' has no ratio")
            elif abs(computed - ratio) > RATIO_TOLERANCE * ratio:
                errors.append(
                    f"{source.name}: '{label}' states {ratio:g}× but "
                    f"{computed:.3f}× follows from its own values"
                )

    for source, table in ((README, readme), (SITE, site)):
        for label, rust, python, _ in table:
            matches = [
                row
                for row in canonical
                if row[1][1] == rust[1]
                and row[2][1] == python[1]
                and renders_as(row[1][0], rust[2])
                and renders_as(row[2][0], python[2])
            ]
            if len(matches) != 1:
                errors.append(
                    f"{source.name}: '{label}' ({rust[2]} {rust[1]} / "
                    f"{python[2]} {python[1]}) matches {len(matches)} rows in "
                    f"{CANONICAL.name}; re-measure it or remove it"
                )

    if errors:
        print("benchmark tables are inconsistent:", file=sys.stderr)
        for error in errors:
            print(f"  - {error}", file=sys.stderr)
        return 1
    print(
        f"ok: {len(canonical)} canonical rows, {len(readme)} README rows, "
        f"{len(site)} site rows, ratios recomputed and cross-checked"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
