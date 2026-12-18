#!/usr/bin/env python3
"""Rebuild site/data/pendulum_peaks.csv from the raw Damped Pendulum Dataset.

Usage: python3 scripts/extract_pendulum_peaks.py RAW_DIR OUT_CSV

RAW_DIR is the `cleaned_data` directory from commit
cbf82673641ecd65e902ad5c38a048387649a2a0 of
https://github.com/EnzeXu/Damped_Pendulum_Dataset. The script keeps the peak
rows (`is_peak == 1`) from the three len2 condition files, takes the absolute
value of `angle`, and numbers the peaks from one. No third-party dependencies.
"""

from __future__ import annotations

import csv
import sys
from pathlib import Path

CONDITIONS = (
    ("air", 1),
    ("small_baffle", 2),
    ("large_baffle", 3),
)


def extract(raw: Path, out: Path) -> None:
    with out.open("w", encoding="utf-8", newline="") as handle:
        writer = csv.writer(handle, lineterminator="\n")
        writer.writerow(
            [
                "condition",
                "repeat",
                "pendulum_length_m",
                "peak_index",
                "time_s",
                "abs_angle_rad",
            ]
        )
        for condition, condition_id in CONDITIONS:
            source = raw / f"len2_cond{condition_id}_1.csv"
            peak_index = 0
            with source.open(encoding="utf-8", newline="") as src:
                for row in csv.DictReader(src):
                    if row["is_peak"].strip() != "1":
                        continue
                    peak_index += 1
                    writer.writerow(
                        [
                            condition,
                            1,
                            "0.330",
                            peak_index,
                            f"{float(row['time']):.2f}",
                            f"{abs(float(row['angle'])):.6f}",
                        ]
                    )


def main(argv: list[str]) -> int:
    if len(argv) != 3:
        print(__doc__.splitlines()[2], file=sys.stderr)
        return 2
    raw = Path(argv[1])
    out = Path(argv[2])
    extract(raw, out)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
