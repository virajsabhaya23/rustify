//! Internal validation and search helpers shared by the numeric kernels.

use crate::{Error, Result};

/// Reject `NaN` and infinities, naming the offending argument.
pub(crate) fn finite(x: f64, what: &'static str) -> Result<f64> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err(Error::NonFinite { what })
    }
}

/// Reject an empty slice, naming it.
pub(crate) fn non_empty<T>(s: &[T], what: &'static str) -> Result<()> {
    if s.is_empty() {
        Err(Error::EmptyInput { what })
    } else {
        Ok(())
    }
}

/// Reject two slices of different length.
pub(crate) fn same_len<T, U>(a: &[T], b: &[U], an: &'static str, bn: &'static str) -> Result<()> {
    if a.len() == b.len() {
        Ok(())
    } else {
        Err(Error::LengthMismatch { a: an, b: bn })
    }
}

/// Bisection on a bracket known to contain a sign change.
///
/// Returns the midpoint and its function value, or `None` if the bracket is
/// invalid or the iteration budget is exhausted without meeting `xtol`.
pub(crate) fn bisect<F: Fn(f64) -> f64>(
    f: &F,
    mut lo: f64,
    mut hi: f64,
    xtol: f64,
    max_iter: usize,
) -> Option<(f64, f64)> {
    let mut flo = f(lo);
    let fhi = f(hi);
    if !flo.is_finite() || !fhi.is_finite() {
        return None;
    }
    if flo == 0.0 {
        return Some((lo, flo));
    }
    if fhi == 0.0 {
        return Some((hi, fhi));
    }
    if (flo < 0.0) == (fhi < 0.0) {
        return None;
    }
    for _ in 0..max_iter {
        let mid = f64::midpoint(lo, hi);
        let fmid = f(mid);
        if !fmid.is_finite() {
            return None;
        }
        if fmid == 0.0 || (hi - lo).abs() <= xtol * (1.0 + mid.abs()) {
            return Some((mid, fmid));
        }
        if (fmid < 0.0) == (flo < 0.0) {
            lo = mid;
            flo = fmid;
        } else {
            hi = mid;
        }
    }
    let mid = f64::midpoint(lo, hi);
    Some((mid, f(mid)))
}
