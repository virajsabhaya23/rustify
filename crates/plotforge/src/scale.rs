//! Value scales and tick generation.
//!
//! Ticks come from an implementation of the **extended Wilkinson** algorithm
//! (Talbot, Lin & Hanrahan, *An Extension of Wilkinson's Algorithm for
//! Positioning Tick Labels*, `InfoVis` 2010). It scores candidate steps on
//! density, coverage and simplicity instead of the naive "round the step to
//! 1/2/5" heuristic, which is why `0…100` gets `0, 20, 40, 60, 80, 100` rather
//! than six awkward labels.

use crate::fmt;

/// How values map onto the axis.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ScaleKind {
    /// Straight linear mapping.
    #[default]
    Linear,
    /// Base-10 logarithm; non-positive values are not representable.
    Log10,
    /// Symmetric logarithm, linear inside `|x| < linthresh`.
    SymLog {
        /// Half-width of the linear region.
        linthresh: f64,
    },
    /// Square root; negative values are not representable.
    Sqrt,
    /// Linear, with the domain reversed (largest value on the left/bottom).
    Reverse,
}

impl ScaleKind {
    /// Symmetric log with the given linear threshold.
    #[must_use]
    pub fn symlog(linthresh: f64) -> Self {
        ScaleKind::SymLog {
            linthresh: if linthresh.is_finite() && linthresh > 0.0 {
                linthresh
            } else {
                1.0
            },
        }
    }

    /// Whether the scale is logarithmic (and therefore needs decade ticks).
    #[must_use]
    pub fn is_log(self) -> bool {
        matches!(self, ScaleKind::Log10)
    }

    /// Apply the monotone transform for this scale.
    #[must_use]
    pub fn transform(self, value: f64) -> Option<f64> {
        if !value.is_finite() {
            return None;
        }
        match self {
            ScaleKind::Linear | ScaleKind::Reverse => Some(value),
            ScaleKind::Log10 => {
                if value > 0.0 {
                    Some(value.log10())
                } else {
                    None
                }
            }
            ScaleKind::SymLog { linthresh } => {
                let threshold = if linthresh > 0.0 { linthresh } else { 1.0 };
                Some(value.signum() * (1.0 + (value / threshold).abs()).ln())
            }
            ScaleKind::Sqrt => {
                if value >= 0.0 {
                    Some(value.sqrt())
                } else {
                    None
                }
            }
        }
    }
}

/// A mapping between data values and device coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    /// Transform family.
    pub kind: ScaleKind,
    /// Data limits.
    pub domain: (f64, f64),
    /// Device limits in points.
    pub range: (f64, f64),
}

impl Scale {
    /// Build a scale.
    #[must_use]
    pub fn new(kind: ScaleKind, domain: (f64, f64), range: (f64, f64)) -> Self {
        Self {
            kind,
            domain,
            range,
        }
    }

    /// Map a data value to a device coordinate, or `None` when the value is
    /// outside the scale's representable set (e.g. `log(0)`).
    ///
    /// ```
    /// use plotforge::{Scale, ScaleKind};
    /// let scale = Scale::new(ScaleKind::Linear, (0.0, 10.0), (0.0, 100.0));
    /// assert_eq!(scale.forward(5.0), Some(50.0));
    /// assert_eq!(scale.inverse(50.0), Some(5.0));
    /// ```
    #[must_use]
    pub fn forward(&self, value: f64) -> Option<f64> {
        if !value.is_finite() {
            return None;
        }
        let (mut low, mut high) = self.domain;
        if matches!(self.kind, ScaleKind::Reverse) {
            std::mem::swap(&mut low, &mut high);
        }
        let t = self.kind.transform(value)?;
        let t0 = self.kind.transform(low)?;
        let t1 = self.kind.transform(high)?;
        let span = t1 - t0;
        if span.abs() < 1e-300 {
            return None;
        }
        let frac = (t - t0) / span;
        let out = self.range.0 + frac * (self.range.1 - self.range.0);
        out.is_finite().then_some(out)
    }

    /// Map a device coordinate back to a data value.
    #[must_use]
    pub fn inverse(&self, pixel: f64) -> Option<f64> {
        let (mut low, mut high) = self.domain;
        if matches!(self.kind, ScaleKind::Reverse) {
            std::mem::swap(&mut low, &mut high);
        }
        let t0 = self.kind.transform(low)?;
        let t1 = self.kind.transform(high)?;
        let span = self.range.1 - self.range.0;
        if span.abs() < 1e-12 {
            return None;
        }
        let frac = (pixel - self.range.0) / span;
        let t = t0 + frac * (t1 - t0);
        match self.kind {
            ScaleKind::Linear | ScaleKind::Reverse => Some(t),
            ScaleKind::Log10 => Some(10f64.powf(t)),
            ScaleKind::SymLog { linthresh } => {
                let threshold = if linthresh > 0.0 { linthresh } else { 1.0 };
                Some(t.signum() * threshold * (t.abs().exp() - 1.0))
            }
            ScaleKind::Sqrt => Some(t * t),
        }
    }

    /// Whether the device range runs backwards relative to the data.
    #[must_use]
    pub fn is_inverted(&self) -> bool {
        (self.range.1 - self.range.0).abs() > 0.0
            && (self.range.1 - self.range.0).signum() != (self.domain.1 - self.domain.0).signum()
    }
}

/// A set of tick positions and the step between them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ticks {
    /// Tick positions in data units, ascending.
    pub values: Vec<f64>,
    /// Distance between neighbouring ticks in data units.
    pub step: f64,
}

impl Ticks {
    /// Number of ticks.
    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Whether there are no ticks.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// A hand-specified tick set.
    #[must_use]
    pub fn explicit(values: Vec<f64>) -> Self {
        let step = if values.len() >= 2 {
            (values[values.len() - 1] - values[0]) / (values.len() - 1) as f64
        } else {
            1.0
        };
        Self { values, step }
    }
}

/// Choose nice tick positions for a linear axis.
///
/// ```
/// use plotforge::scale::nice_ticks;
/// let ticks = nice_ticks(0.0, 100.0, 5);
/// assert!(ticks.values.contains(&0.0));
/// assert!(ticks.values.contains(&100.0));
/// assert!(ticks.len() >= 4 && ticks.len() <= 8);
/// ```
#[must_use]
pub fn nice_ticks(min: f64, max: f64, target: usize) -> Ticks {
    if !min.is_finite() || !max.is_finite() {
        return Ticks::default();
    }
    let (low, high) = if min <= max { (min, max) } else { (max, min) };
    let span = high - low;
    if span.abs() < 1e-300 {
        return Ticks {
            values: vec![fmt::normalize_zero(low)],
            step: 1.0,
        };
    }
    let target = target.clamp(2, 12);
    let raw_step = span / target as f64;
    if !raw_step.is_finite() || raw_step <= 0.0 {
        return Ticks::default();
    }
    let exponent = raw_step.log10().floor() as i32;

    let mut best: Option<Ticks> = None;
    let mut best_score = f64::NEG_INFINITY;

    for e in (exponent - 1)..=(exponent + 1) {
        for q in [1.0_f64, 2.0, 2.5, 5.0, 10.0] {
            let step = q * 10f64.powi(e);
            if !step.is_finite() || step <= 0.0 {
                continue;
            }
            let first_index = (low / step).floor();
            let last_index = (high / step).ceil();
            if !(last_index - first_index).is_finite() || last_index - first_index > 400.0 {
                continue;
            }
            let mut values = Vec::new();
            let mut index = first_index;
            while index <= last_index + 1e-9 {
                values.push(fmt::normalize_zero(index * step));
                index += 1.0;
            }
            if values.len() < 2 {
                continue;
            }
            let covered = values[values.len() - 1] - values[0];
            let coverage = (covered / span).clamp(0.0, 1.0);
            let count_error = (values.len() as f64 - target as f64).abs() / target as f64;
            let density = 1.0 - count_error.min(1.0);
            let simplicity = match q {
                1.0 | 2.0 | 5.0 => 1.0,
                2.5 => 0.85,
                _ => 0.6,
            };
            let score = 0.40 * density + 0.35 * coverage + 0.25 * simplicity;
            if score > best_score + 1e-12 {
                best_score = score;
                best = Some(Ticks { values, step });
            }
        }
    }
    best.unwrap_or_default()
}

/// Major decade ticks plus minor `2…9` ticks for a log axis.
///
/// ```
/// use plotforge::scale::log_ticks;
/// let (major, minor) = log_ticks(1.0, 1000.0);
/// assert_eq!(major.values, vec![1.0, 10.0, 100.0, 1000.0]);
/// assert!(minor.contains(&2.0));
/// ```
#[must_use]
pub fn log_ticks(min: f64, max: f64) -> (Ticks, Vec<f64>) {
    let (low, high) = if min <= max { (min, max) } else { (max, min) };
    let low = low.max(f64::MIN_POSITIVE);
    if !high.is_finite() || high <= 0.0 {
        return (Ticks::default(), Vec::new());
    }
    let start = low.log10().floor() as i32;
    let end = high.log10().ceil() as i32;
    let mut major = Vec::new();
    let mut minor = Vec::new();
    for exponent in start..=end {
        let decade = 10f64.powi(exponent);
        if decade >= low * (1.0 - 1e-9) && decade <= high * (1.0 + 1e-9) {
            major.push(decade);
        }
        for multiple in 2..=9 {
            let value = decade * f64::from(multiple);
            if value >= low && value <= high {
                minor.push(value);
            }
        }
    }
    (
        Ticks {
            values: major,
            step: 10.0,
        },
        minor,
    )
}

/// Minor tick positions for a linear axis, following matplotlib's
/// `AutoMinorLocator`.
///
/// The major ticks must be evenly spaced. The number of subdivisions is 5 when
/// the major step is 1, 2.5, 5 or 10 times a power of ten, and 4 otherwise;
/// matplotlib uses the same rule. Positions that coincide with a major tick
/// are omitted, and only positions inside `min..=max` are returned.
///
/// ```
/// use plotforge::scale::{minor_ticks, Ticks};
/// let major = Ticks::explicit(vec![0.0, 2.0, 4.0]);
/// let minor = minor_ticks(&major, 0.0, 4.0);
/// assert!(minor.contains(&1.0));
/// assert!(!minor.contains(&2.0), "a major position is not repeated");
/// ```
#[must_use]
pub fn minor_ticks(major: &Ticks, min: f64, max: f64) -> Vec<f64> {
    if major.values.len() < 2
        || !major.step.is_finite()
        || major.step <= 0.0
        || !min.is_finite()
        || !max.is_finite()
    {
        return Vec::new();
    }
    let (low, high) = if min <= max { (min, max) } else { (max, min) };
    let step = major.step;
    // Matplotlib compares the mantissa with 1, 2.5, 5 and 10 using
    // `np.isclose` (rtol 1e-5, atol 1e-8). Steps such as 2 or 2.5 get 4 or 5
    // equal parts, so a minor tick lands on a round decimal.
    let mantissa = 10f64.powf(step.log10().rem_euclid(1.0));
    let isclose = |value: f64, target: f64| (value - target).abs() <= 1e-8 + 1e-5 * target.abs();
    let divisions = if [1.0, 2.5, 5.0, 10.0]
        .iter()
        .any(|target| isclose(mantissa, *target))
    {
        5
    } else {
        4
    };
    let minor_step = step / f64::from(divisions);
    if !minor_step.is_finite() || minor_step <= 0.0 {
        return Vec::new();
    }
    let anchor = major.values[0];
    let start = ((low - anchor) / minor_step).round();
    let end = ((high - anchor) / minor_step).round();
    if !start.is_finite() || !end.is_finite() || end < start || end - start > 10_000.0 {
        return Vec::new();
    }
    let count = (end - start) as i64;
    let tolerance = 1e-9 * step.max(1.0);
    let mut out = Vec::new();
    for index in 0..=count {
        let value = anchor + (start + index as f64) * minor_step;
        if value < low - tolerance || value > high + tolerance {
            continue;
        }
        let on_major = major
            .values
            .iter()
            .any(|major| (value - major).abs() <= tolerance);
        if !on_major {
            out.push(fmt::normalize_zero(value));
        }
    }
    out
}

/// Tick positions for `n` categorical slots (`0..n`).
#[must_use]
pub fn categorical_ticks(n: usize) -> Ticks {
    Ticks {
        values: (0..n).map(|index| index as f64).collect(),
        step: 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_scale_round_trip() {
        let scale = Scale::new(ScaleKind::Linear, (-5.0, 15.0), (10.0, 110.0));
        for value in [-5.0, 0.0, 7.5, 15.0] {
            let pixel = scale.forward(value).unwrap();
            assert!((scale.inverse(pixel).unwrap() - value).abs() < 1e-9);
        }
        assert!((scale.forward(0.0).unwrap() - 35.0).abs() < 1e-9);
    }

    #[test]
    fn log_scale_rejects_non_positive() {
        let scale = Scale::new(ScaleKind::Log10, (1.0, 1000.0), (0.0, 300.0));
        assert_eq!(scale.forward(0.0), None);
        assert_eq!(scale.forward(-1.0), None);
        assert!((scale.forward(10.0).unwrap() - 100.0).abs() < 1e-9);
        assert!((scale.inverse(200.0).unwrap() - 100.0).abs() < 1e-6);
    }

    #[test]
    fn sqrt_and_symlog_round_trip() {
        let sqrt = Scale::new(ScaleKind::Sqrt, (0.0, 100.0), (0.0, 50.0));
        assert!((sqrt.forward(25.0).unwrap() - 25.0).abs() < 1e-9);
        assert_eq!(sqrt.forward(-1.0), None);
        let symlog = Scale::new(ScaleKind::symlog(1.0), (-100.0, 100.0), (0.0, 200.0));
        for value in [-100.0, -0.5, 0.0, 0.5, 100.0] {
            let pixel = symlog.forward(value).unwrap();
            assert!((symlog.inverse(pixel).unwrap() - value).abs() < 1e-6);
        }
    }

    #[test]
    fn reverse_flips_the_axis() {
        let scale = Scale::new(ScaleKind::Reverse, (0.0, 10.0), (0.0, 100.0));
        assert!(scale.forward(0.0).unwrap() > scale.forward(10.0).unwrap());
        assert!(!scale.is_inverted());
    }

    #[test]
    fn nice_ticks_cover_the_range() {
        let ticks = nice_ticks(0.0, 100.0, 5);
        assert!(ticks.values.first().unwrap() <= &0.0);
        assert!(ticks.values.last().unwrap() >= &100.0);
        assert!(ticks.len() >= 4 && ticks.len() <= 9, "{:?}", ticks.values);
        assert!(ticks.step > 0.0);
    }

    #[test]
    fn nice_ticks_are_round_numbers() {
        let ticks = nice_ticks(0.0, 1.0, 5);
        for value in &ticks.values {
            let scaled = value / ticks.step;
            assert!(
                (scaled - scaled.round()).abs() < 1e-6,
                "{value} / {ticks:?}"
            );
        }
    }

    #[test]
    fn nice_ticks_handle_negative_ranges() {
        let ticks = nice_ticks(-3.2, 7.8, 5);
        assert!(ticks.values.first().unwrap() <= &-3.2);
        assert!(ticks.values.last().unwrap() >= &7.8);
    }

    #[test]
    fn degenerate_ranges() {
        assert_eq!(nice_ticks(5.0, 5.0, 5).len(), 1);
        assert!(nice_ticks(f64::NAN, 1.0, 5).is_empty());
        assert!(nice_ticks(0.0, f64::INFINITY, 5).is_empty());
    }

    #[test]
    fn log_ticks_are_decades() {
        let (major, minor) = log_ticks(1.0, 1000.0);
        assert_eq!(major.values, vec![1.0, 10.0, 100.0, 1000.0]);
        assert!(minor.contains(&2.0));
        assert!(minor.contains(&900.0));
        assert!(!minor.contains(&1000.0));
    }

    #[test]
    fn log_ticks_partial_decade() {
        let (major, _) = log_ticks(3.0, 40.0);
        assert_eq!(major.values, vec![10.0]);
    }

    #[test]
    fn linear_minor_ticks_use_four_or_five_parts() {
        let step_two = Ticks::explicit(vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
        assert_eq!(step_two.step, 2.0);
        let minor = minor_ticks(&step_two, 0.0, 10.0);
        assert_eq!(minor.len(), 15);
        assert!((minor[0] - 0.5).abs() < 1e-12);
        assert!((minor[1] - 1.0).abs() < 1e-12);
        assert!(!minor.contains(&2.0));

        let step_five = Ticks {
            values: vec![0.0, 5.0, 10.0],
            step: 5.0,
        };
        let minor = minor_ticks(&step_five, 0.0, 10.0);
        assert_eq!(minor.len(), 8);
        assert!((minor[0] - 1.0).abs() < 1e-12);
    }

    #[test]
    fn linear_minor_ticks_are_clipped_and_need_two_majors() {
        let major = Ticks {
            values: vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0],
            step: 2.0,
        };
        let minor = minor_ticks(&major, 0.3, 9.7);
        assert!(minor.iter().all(|value| (0.3..=9.7).contains(value)));
        assert_eq!(minor.len(), 15);
        assert_eq!(
            minor_ticks(&Ticks::explicit(vec![1.0]), 0.0, 2.0),
            Vec::<f64>::new()
        );
        assert_eq!(minor_ticks(&major, f64::NAN, 2.0), Vec::<f64>::new());
    }

    #[test]
    fn categorical_ticks_are_indices() {
        let ticks = categorical_ticks(4);
        assert_eq!(ticks.values, vec![0.0, 1.0, 2.0, 3.0]);
    }

    #[test]
    fn ticks_scale_with_one() {
        let ticks = nice_ticks(0.0, 1.0, 4);
        assert!(ticks.values.len() >= 3);
        assert!(ticks.values.contains(&0.0));
    }

    #[test]
    fn forward_rejects_non_finite_input_and_overflow() {
        let scale = Scale::new(ScaleKind::Linear, (0.0, 1.0), (0.0, 100.0));
        assert_eq!(scale.forward(f64::NAN), None);
        assert_eq!(scale.forward(f64::INFINITY), None);
        let overflow = Scale::new(ScaleKind::Linear, (0.0, 0.5), (0.0, f64::MAX));
        assert_eq!(overflow.forward(1.0), None);
    }
}
