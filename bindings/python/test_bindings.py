"""Smoke test for the rustify Python extension.

Run after `maturin develop --release` (or after installing a built wheel):

    python test_bindings.py

It is deliberately an assertion script, not pytest: the bindings are a thin
translation layer, and the Python suite of record would need numpy to be worth
maintaining. The Rust side owns the real tests.
"""

import math
import os
import tempfile

import rustify


def test_figure_svg_pdf():
    fig = rustify.Figure(4.0, 3.0)
    fig.title("Smoke $\\sigma^2$")
    fig.xlabel("x")
    fig.ylabel("y")
    fig.line([0.0, 1.0, 2.0], [0.0, 1.0, 4.0], color="#0072B2", width=1.5, label="line")
    fig.scatter([0.0, 1.0, 2.0], [0.1, 0.9, 3.9], color="#D55E00", size=20.0)
    fig.legend()
    fig.grid()

    svg = fig.svg()
    assert "<?xml" in svg[:120] or svg.lstrip().startswith("<svg"), svg[:80]
    assert "<path" in svg
    assert "Smoke" in svg
    assert "</svg>" in svg

    pdf = bytes(fig.pdf())
    assert pdf.startswith(b"%PDF-1."), pdf[:8]
    assert b"%%EOF" in pdf[-32:]
    assert len(pdf) > 1000

    with tempfile.TemporaryDirectory() as directory:
        svg_path = os.path.join(directory, "figure.svg")
        pdf_path = os.path.join(directory, "figure.pdf")
        fig.save_svg(svg_path)
        fig.save_pdf(pdf_path)
        assert os.path.getsize(svg_path) > 500
        assert os.path.getsize(pdf_path) > 1000


def test_bar_and_hist():
    bars = rustify.Figure(3.0, 2.0)
    bars.bar(["a", "b", "c"], [3.0, 5.0, 2.0])
    assert "<rect" in bars.svg()

    hist = rustify.Figure(3.0, 2.0)
    hist.hist([1.0, 2.0, 2.0, 3.0, 3.0, 3.0, 4.0], bins=3)
    assert "<rect" in hist.svg()


def test_numerics():
    assert abs(rustify.normal_cdf(0.0) - 0.5) < 1e-12
    assert abs(rustify.normal_cdf(1.96) - 0.9750021048517795) < 1e-12
    assert abs(rustify.normal_cdf(1.0, 1.0, 2.0) - 0.5) < 1e-12
    assert abs(rustify.erf(0.0)) < 1e-12
    assert abs(rustify.erf(1.0) - 0.8427007929497149) < 1e-12
    assert abs(rustify.ln_gamma(5.0) - math.lgamma(5.0)) < 1e-12


def test_ols_summary():
    csv = "y,x\n2,1\n4,2\n5,3\n4,4\n5,5\n"
    report = rustify.ols_summary(csv, "y ~ x")
    assert "R" in report
    assert "x" in report


if __name__ == "__main__":
    test_figure_svg_pdf()
    test_bar_and_hist()
    test_numerics()
    test_ols_summary()
    print("bindings ok: svg/pdf, bar/hist, numerics, ols summary")
