//! Python bindings for the rustify crates.
//!
//! The surface is deliberately small: a `Figure` that renders SVG/PDF, four
//! scalar numerics, and `ols_summary`, which returns a statsmodels-style report
//! string. That is enough to move one hot path (or one figure pipeline) to Rust
//! without rewriting a Python program.
//!
//! ```python
//! import rustify
//!
//! fig = rustify.Figure(6.0, 4.0)
//! fig.title("Signal")
//! fig.line([0.0, 1.0, 2.0], [0.0, 1.0, 4.0], color="#0072B2", width=1.6, label="y = x²")
//! fig.save_svg("figure.svg")
//!
//! print(rustify.ols_summary("y,x\n2,1\n4,2\n5,3\n", "y ~ x"))
//! ```

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

fn to_py(error: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(error.to_string())
}

/// A figure that renders to SVG and PDF.
#[pyclass(module = "rustify")]
struct Figure {
    inner: plotforge::Figure,
}

#[pymethods]
impl Figure {
    /// Create a figure of `width` × `height` inches.
    #[new]
    #[pyo3(signature = (width=6.0, height=4.0))]
    fn new(width: f64, height: f64) -> Self {
        Self {
            inner: plotforge::Figure::new(width, height),
        }
    }

    /// Set the axes title (mathtext is supported).
    fn title(&mut self, text: &str) {
        self.inner.axes(0).set_title(text);
    }

    /// Set the x-axis label (mathtext is supported).
    fn xlabel(&mut self, text: &str) {
        self.inner.axes(0).set_xlabel(text);
    }

    /// Set the y-axis label (mathtext is supported).
    fn ylabel(&mut self, text: &str) {
        self.inner.axes(0).set_ylabel(text);
    }

    /// Add a line series.
    #[pyo3(signature = (x, y, color=None, width=None, label=None))]
    fn line(
        &mut self,
        x: Vec<f64>,
        y: Vec<f64>,
        color: Option<&str>,
        width: Option<f64>,
        label: Option<&str>,
    ) {
        let layer = self.inner.axes(0).line(&x, &y);
        if let Some(color) = color {
            layer.color(plotforge::Color::hex(color));
        }
        if let Some(width) = width {
            layer.width(width);
        }
        if let Some(label) = label {
            layer.label(label);
        }
    }

    /// Add a scatter series.
    #[pyo3(signature = (x, y, color=None, size=None, label=None))]
    fn scatter(
        &mut self,
        x: Vec<f64>,
        y: Vec<f64>,
        color: Option<&str>,
        size: Option<f64>,
        label: Option<&str>,
    ) {
        let layer = self.inner.axes(0).scatter(&x, &y);
        if let Some(color) = color {
            layer.color(plotforge::Color::hex(color));
        }
        if let Some(size) = size {
            layer.marker_size(size);
        }
        if let Some(label) = label {
            layer.label(label);
        }
    }

    /// Add a bar series with categorical labels.
    #[pyo3(signature = (labels, values))]
    fn bar(&mut self, labels: Vec<String>, values: Vec<f64>) {
        self.inner.axes(0).bar(&labels, &values);
    }

    /// Add a histogram.
    #[pyo3(signature = (values, bins=20))]
    fn hist(&mut self, values: Vec<f64>, bins: usize) {
        self.inner.axes(0).hist(&values, bins);
    }

    /// Show a legend.
    #[pyo3(signature = (show=true))]
    fn legend(&mut self, show: bool) {
        self.inner.axes(0).legend(show);
    }

    /// Show a grid.
    #[pyo3(signature = (show=true))]
    fn grid(&mut self, show: bool) {
        self.inner.axes(0).grid(show);
    }

    /// Render the figure to an SVG string.
    fn svg(&self) -> String {
        self.inner.svg()
    }

    /// Render the figure to PDF bytes.
    fn pdf<'py>(&self, py: Python<'py>) -> Bound<'py, pyo3::types::PyBytes> {
        pyo3::types::PyBytes::new(py, &self.inner.pdf())
    }

    /// Write the figure to an SVG file.
    fn save_svg(&self, path: &str) -> PyResult<()> {
        self.inner.save_svg(path).map_err(to_py)
    }

    /// Write the figure to a PDF file.
    fn save_pdf(&self, path: &str) -> PyResult<()> {
        self.inner.save_pdf(path).map_err(to_py)
    }
}

/// Error function.
#[pyfunction]
fn erf(x: f64) -> PyResult<f64> {
    numforge::special::erf(x).map_err(to_py)
}

/// Log-gamma.
#[pyfunction]
fn ln_gamma(x: f64) -> PyResult<f64> {
    numforge::special::ln_gamma(x).map_err(to_py)
}

/// Normal CDF.
#[pyfunction]
#[pyo3(signature = (x, mu=0.0, sigma=1.0))]
fn normal_cdf(x: f64, mu: f64, sigma: f64) -> PyResult<f64> {
    use numforge::dist::{Continuous, Normal};
    let normal = Normal::new(mu, sigma).map_err(to_py)?;
    Ok(normal.cdf(x))
}

/// Fit an OLS model from CSV text and return a statsmodels-style summary.
#[pyfunction]
fn ols_summary(csv: &str, formula: &str) -> PyResult<String> {
    let frame = statforge::DataFrame::from_csv_str(csv).map_err(to_py)?;
    let model = statforge::ols(&frame, formula).map_err(to_py)?;
    Ok(format!("{}", model.summary()))
}

#[pymodule]
fn rustify(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<Figure>()?;
    module.add_function(wrap_pyfunction!(erf, module)?)?;
    module.add_function(wrap_pyfunction!(ln_gamma, module)?)?;
    module.add_function(wrap_pyfunction!(normal_cdf, module)?)?;
    module.add_function(wrap_pyfunction!(ols_summary, module)?)?;
    module.add("__version__", env!("CARGO_PKG_VERSION"))?;
    Ok(())
}
