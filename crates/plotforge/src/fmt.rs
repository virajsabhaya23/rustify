//! Deterministic number and string formatting.
//!
//! Every coordinate that reaches a backend goes through [`num`], so a figure is
//! byte-identical across platforms for identical input. This is what makes the
//! golden-file tests meaningful.

/// Normalise negative zero and round-off noise so output is canonical.
///
/// Values with `|x| < 5e-13` snap to `0.0`, and `-0.0` becomes `0.0`.
#[must_use]
pub fn normalize_zero(x: f64) -> f64 {
    if !x.is_finite() {
        return 0.0;
    }
    if x.abs() < 5e-13 {
        return 0.0;
    }
    x
}

/// Format a coordinate with three decimals, canonicalising negative zero.
///
/// ```
/// assert_eq!(plotforge::fmt::num(1.23456), "1.235");
/// assert_eq!(plotforge::fmt::num(-0.0), "0.000");
/// assert_eq!(plotforge::fmt::num(f64::NAN), "0.000");
/// ```
#[must_use]
pub fn num(x: f64) -> String {
    format!("{:.3}", normalize_zero(x))
}

/// Format with an explicit number of decimals.
#[must_use]
pub fn num_prec(x: f64, decimals: usize) -> String {
    format!("{:.*}", decimals.min(12), normalize_zero(x))
}

/// Choose a human tick label for `value`, given the tick `step`.
///
/// Steps with a fractional part get just enough decimals; very large or very
/// small magnitudes switch to scientific notation.
///
/// ```
/// use plotforge::fmt::tick;
/// assert_eq!(tick(0.5, 0.25), "0.5");
/// assert_eq!(tick(100.0, 50.0), "100");
/// assert_eq!(tick(1.5e7, 5.0e6), "1.5e7");
/// ```
#[must_use]
pub fn tick(value: f64, step: f64) -> String {
    let value = normalize_zero(value);
    if value == 0.0 {
        return "0".to_string();
    }
    let magnitude = value.abs();
    if !step.is_finite() || step <= 0.0 {
        return general(value);
    }
    if magnitude >= 1.0e6 || magnitude < 1.0e-4 {
        return scientific(value);
    }
    let decimals = decimals_for_step(step);
    let mut out = format!("{value:.decimals$}");
    if out.contains('.') {
        while out.ends_with('0') {
            out.pop();
        }
        if out.ends_with('.') {
            out.pop();
        }
    }
    if out == "-0" {
        out = "0".to_string();
    }
    out
}

/// Number of decimals needed to represent a step exactly (up to 8).
#[must_use]
pub fn decimals_for_step(step: f64) -> usize {
    if !step.is_finite() || step <= 0.0 {
        return 2;
    }
    let step = step.abs();
    for decimals in 0..=8 {
        let scaled = step * 10f64.powi(i32::try_from(decimals).unwrap_or(12));
        if (scaled - scaled.round()).abs() <= 1e-9 * scaled.max(1.0) {
            return decimals;
        }
    }
    8
}

/// General-purpose formatting: up to six significant digits, trimmed.
#[must_use]
pub fn general(value: f64) -> String {
    let value = normalize_zero(value);
    if value == 0.0 {
        return "0".to_string();
    }
    if value.abs() >= 1.0e6 || value.abs() < 1.0e-4 {
        return scientific(value);
    }
    let mut out = format!("{value:.6}");
    while out.ends_with('0') {
        out.pop();
    }
    if out.ends_with('.') {
        out.pop();
    }
    out
}

/// Scientific notation with a trimmed mantissa.
///
/// ```
/// assert_eq!(plotforge::fmt::scientific(1.5e7), "1.5e7");
/// ```
#[must_use]
pub fn scientific(value: f64) -> String {
    let value = normalize_zero(value);
    if value == 0.0 {
        return "0".to_string();
    }
    let exponent = value.abs().log10().floor() as i32;
    let mantissa = value / 10f64.powi(exponent);
    let mut mantissa_text = format!("{mantissa:.3}");
    while mantissa_text.ends_with('0') {
        mantissa_text.pop();
    }
    if mantissa_text.ends_with('.') {
        mantissa_text.pop();
    }
    format!("{mantissa_text}e{exponent}")
}

/// SI suffix formatting, e.g. `12.3k`, `4.5M`.
#[must_use]
pub fn si(value: f64) -> String {
    let value = normalize_zero(value);
    let magnitude = value.abs();
    let (scale, suffix) = if magnitude >= 1e12 {
        (1e12, "T")
    } else if magnitude >= 1e9 {
        (1e9, "G")
    } else if magnitude >= 1e6 {
        (1e6, "M")
    } else if magnitude >= 1e3 {
        (1e3, "k")
    } else if magnitude >= 1.0 {
        (1.0, "")
    } else if magnitude >= 1e-3 {
        (1e-3, "m")
    } else if magnitude >= 1e-6 {
        (1e-6, "µ")
    } else {
        (1.0, "")
    };
    let mut text = format!("{:.1}", value / scale);
    if text.ends_with(".0") {
        text.truncate(text.len() - 2);
    }
    format!("{text}{suffix}")
}

/// Percentage formatting from a fraction (`0.125` → `12.5%`).
#[must_use]
pub fn percent(fraction: f64, decimals: usize) -> String {
    format!("{:.*}%", decimals.min(6), fraction * 100.0)
}

/// Escape text for XML/SVG content and attribute values.
#[must_use]
pub fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Control characters are not valid XML 1.0.
            c if c.is_control() && c != '\n' && c != '\t' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_zero_is_canonical() {
        assert_eq!(num(-0.0), "0.000");
        assert_eq!(num(-1e-15), "0.000");
    }

    #[test]
    fn non_finite_never_leaks() {
        assert_eq!(num(f64::NAN), "0.000");
        assert_eq!(num(f64::INFINITY), "0.000");
        assert_eq!(tick(f64::NAN, 1.0), "0");
    }

    #[test]
    fn decimals_follow_the_step() {
        assert_eq!(decimals_for_step(1.0), 0);
        assert_eq!(decimals_for_step(0.5), 1);
        assert_eq!(decimals_for_step(0.25), 2);
        assert_eq!(decimals_for_step(2.5), 1);
        assert_eq!(decimals_for_step(0.001), 3);
    }

    #[test]
    fn ticks_are_readable() {
        assert_eq!(tick(0.0, 0.5), "0");
        assert_eq!(tick(2.5, 0.5), "2.5");
        assert_eq!(tick(-3.0, 1.0), "-3");
        assert_eq!(tick(1.0e-5, 1.0e-5), "1e-5");
        assert_eq!(tick(2.0e8, 1.0e8), "2e8");
    }

    #[test]
    fn si_suffixes() {
        assert_eq!(si(999.0), "999");
        assert_eq!(si(1500.0), "1.5k");
        assert_eq!(si(2.5e6), "2.5M");
        assert_eq!(si(0.002), "2m");
    }

    #[test]
    fn percent_rounding() {
        assert_eq!(percent(0.125, 1), "12.5%");
        assert_eq!(percent(0.0, 0), "0%");
    }

    #[test]
    fn xml_escaping() {
        assert_eq!(escape_xml("a < b & c > d"), "a &lt; b &amp; c &gt; d");
        assert_eq!(escape_xml("\"q\""), "&quot;q&quot;");
    }
}
