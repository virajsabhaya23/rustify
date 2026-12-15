//! Deterministic number and string formatting.
//!
//! Every coordinate that reaches a backend goes through [`num`] (or its
//! allocation-free sibling [`push_num`]), so a figure is byte-identical across
//! platforms for identical input. This is what makes the golden-file tests
//! meaningful.

use std::fmt::Write as _;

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
    let mut out = String::with_capacity(12);
    push_num(&mut out, x);
    out
}

/// Append a coordinate formatted exactly like [`num`], without allocating.
///
/// This is the hot path of both backends: a 100k-point line formats 200,000
/// coordinates, and the standard float formatter spends most of that time
/// converting to decimal. Figure coordinates are small enough to round with
/// integer arithmetic on the mantissa instead, which is exact and several times
/// faster. The result is byte-identical to
/// `format!("{:.3}", normalize_zero(x))`, including ties-to-even rounding and
/// the sign of a value that rounds to zero (`-0.0004` prints `-0.000`).
///
/// ```
/// let mut out = String::new();
/// plotforge::fmt::push_num(&mut out, 1.23456);
/// assert_eq!(out, "1.235");
/// ```
pub fn push_num(out: &mut String, x: f64) {
    let value = normalize_zero(x);
    // Above this magnitude the mantissa product would not fit in a `u64`.
    // `{:.3}` is the definition of correct output, so defer to it; figures
    // never put a coordinate near 1e16.
    if value.abs() >= 1.0e16 {
        let _ = write!(out, "{value:.3}");
        return;
    }
    let bits = value.to_bits();
    let negative = (bits >> 63) != 0;
    let biased_exponent = ((bits >> 52) & 0x7ff) as i32;
    if biased_exponent == 0 {
        // Zero. Subnormals are far below `normalize_zero`'s cutoff and are
        // already gone.
        out.push_str("0.000");
        return;
    }
    // A finite double is exactly `mantissa * 2^exponent`.
    let mantissa = (bits & 0x000f_ffff_ffff_ffff) | 0x0010_0000_0000_0000;
    let exponent = biased_exponent - 1075;
    let scaled = mantissa * 1000;
    let thousandths = if exponent >= 0 {
        // Here `|value| >= 2^52` and `|value| < 1e16`, so the exponent is 0 or
        // 1 and the product stays below `u64::MAX`; the cast and shift are exact.
        debug_assert!(exponent <= 1, "the magnitude bound leaves one bit");
        scaled << exponent as u32
    } else {
        let shift = (-exponent) as u32;
        if shift >= 64 {
            // `scaled < 2^63 <= half`, so the value rounds to zero.
            0
        } else {
            let quotient = scaled >> shift;
            let remainder = scaled & ((1u64 << shift) - 1);
            let half = 1u64 << (shift - 1);
            // Ties-to-even, which is the rounding `{:.3}` specifies.
            if remainder > half || (remainder == half && quotient & 1 == 1) {
                quotient + 1
            } else {
                quotient
            }
        }
    };
    push_fixed3(out, negative, thousandths);
}

/// Write `thousandths / 1000` with exactly three decimals and an optional sign.
fn push_fixed3(out: &mut String, negative: bool, mut thousandths: u64) {
    // 16 integer digits, '.', 3 decimals and '-' fit in 24 bytes.
    debug_assert!(thousandths < 10_000_000_000_000_000_000);
    let mut buffer = [0u8; 24];
    let mut cursor = buffer.len();
    let fraction = (thousandths % 1000) as u32;
    thousandths /= 1000;
    cursor -= 1;
    buffer[cursor] = b'0' + (fraction % 10) as u8;
    cursor -= 1;
    buffer[cursor] = b'0' + ((fraction / 10) % 10) as u8;
    cursor -= 1;
    buffer[cursor] = b'0' + (fraction / 100) as u8;
    cursor -= 1;
    buffer[cursor] = b'.';
    loop {
        cursor -= 1;
        buffer[cursor] = b'0' + (thousandths % 10) as u8;
        thousandths /= 10;
        if thousandths == 0 {
            break;
        }
    }
    if negative {
        cursor -= 1;
        buffer[cursor] = b'-';
    }
    // Every byte in the buffer is an ASCII digit, sign or point.
    let digits = std::str::from_utf8(&buffer[cursor..]).unwrap_or("0.000");
    debug_assert_eq!(digits.len(), buffer.len() - cursor, "the buffer is ASCII");
    out.push_str(digits);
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
    let value = if value.is_finite() { value } else { 0.0 };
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
    let value = if value.is_finite() { value } else { 0.0 };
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
    push_escaped_xml(&mut out, text);
    out
}

/// Append text escaped for XML/SVG, without allocating.
///
/// The replacement rules are exactly [`escape_xml`]'s; unescaped spans are
/// copied in one piece per escape instead of character by character.
pub fn push_escaped_xml(out: &mut String, text: &str) {
    let mut start = 0;
    for (index, ch) in text.char_indices() {
        let replacement = match ch {
            '&' => "&amp;",
            '<' => "&lt;",
            '>' => "&gt;",
            '"' => "&quot;",
            '\'' => "&apos;",
            // Control characters are not valid XML 1.0.
            c if c.is_control() && c != '\n' && c != '\t' => " ",
            _ => continue,
        };
        out.push_str(&text[start..index]);
        out.push_str(replacement);
        start = index + ch.len_utf8();
    }
    out.push_str(&text[start..]);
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
    fn push_num_matches_the_standard_formatter_on_edges() {
        let edges = [
            0.0,
            -0.0,
            1.0,
            -1.0,
            0.0625,
            -0.0625,
            0.1875,
            0.3125,
            -0.0004,
            0.0005,
            0.0015,
            0.0025,
            1.0e-12,
            4.9e-13,
            5.0e-13,
            1.0 / 3.0,
            12_345_678.9,
            9_007_199_254_740_991.0,
            1.0e15,
            9.5e15,
            1.0e16,
            1.0e300,
            f64::MIN_POSITIVE,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ];
        for value in edges {
            let mut fast = String::new();
            push_num(&mut fast, value);
            let reference = format!("{:.3}", normalize_zero(value));
            assert_eq!(fast, reference, "push_num disagrees at {value:?}");
        }
    }

    #[test]
    fn push_num_matches_on_exact_ties() {
        // `k / 16` with odd `k` is exactly representable and lands on a `.5`
        // thousandth, so every one of these is a ties-to-even case.
        for k in (-4000..=4000).step_by(2) {
            let value = f64::from(k + 1) / 16.0;
            let mut fast = String::new();
            push_num(&mut fast, value);
            assert_eq!(fast, format!("{:.3}", normalize_zero(value)), "{value:?}");
        }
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
    fn small_scientific_values_do_not_collapse_to_zero() {
        assert_eq!(general(1.0e-18), "1e-18");
        assert_eq!(general(1.0e-13), "1e-13");
        assert_eq!(scientific(4.9e-13), "4.9e-13");
        assert_eq!(general(-0.0), "0");
        assert_eq!(general(f64::NAN), "0");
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
        assert_eq!(escape_xml("π ≤ 2"), "π ≤ 2");
        assert_eq!(escape_xml("a\u{7}b"), "a b");
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(4096))]

        /// Random `f64` bit patterns, including subnormals and non-finite
        /// values, must produce the same bytes as the standard formatter.
        #[test]
        fn push_num_is_byte_identical_for_any_bits(bits: u64) {
            let value = f64::from_bits(bits);
            let mut fast = String::new();
            push_num(&mut fast, value);
            proptest::prop_assert_eq!(fast, format!("{:.3}", normalize_zero(value)));
        }

        /// Figure-scale coordinates, where the integer path does the work.
        #[test]
        fn push_num_is_byte_identical_for_figure_coordinates(value in -1.0e6f64..1.0e6f64) {
            let mut fast = String::new();
            push_num(&mut fast, value);
            proptest::prop_assert_eq!(fast, format!("{:.3}", normalize_zero(value)));
        }

        /// `|x| >= 2^52` is the only branch that shifts left, and neither range
        /// above reaches it.
        #[test]
        fn push_num_is_byte_identical_above_two_to_the_52(value in 9.0e15f64..1.0e16f64) {
            let mut fast = String::new();
            push_num(&mut fast, value);
            proptest::prop_assert_eq!(fast, format!("{:.3}", normalize_zero(value)));
        }
    }
}
