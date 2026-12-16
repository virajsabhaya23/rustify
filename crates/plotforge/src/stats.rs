//! Small statistical helpers used by the marks: binning (1D, 2D and hexagonal),
//! stream-graph stacking, quartiles, contours and violin densities.
//!
//! These are deliberately minimal and dependency-free. They are not a statistics
//! library (see the `statforge` crate in this workspace for that); they exist so
//! a histogram or box plot draws the same numbers a reader would compute by hand.

/// Minimum and maximum of the finite values.
#[must_use]
pub fn min_max(values: &[f64]) -> Option<(f64, f64)> {
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    let mut seen = false;
    for value in values {
        if value.is_finite() {
            low = low.min(*value);
            high = high.max(*value);
            seen = true;
        }
    }
    if seen { Some((low, high)) } else { None }
}

/// Linear-interpolated quantile of an **already sorted** slice (`NumPy` default).
///
/// ```
/// use plotforge::stats::quantile_sorted;
/// assert_eq!(quantile_sorted(&[1.0, 2.0, 3.0, 4.0], 0.5), 2.5);
/// ```
#[must_use]
pub fn quantile_sorted(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let q = q.clamp(0.0, 1.0);
    let position = q * (sorted.len() - 1) as f64;
    let lower = position.floor() as usize;
    let upper = position.ceil() as usize;
    if lower == upper {
        return sorted[lower];
    }
    let fraction = position - lower as f64;
    sorted[lower] * (1.0 - fraction) + sorted[upper] * fraction
}

/// Quantiles of unsorted values (copies and sorts internally).
#[must_use]
pub fn quantiles(values: &[f64], quantiles: &[f64]) -> Vec<f64> {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    sorted.sort_by(f64::total_cmp);
    quantiles
        .iter()
        .map(|q| quantile_sorted(&sorted, *q))
        .collect()
}

/// Tukey five-number summary plus outliers.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxStats {
    /// 25th percentile.
    pub q1: f64,
    /// Median.
    pub median: f64,
    /// 75th percentile.
    pub q3: f64,
    /// Mean.
    pub mean: f64,
    /// Lowest value inside 1.5 IQR.
    pub whisker_low: f64,
    /// Highest value inside 1.5 IQR.
    pub whisker_high: f64,
    /// Values outside the whiskers.
    pub outliers: Vec<f64>,
}

impl BoxStats {
    /// Interquartile range.
    #[must_use]
    pub fn iqr(&self) -> f64 {
        self.q3 - self.q1
    }
}

/// Compute a box plot summary with the 1.5 IQR rule.
///
/// ```
/// use plotforge::stats::box_stats;
/// let stats = box_stats(&[1.0, 2.0, 3.0, 4.0, 100.0]).unwrap();
/// assert_eq!(stats.median, 3.0);
/// assert!(stats.outliers.contains(&100.0));
/// ```
#[must_use]
pub fn box_stats(values: &[f64]) -> Option<BoxStats> {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(f64::total_cmp);
    let q1 = quantile_sorted(&sorted, 0.25);
    let median = quantile_sorted(&sorted, 0.5);
    let q3 = quantile_sorted(&sorted, 0.75);
    let iqr = q3 - q1;
    let low_fence = q1 - 1.5 * iqr;
    let high_fence = q3 + 1.5 * iqr;
    let mut whisker_low = f64::INFINITY;
    let mut whisker_high = f64::NEG_INFINITY;
    let mut outliers = Vec::new();
    for value in &sorted {
        if *value < low_fence || *value > high_fence {
            outliers.push(*value);
        } else {
            whisker_low = whisker_low.min(*value);
            whisker_high = whisker_high.max(*value);
        }
    }
    if !whisker_low.is_finite() {
        whisker_low = q1;
    }
    if !whisker_high.is_finite() {
        whisker_high = q3;
    }
    let mean = sorted.iter().sum::<f64>() / sorted.len() as f64;
    Some(BoxStats {
        q1,
        median,
        q3,
        mean,
        whisker_low,
        whisker_high,
        outliers,
    })
}

/// A Gaussian kernel-density estimate sampled on a grid.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kde {
    /// Evaluation points, from the data minimum to its maximum.
    pub grid: Vec<f64>,
    /// Density at each grid point, in per-data-unit probability.
    pub density: Vec<f64>,
}

/// Gaussian kernel density estimate with Scott's rule for the bandwidth.
///
/// `points` is clamped to `2..=1024`. Returns `None` when there are fewer than
/// two finite values or they do not vary: a zero bandwidth has no density.
/// The bandwidth is `sigma * n^(-1/5)` with `sigma` the sample standard
/// deviation (`n - 1`), matching `scipy.stats.gaussian_kde`'s default (which
/// uses the same Scott factor for one dimension).
///
/// ```
/// use plotforge::stats::gaussian_kde;
/// let kde = gaussian_kde(&[0.0, 1.0, 2.0, 3.0], 5).unwrap();
/// assert_eq!(kde.grid.len(), 5);
/// assert!(kde.density.iter().all(|d| *d > 0.0));
/// ```
#[must_use]
pub fn gaussian_kde(values: &[f64], points: usize) -> Option<Kde> {
    let data: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    let n = data.len();
    if n < 2 {
        return None;
    }
    let mean = data.iter().sum::<f64>() / n as f64;
    let variance = data.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1) as f64;
    let sigma = variance.sqrt();
    if !(sigma.is_finite() && sigma > 0.0) {
        return None;
    }
    let bandwidth = sigma * (n as f64).powf(-0.2);
    let (low, high) = min_max(&data)?;
    let count = points.clamp(2, 1024);
    let scale = 1.0 / (n as f64 * bandwidth * std::f64::consts::TAU.sqrt());
    let mut grid = Vec::with_capacity(count);
    let mut density = Vec::with_capacity(count);
    for index in 0..count {
        let t = index as f64 / (count - 1) as f64;
        let x = low + (high - low) * t;
        let sum: f64 = data
            .iter()
            .map(|v| {
                let u = (x - v) / bandwidth;
                (-0.5 * u * u).exp()
            })
            .sum();
        grid.push(x);
        density.push(sum * scale);
    }
    Some(Kde { grid, density })
}

/// Histogram edges and counts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Histogram {
    /// Bin edges, `counts.len() + 1` values.
    pub edges: Vec<f64>,
    /// Count per bin.
    pub counts: Vec<f64>,
}

impl Histogram {
    /// Bin width (uniform bins).
    #[must_use]
    pub fn width(&self) -> f64 {
        if self.edges.len() >= 2 {
            self.edges[1] - self.edges[0]
        } else {
            0.0
        }
    }
}

/// Bin values into a histogram. `bins == 0` selects the Freedman–Diaconis rule.
///
/// ```
/// use plotforge::stats::histogram;
/// let hist = histogram(&[0.0, 0.1, 0.2, 0.9, 1.0], 5);
/// assert_eq!(hist.counts.len(), 5);
/// assert_eq!(hist.counts.iter().sum::<f64>(), 5.0);
/// ```
#[must_use]
pub fn histogram(values: &[f64], bins: usize) -> Histogram {
    let finite: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    let Some((low, high)) = min_max(&finite) else {
        return Histogram::default();
    };
    let (low, high) = if (high - low).abs() < 1e-12 {
        let pad = if low.abs() > 1e-9 {
            low.abs() * 0.05
        } else {
            0.5
        };
        (low - pad, high + pad)
    } else {
        (low, high)
    };
    let count = if bins == 0 {
        freedman_diaconis(&finite, high - low)
    } else {
        bins
    }
    .clamp(1, 512);
    let width = (high - low) / count as f64;
    let mut edges = Vec::with_capacity(count + 1);
    for index in 0..=count {
        edges.push(low + width * index as f64);
    }
    let mut counts = vec![0.0; count];
    for value in &finite {
        let mut position = ((value - low) / width).floor();
        if !position.is_finite() || position < 0.0 {
            position = 0.0;
        }
        let last = count.saturating_sub(1) as f64;
        if position > last {
            position = last;
        }
        counts[position as usize] += 1.0;
    }
    Histogram { edges, counts }
}

/// A 2D histogram: edges on both axes and one count per cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Histogram2d {
    /// X bin edges, `counts[0].len() + 1` values.
    pub x_edges: Vec<f64>,
    /// Y bin edges, `counts.len() + 1` values.
    pub y_edges: Vec<f64>,
    /// `counts[x][y]`, matching `numpy.histogram2d`'s `(nx, ny)` layout.
    pub counts: Vec<Vec<f64>>,
}

impl Histogram2d {
    /// Cell width on the x axis.
    #[must_use]
    pub fn x_width(&self) -> f64 {
        if self.x_edges.len() >= 2 {
            self.x_edges[1] - self.x_edges[0]
        } else {
            0.0
        }
    }

    /// Cell height on the y axis.
    #[must_use]
    pub fn y_width(&self) -> f64 {
        if self.y_edges.len() >= 2 {
            self.y_edges[1] - self.y_edges[0]
        } else {
            0.0
        }
    }
}

/// Bin paired `(x, y)` samples into a grid, with `numpy.histogram2d`
/// semantics: each axis spans the data minimum to its maximum, the last bin
/// includes the maximum, and a constant axis is widened by `0.5` on each side.
/// Pairs with a non-finite coordinate are dropped. `bins_x == 0` or
/// `bins_y == 0` selects Freedman–Diaconis on that axis; counts are clamped to
/// `1..=512` per axis.
///
/// ```
/// use plotforge::stats::histogram2d;
/// let hist = histogram2d(&[0.0, 1.0, 0.5], &[0.0, 1.0, 0.5], 2, 2);
/// assert_eq!(hist.counts.iter().flatten().sum::<f64>(), 3.0);
/// ```
#[must_use]
pub fn histogram2d(x: &[f64], y: &[f64], bins_x: usize, bins_y: usize) -> Histogram2d {
    let pairs: Vec<(f64, f64)> = x
        .iter()
        .zip(y.iter())
        .filter(|(a, b)| a.is_finite() && b.is_finite())
        .map(|(a, b)| (*a, *b))
        .collect();
    if pairs.is_empty() {
        return Histogram2d::default();
    }
    let xs: Vec<f64> = pairs.iter().map(|pair| pair.0).collect();
    let ys: Vec<f64> = pairs.iter().map(|pair| pair.1).collect();
    let (x_edges, cols) = axis_edges(&xs, bins_x);
    let (y_edges, rows) = axis_edges(&ys, bins_y);
    let mut counts = vec![vec![0.0; rows]; cols];
    for (a, b) in &pairs {
        if let (Some(col), Some(row)) = (bin_index(*a, &x_edges), bin_index(*b, &y_edges)) {
            counts[col][row] += 1.0;
        }
    }
    Histogram2d {
        x_edges,
        y_edges,
        counts,
    }
}

/// Uniform edges and the bin count for one axis of a 2D histogram.
fn axis_edges(values: &[f64], bins: usize) -> (Vec<f64>, usize) {
    let Some((mut low, mut high)) = min_max(values) else {
        return (Vec::new(), 0);
    };
    // `min_max` orders the pair, so equality means a constant axis.
    if low.partial_cmp(&high) == Some(std::cmp::Ordering::Equal) {
        low -= 0.5;
        high += 0.5;
    }
    let range = high - low;
    // A span of two extreme finite values can overflow to infinity; an empty
    // edge list makes the layer unbounded instead of producing NaN edges.
    if !(range.is_finite() && range > 0.0) {
        return (Vec::new(), 0);
    }
    let count = if bins == 0 {
        freedman_diaconis(values, range)
    } else {
        bins
    }
    .clamp(1, 512);
    let width = range / count as f64;
    if !(width.is_finite() && width > 0.0) {
        return (Vec::new(), 0);
    }
    let mut edges = Vec::with_capacity(count + 1);
    for index in 0..=count {
        edges.push(low + width * index as f64);
    }
    (edges, count)
}

/// Index of `value` in uniform `edges`, with the last bin closed.
fn bin_index(value: f64, edges: &[f64]) -> Option<usize> {
    let bins = edges.len().checked_sub(1)?;
    if bins == 0 {
        return None;
    }
    let width = edges[1] - edges[0];
    if !(width.is_finite() && width > 0.0) {
        return None;
    }
    let mut position = ((value - edges[0]) / width).floor();
    if !position.is_finite() || position < 0.0 {
        return None;
    }
    let last = bins as f64 - 1.0;
    if position > last {
        position = last;
    }
    Some(position as usize)
}

/// A hexagonally binned sample set.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HexBin {
    /// Cell centres in data units, every cell including empty ones.
    pub centers: Vec<(f64, f64)>,
    /// Point count per cell, parallel to `centers`.
    pub counts: Vec<f64>,
    /// Binned domain `(xmin, xmax, ymin, ymax)` in data units.
    pub extent: (f64, f64, f64, f64),
    /// Centre-to-centre distance on the x axis (also the hexagon width).
    pub sx: f64,
    /// Centre-to-centre distance on the y axis; a hexagon is `2 * sy / 3` tall.
    pub sy: f64,
}

impl HexBin {
    /// Polygon corners for a cell centred at the origin, in data units, in
    /// matplotlib's order: bottom right, top right, top, top left, bottom
    /// left, bottom.
    #[must_use]
    pub fn corners(&self) -> [(f64, f64); 6] {
        let half = self.sx * 0.5;
        let radius = self.sy / 3.0;
        [
            (half, -radius * 0.5),
            (half, radius * 0.5),
            (0.0, radius),
            (-half, radius * 0.5),
            (-half, -radius * 0.5),
            (0.0, -radius),
        ]
    }
}

/// Bin paired samples into hexagons with matplotlib's `hexbin` geometry.
///
/// `gridsize` is the number of hexagon columns, clamped to `1..=256`; `0`
/// selects the matplotlib default of 100. The number of rows is
/// `floor(gridsize / sqrt(3))`, which makes the hexagons approximately regular.
/// Every cell is returned, including empty ones, as matplotlib does. Pairs with
/// a non-finite coordinate are dropped.
///
/// ```
/// use plotforge::stats::hexbin;
/// let bins = hexbin(&[0.0, 1.0, 0.5], &[0.0, 1.0, 0.5], 6);
/// assert_eq!(bins.counts.iter().sum::<f64>(), 3.0);
/// assert_eq!(bins.centers.len(), bins.counts.len());
/// ```
#[must_use]
pub fn hexbin(x: &[f64], y: &[f64], gridsize: usize) -> HexBin {
    let nx = if gridsize == 0 { 100 } else { gridsize }.clamp(1, 256);
    let ny = ((nx as f64) / 3.0_f64.sqrt()).floor().max(1.0) as usize;
    let pairs: Vec<(f64, f64)> = x
        .iter()
        .zip(y.iter())
        .filter(|(a, b)| a.is_finite() && b.is_finite())
        .map(|(a, b)| (*a, *b))
        .collect();
    if pairs.is_empty() {
        return HexBin::default();
    }
    let (mut xlow, mut xhigh) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut ylow, mut yhigh) = (f64::INFINITY, f64::NEG_INFINITY);
    for (vx, vy) in &pairs {
        xlow = xlow.min(*vx);
        xhigh = xhigh.max(*vx);
        ylow = ylow.min(*vy);
        yhigh = yhigh.max(*vy);
    }
    let (xmin, xmax) = nonsingular(xlow, xhigh, 0.1);
    let (ymin, ymax) = nonsingular(ylow, yhigh, 0.1);
    // matplotlib pads only the x span by a billionth of it, so the maximum x
    // point cannot fall out of the grid through rounding. Its y span is not
    // padded; the extra row keeps the top edge in range.
    let padding = 1e-9 * (xmax - xmin);
    let xmin = xmin - padding;
    let xmax = xmax + padding;
    let sx = (xmax - xmin) / nx as f64;
    let sy = (ymax - ymin) / ny as f64;
    if !(sx.is_finite() && sx > 0.0 && sy.is_finite() && sy > 0.0) {
        return HexBin::default();
    }
    let nx1 = nx + 1;
    let ny1 = ny + 1;
    let mut counts = vec![0.0; nx1 * ny1 + nx * ny];
    for (vx, vy) in &pairs {
        // Two candidate grids: integer centres and half-offset centres. The
        // nearer one owns the point; ties go to the half-offset grid.
        let ix = (vx - xmin) / sx;
        let iy = (vy - ymin) / sy;
        let ix1 = ix.round_ties_even();
        let iy1 = iy.round_ties_even();
        let ix2 = ix.floor();
        let iy2 = iy.floor();
        let d1 = (ix - ix1).powi(2) + 3.0 * (iy - iy1).powi(2);
        let d2 = (ix - ix2 - 0.5).powi(2) + 3.0 * (iy - iy2 - 0.5).powi(2);
        if d1 < d2 {
            if ix1 >= 0.0 && ix1 < nx1 as f64 && iy1 >= 0.0 && iy1 < ny1 as f64 {
                counts[ix1 as usize * ny1 + iy1 as usize] += 1.0;
            }
        } else if ix2 >= 0.0 && ix2 < nx as f64 && iy2 >= 0.0 && iy2 < ny as f64 {
            counts[nx1 * ny1 + ix2 as usize * ny + iy2 as usize] += 1.0;
        }
    }
    let mut centers = Vec::with_capacity(counts.len());
    for i in 0..nx1 {
        for j in 0..ny1 {
            centers.push((xmin + i as f64 * sx, ymin + j as f64 * sy));
        }
    }
    for i in 0..nx {
        for j in 0..ny {
            centers.push((xmin + (i as f64 + 0.5) * sx, ymin + (j as f64 + 0.5) * sy));
        }
    }
    HexBin {
        centers,
        counts,
        extent: (xmin, xmax, ymin, ymax),
        sx,
        sy,
    }
}

/// matplotlib's `_nonsingular`: widen a degenerate range so binning can divide
/// by it. `expander` is the fraction of the endpoint magnitude added per side.
fn nonsingular(low: f64, high: f64, expander: f64) -> (f64, f64) {
    if !low.is_finite() || !high.is_finite() {
        return (-expander, expander);
    }
    let (low, high) = if high < low { (high, low) } else { (low, high) };
    let maxabs = low.abs().max(high.abs());
    if maxabs < (1e6 / 1e-15) * f64::MIN_POSITIVE {
        return (-expander, expander);
    }
    if high - low <= maxabs * 1e-15 {
        if low == 0.0 && high == 0.0 {
            return (-expander, expander);
        }
        return (low - expander * low.abs(), high + expander * high.abs());
    }
    (low, high)
}

/// Stacked stream bands: one lower and one upper edge per series.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamBands {
    /// Lower edge per series; `lower[i][j]` and `upper[i][j]` bracket series `i`.
    pub lower: Vec<Vec<f64>>,
    /// Upper edge per series, parallel to [`StreamBands::lower`].
    pub upper: Vec<Vec<f64>>,
}

/// Baseline rule for [`stream_bands_with`] and [`crate::Axes::stream_with_baseline`].
///
/// The four rules match `matplotlib.axes.Axes.stackplot`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StreamBaseline {
    /// Constant zero baseline: a plain stacked area chart.
    Zero,
    /// Symmetric around zero, sometimes called `ThemeRiver`.
    Sym,
    /// Minimise the sum of the squared slopes between samples.
    ///
    /// This is the baseline used by [`stream_bands`] and [`crate::Axes::stream`].
    #[default]
    Wiggle,
    /// Wiggle weighted by each layer's thickness: the classic streamgraph
    /// layout.
    WeightedWiggle,
}

/// Stack `series` into a stream graph with matplotlib's `wiggle` baseline.
///
/// This is [`stream_bands_with`] with [`StreamBaseline::Wiggle`]. Each series
/// holds values on the same samples. With `m` series the baseline at a sample
/// is `-(1/m) * sum_i y_i * (m - 0.5 - i)`, where `i` runs in layer order; the
/// series are then stacked from it. This is the layout of
/// `matplotlib.axes.Axes.stackplot(..., baseline="wiggle")`. One series
/// reduces to a band centred on zero.
///
/// Series are truncated to the shortest length. A non-finite value at one
/// sample makes every band non-finite there, because both the baseline sum and
/// the running stack propagate it, as `numpy` does.
///
/// ```
/// use plotforge::stats::stream_bands;
/// let bands = stream_bands(&[vec![1.0, 1.0], vec![2.0, 2.0]]);
/// assert_eq!(bands.lower[0], vec![-1.25, -1.25]);
/// assert_eq!(bands.upper[1], vec![1.75, 1.75]);
/// ```
#[must_use]
pub fn stream_bands(series: &[Vec<f64>]) -> StreamBands {
    stream_bands_with(series, StreamBaseline::Wiggle)
}

/// Stack `series` into a stream graph with an explicit baseline rule.
///
/// Each series holds values on the same samples, truncated to the shortest
/// length, and bands are stacked in layer order. The baselines follow
/// `matplotlib.axes.Axes.stackplot`:
///
/// * [`StreamBaseline::Zero`] starts at zero, giving a plain stacked area;
/// * [`StreamBaseline::Sym`] starts at minus half the total at each sample;
/// * [`StreamBaseline::Wiggle`] minimises the squared slope between samples;
/// * [`StreamBaseline::WeightedWiggle`] weights that slope by each layer's
///   relative thickness and carries a cumulative centre, matching matplotlib's
///   classic streamgraph layout.
///
/// With one series, `Zero` starts at zero, so a positive band sits above zero
/// and a negative band sits below it. `Sym` and `Wiggle` centre a single series
/// on zero. `WeightedWiggle` centres it while sample totals stay positive;
/// zero or negative totals follow matplotlib's fallback and can shift the band.
/// Non-finite samples propagate through the stack at that sample;
/// `WeightedWiggle` is cumulative, so a non-finite value also affects later
/// samples, as it does in matplotlib.
///
/// ```
/// use plotforge::stats::{stream_bands_with, StreamBaseline};
/// let series = [vec![1.0, 2.0], vec![2.0, 1.0]];
/// let zero = stream_bands_with(&series, StreamBaseline::Zero);
/// assert_eq!(zero.lower[0], vec![0.0, 0.0]);
/// assert_eq!(zero.upper[0], vec![1.0, 2.0]);
/// let sym = stream_bands_with(&series, StreamBaseline::Sym);
/// assert_eq!(sym.lower[0], vec![-1.5, -1.5]);
/// assert_eq!(sym.upper[1], vec![1.5, 1.5]);
/// ```
#[must_use]
pub fn stream_bands_with(series: &[Vec<f64>], baseline: StreamBaseline) -> StreamBands {
    let m = series.len();
    if m == 0 {
        return StreamBands::default();
    }
    let n = series.iter().map(Vec::len).min().unwrap_or(0);
    let mut lower = vec![vec![0.0; n]; m];
    let mut upper = vec![vec![0.0; n]; m];
    let mut prefix = vec![0.0; m];
    let mut center_running = 0.0;
    for sample in 0..n {
        let mut running = 0.0;
        for (index, values) in series.iter().enumerate() {
            running += values[sample];
            prefix[index] = running;
        }
        let total = running;
        let first_line = match baseline {
            StreamBaseline::Zero => 0.0,
            StreamBaseline::Sym => -total * 0.5,
            StreamBaseline::Wiggle => {
                let weighted: f64 = series
                    .iter()
                    .enumerate()
                    .map(|(index, values)| values[sample] * (m as f64 - 0.5 - index as f64))
                    .sum();
                -weighted / m as f64
            }
            StreamBaseline::WeightedWiggle => {
                let inv_total = if total > 0.0 { 1.0 / total } else { 0.0 };
                let mut center_sum = 0.0;
                for (index, values) in series.iter().enumerate() {
                    let value = values[sample];
                    let below_size = total - prefix[index] + 0.5 * value;
                    let move_up = if sample == 0 {
                        0.5
                    } else {
                        below_size * inv_total
                    };
                    let increase = if sample == 0 {
                        value
                    } else {
                        value - values[sample - 1]
                    };
                    center_sum += (move_up - 0.5) * increase;
                }
                center_running += center_sum;
                center_running - 0.5 * total
            }
        };
        for index in 0..m {
            lower[index][sample] = if index == 0 {
                first_line
            } else {
                prefix[index - 1] + first_line
            };
            upper[index][sample] = prefix[index] + first_line;
        }
    }
    StreamBands { lower, upper }
}

fn freedman_diaconis(values: &[f64], range: f64) -> usize {
    let n = values.len();
    if n < 2 || range <= 0.0 {
        return 1;
    }
    let iqr = {
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        quantile_sorted(&sorted, 0.75) - quantile_sorted(&sorted, 0.25)
    };
    let width = 2.0 * iqr / (n as f64).cbrt();
    if !width.is_finite() || width <= 0.0 {
        // Sturges' rule as a fallback for degenerate IQR.
        return ((n as f64).log2().ceil() as usize + 1).max(1);
    }
    (range / width).ceil() as usize
}

/// Marching-squares contour segments at one level.
///
/// `x` has `cols` values, `y` has `rows` values and `z[j][i]` is the value at
/// `(x[i], y[j])`. Returns connected polylines; open contours are not closed.
///
/// ```
/// use plotforge::stats::contour;
/// let x = [0.0, 1.0];
/// let y = [0.0, 1.0];
/// let z = vec![vec![0.0, 1.0], vec![1.0, 0.0]];
/// let lines = contour(&x, &y, &z, 0.5);
/// assert_eq!(lines.len(), 2);
/// ```
#[must_use]
#[allow(clippy::match_same_arms)]
pub fn contour(x: &[f64], y: &[f64], z: &[Vec<f64>], level: f64) -> Vec<Vec<(f64, f64)>> {
    let rows = y.len().min(z.len());
    if rows < 2 || x.len() < 2 {
        return Vec::new();
    }
    let cols = x.len().min(z[0].len());
    if cols < 2 {
        return Vec::new();
    }
    let mut segments: Vec<[(f64, f64); 2]> = Vec::new();

    for j in 0..rows - 1 {
        if z[j].len() < cols || z[j + 1].len() < cols {
            continue;
        }
        for i in 0..cols - 1 {
            let z00 = z[j][i];
            let z10 = z[j][i + 1];
            let z11 = z[j + 1][i + 1];
            let z01 = z[j + 1][i];
            if ![z00, z10, z11, z01].iter().all(|v| v.is_finite()) {
                continue;
            }
            let mut code = 0u8;
            if z00 >= level {
                code |= 1;
            }
            if z10 >= level {
                code |= 2;
            }
            if z11 >= level {
                code |= 4;
            }
            if z01 >= level {
                code |= 8;
            }
            if code == 0 || code == 15 {
                continue;
            }
            let bottom = || lerp((x[i], y[j]), (x[i + 1], y[j]), z00, z10, level);
            let right = || lerp((x[i + 1], y[j]), (x[i + 1], y[j + 1]), z10, z11, level);
            let top = || lerp((x[i], y[j + 1]), (x[i + 1], y[j + 1]), z01, z11, level);
            let left = || lerp((x[i], y[j]), (x[i], y[j + 1]), z00, z01, level);
            let center_above = (z00 + z10 + z11 + z01) / 4.0 >= level;

            match code {
                1 => segments.push([left(), bottom()]),
                2 => segments.push([bottom(), right()]),
                3 => segments.push([left(), right()]),
                4 => segments.push([right(), top()]),
                5 => {
                    if center_above {
                        segments.push([left(), top()]);
                        segments.push([bottom(), right()]);
                    } else {
                        segments.push([left(), bottom()]);
                        segments.push([right(), top()]);
                    }
                }
                6 => segments.push([bottom(), top()]),
                7 => segments.push([left(), top()]),
                8 => segments.push([top(), left()]),
                9 => segments.push([top(), bottom()]),
                10 => {
                    if center_above {
                        segments.push([left(), bottom()]);
                        segments.push([right(), top()]);
                    } else {
                        segments.push([left(), top()]);
                        segments.push([bottom(), right()]);
                    }
                }
                11 => segments.push([top(), right()]),
                12 => segments.push([left(), right()]),
                13 => segments.push([bottom(), right()]),
                14 => segments.push([left(), bottom()]),
                _ => {}
            }
        }
    }

    chain(segments)
}

fn lerp(a: (f64, f64), b: (f64, f64), za: f64, zb: f64, level: f64) -> (f64, f64) {
    let span = zb - za;
    let t = if span.abs() < 1e-15 {
        0.5
    } else {
        ((level - za) / span).clamp(0.0, 1.0)
    };
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

fn chain(segments: Vec<[(f64, f64); 2]>) -> Vec<Vec<(f64, f64)>> {
    let mut remaining = segments;
    let mut lines: Vec<Vec<(f64, f64)>> = Vec::new();
    while let Some(segment) = remaining.pop() {
        let mut line = vec![segment[0], segment[1]];
        loop {
            let end = *line.last().unwrap_or(&segment[1]);
            if let Some(index) = remaining
                .iter()
                .position(|candidate| close(candidate[0], end))
            {
                let next = remaining.swap_remove(index);
                line.push(next[1]);
            } else if let Some(index) = remaining
                .iter()
                .position(|candidate| close(candidate[1], end))
            {
                let next = remaining.swap_remove(index);
                line.push(next[0]);
            } else {
                break;
            }
        }
        lines.push(line);
    }
    lines
}

fn close(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn min_max_ignores_non_finite() {
        assert_eq!(
            min_max(&[1.0, f64::NAN, 3.0, f64::INFINITY]),
            Some((1.0, 3.0))
        );
        assert_eq!(min_max(&[f64::NAN]), None);
        assert_eq!(min_max(&[]), None);
    }

    #[test]
    fn quartiles_match_hand_computation() {
        let values = [1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(
            quantiles(&values, &[0.0, 0.25, 0.5, 0.75, 1.0]),
            vec![1.0, 2.0, 3.0, 4.0, 5.0]
        );
        let even = [1.0, 2.0, 3.0, 4.0];
        assert_eq!(quantile_sorted(&even, 0.5), 2.5);
        assert_eq!(quantile_sorted(&even, 0.25), 1.75);
    }

    #[test]
    fn box_stats_flags_outliers() {
        let stats = box_stats(&[1.0, 2.0, 3.0, 4.0, 100.0]).unwrap();
        assert_eq!(stats.median, 3.0);
        assert_eq!(stats.whisker_high, 4.0);
        assert_eq!(stats.outliers, vec![100.0]);
        assert!(stats.iqr() > 0.0);
    }

    #[test]
    fn box_stats_single_value() {
        let stats = box_stats(&[7.0]).unwrap();
        assert_eq!(stats.q1, 7.0);
        assert_eq!(stats.median, 7.0);
        assert_eq!(stats.outliers.len(), 0);
        assert!(box_stats(&[]).is_none());
    }

    #[test]
    fn histogram_counts_everything() {
        let values: Vec<f64> = (0..100).map(f64::from).collect();
        let hist = histogram(&values, 10);
        assert_eq!(hist.counts.len(), 10);
        assert_eq!(hist.counts.iter().sum::<f64>(), 100.0);
        assert!((hist.width() - 9.9).abs() < 1e-9);
        assert_eq!(hist.counts[0], 10.0);
    }

    #[test]
    fn histogram_constant_data_expands() {
        let hist = histogram(&[5.0; 10], 4);
        assert_eq!(hist.counts.len(), 4);
        assert_eq!(hist.counts.iter().sum::<f64>(), 10.0);
    }

    #[test]
    fn histogram_freedman_diaconis_is_sane() {
        let values: Vec<f64> = (0..1000).map(|i| f64::sin(f64::from(i))).collect();
        let hist = histogram(&values, 0);
        assert!(!hist.counts.is_empty() && hist.counts.len() <= 512);
        assert_eq!(hist.counts.iter().sum::<f64>(), 1000.0);
    }

    #[test]
    fn histogram2d_counts_the_pairs() {
        let x = [0.0, 0.0, 1.0, 1.0, 0.5];
        let y = [0.0, 1.0, 0.0, 1.0, 0.5];
        let hist = histogram2d(&x, &y, 2, 2);
        assert_eq!(hist.counts, vec![vec![1.0, 1.0], vec![1.0, 2.0]]);
        assert_eq!(hist.counts.iter().flatten().sum::<f64>(), 5.0);
        assert_eq!(hist.x_width(), 0.5);
        assert_eq!(hist.y_width(), 0.5);
    }

    #[test]
    fn histogram2d_drops_non_finite_pairs() {
        let x = [0.0, f64::NAN, 1.0, f64::INFINITY];
        let y = [0.0, 1.0, 1.0, 1.0];
        let hist = histogram2d(&x, &y, 4, 4);
        assert_eq!(hist.counts.iter().flatten().sum::<f64>(), 2.0);
        assert_eq!(
            histogram2d(&[f64::NAN], &[0.0], 4, 4).counts,
            Vec::<Vec<f64>>::new()
        );
    }

    #[test]
    fn histogram2d_constant_axis_expands_by_half() {
        let hist = histogram2d(&[2.0; 3], &[0.0, 1.0, 2.0], 2, 2);
        assert_eq!(hist.x_edges, vec![1.5, 2.0, 2.5]);
        assert_eq!(hist.y_edges, vec![0.0, 1.0, 2.0]);
    }

    #[test]
    fn histogram2d_freedman_diaconis_is_sane() {
        let values: Vec<f64> = (0..100).map(|i| f64::sin(f64::from(i))).collect();
        let hist = histogram2d(&values, &values, 0, 0);
        assert_ne!(hist.counts, Vec::<Vec<f64>>::new());
        assert_eq!(hist.counts[0].len(), hist.x_edges.len() - 1);
        assert_eq!(hist.counts.iter().flatten().sum::<f64>(), 100.0);
    }

    #[test]
    fn hexbin_counts_every_pair_once() {
        let values: Vec<f64> = (0..100).map(|i| f64::from(i) / 10.0).collect();
        let bins = hexbin(&values, &values, 8);
        assert_eq!(bins.counts.iter().sum::<f64>(), 100.0);
        assert_eq!(bins.centers.len(), bins.counts.len());
        // Empty cells are kept: matplotlib returns the whole grid.
        assert!(bins.counts.contains(&0.0));
        for (x, y) in &bins.centers {
            assert!(*x >= bins.extent.0 && *x <= bins.extent.1);
            assert!(*y >= bins.extent.2 && *y <= bins.extent.3);
        }
    }

    #[test]
    fn hexbin_constant_data_expands() {
        let bins = hexbin(&[2.0; 5], &[-1.0; 5], 4);
        assert!((bins.extent.0 - 1.8).abs() < 1e-9);
        assert!((bins.extent.1 - 2.2).abs() < 1e-9);
        assert!((bins.extent.2 + 1.1).abs() < 1e-9);
        assert!((bins.extent.3 + 0.9).abs() < 1e-9);
        assert_eq!(bins.counts.iter().sum::<f64>(), 5.0);
        assert_eq!(hexbin(&[], &[], 8).centers, Vec::<(f64, f64)>::new());
    }

    #[test]
    fn stream_bands_stack_in_order() {
        let bands = stream_bands(&[vec![1.0, 1.0], vec![2.0, 2.0], vec![3.0, 3.0]]);
        // m = 3: baseline = -(1*2.5 + 2*1.5 + 3*0.5) / 3 = -7 / 3.
        let baseline = -7.0 / 3.0;
        assert!((bands.lower[0][0] - baseline).abs() < 1e-15);
        assert!((bands.upper[0][0] - (baseline + 1.0)).abs() < 1e-15);
        for index in 1..3 {
            assert_eq!(bands.lower[index][0], bands.upper[index - 1][0]);
        }
        assert!((bands.upper[2][0] - (baseline + 6.0)).abs() < 1e-15);
    }

    #[test]
    fn stream_bands_single_series_is_centred() {
        let bands = stream_bands(&[vec![2.0, 4.0]]);
        assert_eq!(bands.lower, vec![vec![-1.0, -2.0]]);
        assert_eq!(bands.upper, vec![vec![1.0, 2.0]]);
    }

    #[test]
    fn stream_bands_propagate_non_finite_samples() {
        let bands = stream_bands(&[vec![1.0, f64::NAN, 3.0], vec![2.0, 2.0, 2.0]]);
        assert!(bands.lower[0][1].is_nan() && bands.upper[1][1].is_nan());
        assert_eq!((bands.lower[0][0], bands.upper[1][0]), (-1.25, 1.75));
        assert_eq!((bands.lower[0][2], bands.upper[1][2]), (-2.75, 2.25));
    }

    #[test]
    fn stream_baselines_choose_the_first_line() {
        let series = [vec![1.0, 1.0], vec![2.0, 2.0], vec![3.0, 3.0]];
        let zero = stream_bands_with(&series, StreamBaseline::Zero);
        assert_eq!(zero.lower[0], vec![0.0, 0.0]);
        assert_eq!(zero.upper[2], vec![6.0, 6.0]);

        let sym = stream_bands_with(&series, StreamBaseline::Sym);
        assert_eq!(sym.lower[0], vec![-3.0, -3.0]);
        assert_eq!(sym.upper[2], vec![3.0, 3.0]);

        assert_eq!(StreamBaseline::default(), StreamBaseline::Wiggle);
        assert_eq!(
            stream_bands_with(&series, StreamBaseline::Wiggle),
            stream_bands(&series)
        );
    }

    #[test]
    fn weighted_wiggle_matches_matplotlib_hand_values() {
        let series = [vec![1.0, 2.0], vec![2.0, 1.0]];
        let bands = stream_bands_with(&series, StreamBaseline::WeightedWiggle);
        assert_eq!(bands.lower[0][0], -1.5);
        assert_eq!(bands.upper[1][0], 1.5);
        assert!((bands.lower[0][1] + 1.0).abs() < 1e-15);
        assert!((bands.upper[0][1] - 1.0).abs() < 1e-15);
        assert!((bands.lower[1][1] - 1.0).abs() < 1e-15);
        assert!((bands.upper[1][1] - 2.0).abs() < 1e-15);

        // A zero total must not divide by zero or leak NaN.
        let cancelling = [vec![1.0, 1.0], vec![-1.0, 1.0]];
        let bands = stream_bands_with(&cancelling, StreamBaseline::WeightedWiggle);
        assert_eq!(bands.lower[0][0], 0.0);
        assert_eq!(bands.upper[1][0], 0.0);
        assert!((bands.lower[0][1] + 1.5).abs() < 1e-15);
        assert!((bands.upper[1][1] - 0.5).abs() < 1e-15);
    }

    #[test]
    fn weighted_wiggle_carries_non_finite_samples() {
        let series = [vec![1.0, f64::NAN, 3.0], vec![2.0, 2.0, 2.0]];
        for baseline in [
            StreamBaseline::Zero,
            StreamBaseline::Sym,
            StreamBaseline::Wiggle,
        ] {
            let bands = stream_bands_with(&series, baseline);
            assert!(bands.lower[0][0].is_finite(), "{baseline:?} start");
            assert!(bands.lower[1][1].is_nan(), "{baseline:?} gap");
            assert!(bands.upper[1][2].is_finite(), "{baseline:?} end");
        }
        let weighted = stream_bands_with(&series, StreamBaseline::WeightedWiggle);
        assert!(weighted.upper[1][0].is_finite());
        assert!(weighted.lower[0][1].is_nan());
        assert!(weighted.upper[1][2].is_nan());
    }

    #[test]
    fn stream_bands_truncate_to_the_shortest_series() {
        let bands = stream_bands(&[vec![1.0, 2.0, 3.0], vec![1.0]]);
        assert_eq!(bands.lower[0].len(), 1);
        assert_eq!(stream_bands(&[]).lower, Vec::<Vec<f64>>::new());
    }

    #[test]
    fn stream_baselines_handle_empty_and_short_series() {
        for baseline in [
            StreamBaseline::Zero,
            StreamBaseline::Sym,
            StreamBaseline::Wiggle,
            StreamBaseline::WeightedWiggle,
        ] {
            assert_eq!(
                stream_bands_with(&[], baseline).lower,
                Vec::<Vec<f64>>::new()
            );
            let truncated = stream_bands_with(&[vec![1.0, 2.0, 3.0], vec![1.0]], baseline);
            assert_eq!(
                truncated.lower.iter().map(Vec::len).collect::<Vec<_>>(),
                vec![1, 1]
            );
            assert!(
                truncated
                    .lower
                    .iter()
                    .flatten()
                    .all(|value| value.is_finite())
            );
            let empty = stream_bands_with(&[Vec::new(), vec![1.0]], baseline);
            assert_eq!(empty.lower, vec![Vec::<f64>::new(), Vec::<f64>::new()]);
            assert_eq!(empty.upper, vec![Vec::<f64>::new(), Vec::<f64>::new()]);
        }
    }

    #[test]
    fn weighted_wiggle_single_series_non_positive_totals_match_matplotlib() {
        // matplotlib 3.11.2: single series [1, 0, 1] under weighted_wiggle has
        // band centres [0.0, 0.5, 0.5], not a centred band at the zero sample.
        let bands = stream_bands_with(&[vec![1.0, 0.0, 1.0]], StreamBaseline::WeightedWiggle);
        let centers: Vec<f64> = bands.lower[0]
            .iter()
            .zip(&bands.upper[0])
            .map(|(lower, upper)| (lower + upper) / 2.0)
            .collect();
        assert_eq!(centers, vec![0.0, 0.5, 0.5]);
        let negative = stream_bands_with(&[vec![-1.0, 0.0, -1.0]], StreamBaseline::WeightedWiggle);
        assert!(negative.lower[0].iter().all(|value| value.is_finite()));
        assert!(negative.upper[0].iter().all(|value| value.is_finite()));
    }

    #[test]
    fn contour_of_a_plane_is_a_straight_line() {
        let x = [0.0, 1.0, 2.0];
        let y = [0.0, 1.0, 2.0];
        let mut z = Vec::new();
        for j in 0..3 {
            let mut row = Vec::new();
            for i in 0..3 {
                row.push(f64::from(i) + f64::from(j));
            }
            z.push(row);
        }
        let lines = contour(&x, &y, &z, 2.0);
        assert_ne!(lines.len(), 0);
        for line in &lines {
            for (px, py) in line {
                assert!((px + py - 2.0).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn contour_handles_nan() {
        let x = [0.0, 1.0];
        let y = [0.0, 1.0];
        let z = vec![vec![0.0, f64::NAN], vec![1.0, 1.0]];
        assert_eq!(contour(&x, &y, &z, 0.5).len(), 0);
    }

    #[test]
    fn contour_closed_ring() {
        // A radial field has one closed contour around the peak.
        let n = 9;
        let axis: Vec<f64> = (0..n).map(|i| i as f64 - 4.0).collect();
        let mut z = vec![vec![0.0; n]; n];
        for (j, y) in axis.iter().enumerate() {
            for (i, x) in axis.iter().enumerate() {
                z[j][i] = -(x * x + y * y);
            }
        }
        let lines = contour(&axis, &axis, &z, -4.0);
        assert_ne!(lines.len(), 0);
        let longest = lines.iter().map(Vec::len).max().unwrap();
        assert!(longest >= 4, "expected a connected ring, got {lines:?}");
    }
}
