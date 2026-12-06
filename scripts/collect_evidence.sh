#!/usr/bin/env bash
# Re-collect the evidence behind docs/gap-analysis.md.
#
# Usage: ./scripts/collect_evidence.sh > /tmp/evidence.txt
#
# Requires: curl, python3, and an authenticated `gh` for the GitHub section.
# The Python list is intentionally slow (1 req/s) to respect pypistats etiquette.

set -euo pipefail

UA="rustify-gap-analysis/0.1 (research; https://github.com/virajsabhaya23/rustify)"

PYPI=(
  matplotlib plotly bokeh seaborn altair panel dash
  scipy statsmodels scikit-learn scikit-image
  opencv-python pillow jupyterlab notebook streamlit
  pydantic requests beautifulsoup4 selenium playwright
  nltk spacy transformers geopandas
)

CRATES=(
  plotters poloto dataviz chartlet plotlars cgrustplot plotly charming
  statrs scirs2 sci-rs argmin ode_solvers peroxide interpx
  inferust backshift linfa anofox-ml-core sklearn-rs datarust smartcore
  evcxr_jupyter scraper fantoccini chromiumoxide validator garde
  image opencv geo gdal ndarray nalgebra datafusion typst
  resvg tiny-skia ndarray-linalg tiny_http
)

REPOS=(
  matplotlib/matplotlib plotly/plotly.py bokeh/bokeh mwaskom/seaborn
  altair-viz/altair holoviz/panel plotly/dash scipy/scipy
  statsmodels/statsmodels scikit-learn/scikit-learn pola-rs/polars
  rust-ml/linfa statrs-dev/statrs argmin-rs/argmin linebender/resvg
  typst/typst evcxr/evcxr burn-rs/burn huggingface/candle
  rust-ndarray/ndarray dimforge/nalgebra
)

echo "# PyPI, last 30 days (pypistats.org)"
for package in "${PYPI[@]}"; do
  curl -s --max-time 20 -H "User-Agent: $UA" \
    "https://pypistats.org/api/packages/${package}/recent" \
    | python3 -c 'import sys,json; d=json.load(sys.stdin); print("%s\t%s" % (d["package"], d["data"]["last_month"]))' \
    || echo "${package}\t(unavailable)"
  sleep 1
done

echo
echo "# crates.io: version, last release, 90-day downloads, total downloads"
for crate in "${CRATES[@]}"; do
  curl -s --max-time 20 -H "User-Agent: $UA" "https://crates.io/api/v1/crates/${crate}" \
    | python3 -c '
import sys, json
data = json.load(sys.stdin)
crate = data.get("crate")
if not crate:
    print("MISSING"); raise SystemExit
version = data["versions"][0] if data.get("versions") else {}
print("%s\t%s\t%s\t%s\t%s" % (crate["name"], version.get("num", "?"), str(version.get("created_at", ""))[:10], crate.get("recent_downloads") or 0, crate["downloads"]))
' || echo "${crate}\t(unavailable)"
  sleep 1
done

echo
echo "# GitHub: stars, last push, archived"
for repo in "${REPOS[@]}"; do
  printf '%s\t' "$repo"
  gh api "repos/${repo}" --jq '"\(.stargazers_count)\t\(.pushed_at[0:10])\t\(.archived)"'
done
