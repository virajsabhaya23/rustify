//! Small statistical helpers used by the marks: binning, quartiles, contours
//! and violin densities.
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
