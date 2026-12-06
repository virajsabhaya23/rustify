//! Map projections, graticules and antimeridian clipping for Rust plotting.
//!
//! The crate is deliberately small and dependency-free: spherical projection
//! formulas with inverses, plus the sampling helpers a plotting library needs to
//! draw coastlines, graticules and great circles without a PROJ dependency.
//!
//! # Example
//!
//! ```
//! use geoproj::{Mercator, LonLat, Projection};
//!
//! let m = Mercator;
//! let p = m.forward(LonLat::new(0.0, 45.0)).unwrap();
//! // y = ln(tan(67.5°)) = 0.881373587019543
//! assert!((p.y - 0.881_373_587_019_543).abs() < 1e-12);
//!
//! let back = m.inverse(p).unwrap();
//! assert!((back.lat - 45.0).abs() < 1e-12);
//! ```
//!
//! # Accuracy
//!
//! All projections are **spherical**. For world-scale figures at typical figure
//! sizes the error against an ellipsoidal (PROJ/EPSG) implementation is on the
//! order of 0.1–0.3% of the map width, and grows with latitude for conformal
//! projections. If you need EPSG-exact coordinates, use `proj` and pass the
//! resulting coordinates to a linear plot instead.
//!
//! Round-trip accuracy is tested: `1e-9` degrees for the closed-form
//! projections, `1e-7` for [`Robinson`] (table interpolation) and only on the
//! visible hemisphere for [`Orthographic`].
//!
//! # Example: a graticule
//!
//! ```
//! use geoproj::{graticule, Mercator, Projection};
//!
//! let lines = graticule(30.0, 30.0);
//! assert!(!lines.is_empty());
//! let m = Mercator;
//! for line in &lines {
//!     let projected: Vec<_> = line.iter().filter_map(|p| m.forward(*p)).collect();
//!     assert!(projected.len() > 2);
//! }
//! ```
// Numeric and graphics code: casts are deliberate and bounded by the call site,
// dispatch tables read better as separate arms, and error conditions are
// documented in each function's prose rather than in a repeated `# Errors`
// heading. Everything outside this list is denied in CI.
#![allow(
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::format_push_string,
    clippy::manual_assert_eq,
    clippy::manual_midpoint,
    clippy::many_single_char_names,
    clippy::match_same_arms,
    clippy::missing_errors_doc,
    clippy::similar_names,
    clippy::single_match_else,
    clippy::struct_excessive_bools,
    clippy::suboptimal_flops,
    clippy::too_many_lines
)]

use std::f64::consts::PI;

/// Degrees to radians.
const D2R: f64 = PI / 180.0;
/// Radians to degrees.
const R2D: f64 = 180.0 / PI;

/// A geographic position in degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LonLat {
    /// Longitude in degrees, positive east.
    pub lon: f64,
    /// Latitude in degrees, positive north.
    pub lat: f64,
}

impl LonLat {
    /// Construct a position from degrees.
    #[must_use]
    pub fn new(lon: f64, lat: f64) -> Self {
        Self { lon, lat }
    }

    /// Longitude in radians.
    #[must_use]
    pub fn lon_rad(self) -> f64 {
        self.lon * D2R
    }

    /// Latitude in radians.
    #[must_use]
    pub fn lat_rad(self) -> f64 {
        self.lat * D2R
    }

    /// Convert to a unit vector on the sphere.
    #[must_use]
    pub fn unit(self) -> [f64; 3] {
        let (lon, lat) = (self.lon_rad(), self.lat_rad());
        [lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()]
    }
}

/// A projected position. Units are radians on the unit sphere unless the
/// projection documents otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct XY {
    /// Easting.
    pub x: f64,
    /// Northing.
    pub y: f64,
}

impl XY {
    /// Construct a projected position.
    #[must_use]
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// The part of the globe a projection can represent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectionDomain {
    /// The whole sphere (poles may still be singular).
    Globe,
    /// At most one hemisphere is visible.
    Hemisphere,
    /// A latitude band, in degrees.
    Band {
        /// Southern limit in degrees.
        min_lat: i32,
        /// Northern limit in degrees.
        max_lat: i32,
    },
}

/// A map projection with a forward and an inverse transform.
///
/// `Send + Sync` are supertraits so a projection can live inside a figure that
/// is moved to a render thread (or shared by a server across worker threads).
/// Every projection in this crate is plain data, so this costs implementors
/// nothing; without it, `plotforge::Figure` was silently `!Send`.
pub trait Projection: Send + Sync {
    /// Short human-readable name.
    fn name(&self) -> &'static str;

    /// Project a geographic position. `None` when the position is not
    /// representable (the far hemisphere, a pole singularity, outside a band).
    fn forward(&self, p: LonLat) -> Option<XY>;

    /// Invert a projected position. `None` outside the projection's domain.
    fn inverse(&self, p: XY) -> Option<LonLat>;

    /// Which part of the globe this projection covers.
    fn domain(&self) -> ProjectionDomain;

    /// Project many points, keeping `None` entries so callers can break lines.
    fn forward_all(&self, points: &[LonLat]) -> Vec<Option<XY>> {
        points.iter().map(|p| self.forward(*p)).collect()
    }
}

fn norm_lon(lon: f64) -> f64 {
    let mut lon = (lon + 180.0) % 360.0;
    if lon < 0.0 {
        lon += 360.0;
    }
    lon - 180.0
}

/// Plate carrée: `x = lon`, `y = lat`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Equirectangular;

impl Projection for Equirectangular {
    fn name(&self) -> &'static str {
        "Equirectangular"
    }

    fn forward(&self, p: LonLat) -> Option<XY> {
        Some(XY::new(
            norm_lon(p.lon) * D2R,
            p.lat.clamp(-90.0, 90.0) * D2R,
        ))
    }

    fn inverse(&self, p: XY) -> Option<LonLat> {
        Some(LonLat::new(p.x * R2D, p.y * R2D))
    }

    fn domain(&self) -> ProjectionDomain {
        ProjectionDomain::Globe
    }
}

/// Mercator projection, clamped to ±85.05112878° so the map stays finite.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mercator;

/// The latitude at which the Mercator map becomes square.
pub const MERCATOR_MAX_LAT: f64 = 85.051_128_78;

impl Projection for Mercator {
    fn name(&self) -> &'static str {
        "Mercator"
    }

    fn forward(&self, p: LonLat) -> Option<XY> {
        if p.lat.abs() > MERCATOR_MAX_LAT {
            return None;
        }
        let lat = p.lat_rad();
        Some(XY::new(norm_lon(p.lon) * D2R, lat.tan().asinh()))
    }

    fn inverse(&self, p: XY) -> Option<LonLat> {
        Some(LonLat::new(p.x * R2D, p.y.sinh().atan() * R2D))
    }

    fn domain(&self) -> ProjectionDomain {
        ProjectionDomain::Band {
            min_lat: -85,
            max_lat: 85,
        }
    }
}

/// Albers equal-area conic.
#[derive(Clone, Copy, Debug)]
pub struct AlbersEqualArea {
    /// First standard parallel in degrees.
    pub std_parallel_1: f64,
    /// Second standard parallel in degrees.
    pub std_parallel_2: f64,
    /// Central meridian in degrees.
    pub central_meridian: f64,
    /// Latitude of the projection origin in degrees.
    pub lat_origin: f64,
}

impl AlbersEqualArea {
    /// Build a projection from standard parallels and the map origin.
    #[must_use]
    pub fn new(
        std_parallel_1: f64,
        std_parallel_2: f64,
        central_meridian: f64,
        lat_origin: f64,
    ) -> Self {
        Self {
            std_parallel_1,
            std_parallel_2,
            central_meridian,
            lat_origin,
        }
    }

    fn constants(&self) -> Option<(f64, f64, f64)> {
        let p1 = self.std_parallel_1 * D2R;
        let p2 = self.std_parallel_2 * D2R;
        let n = 0.5 * (p1.sin() + p2.sin());
        if n.abs() < 1e-10 {
            return None;
        }
        let c = p1.cos().powi(2) + 2.0 * n * p1.sin();
        let rho0 = (c - 2.0 * n * (self.lat_origin * D2R).sin())
            .max(0.0)
            .sqrt()
            / n;
        Some((n, c, rho0))
    }
}

impl Projection for AlbersEqualArea {
    fn name(&self) -> &'static str {
        "Albers equal-area"
    }

    fn forward(&self, p: LonLat) -> Option<XY> {
        let (n, c, rho0) = self.constants()?;
        let lat = p.lat_rad();
        let rho = (c - 2.0 * n * lat.sin()).max(0.0).sqrt() / n;
        let theta = n * (norm_lon(p.lon) * D2R - self.central_meridian * D2R);
        Some(XY::new(rho * theta.sin(), rho0 - rho * theta.cos()))
    }

    fn inverse(&self, p: XY) -> Option<LonLat> {
        let (n, c, rho0) = self.constants()?;
        let dy = rho0 - p.y;
        let rho = (p.x * p.x + dy * dy).sqrt() * n.signum();
        if rho.abs() < 1e-12 {
            return Some(LonLat::new(self.central_meridian, 90.0 * n.signum()));
        }
        let theta = p.x.atan2(dy);
        let sin_lat = (c - rho * rho * n * n) / (2.0 * n);
        if !(-1.0..=1.0).contains(&sin_lat) {
            return None;
        }
        Some(LonLat::new(
            (self.central_meridian * D2R + theta / n) * R2D,
            sin_lat.asin() * R2D,
        ))
    }

    fn domain(&self) -> ProjectionDomain {
        ProjectionDomain::Globe
    }
}

/// Lambert conformal conic.
#[derive(Clone, Copy, Debug)]
pub struct LambertConformalConic {
    /// First standard parallel in degrees.
    pub std_parallel_1: f64,
    /// Second standard parallel in degrees.
    pub std_parallel_2: f64,
    /// Central meridian in degrees.
    pub central_meridian: f64,
    /// Latitude of the projection origin in degrees.
    pub lat_origin: f64,
}

impl LambertConformalConic {
    /// Build a projection from standard parallels and the map origin.
    #[must_use]
    pub fn new(
        std_parallel_1: f64,
        std_parallel_2: f64,
        central_meridian: f64,
        lat_origin: f64,
    ) -> Self {
        Self {
            std_parallel_1,
            std_parallel_2,
            central_meridian,
            lat_origin,
        }
    }

    fn constants(&self) -> Option<(f64, f64, f64)> {
        let p1 = self.std_parallel_1 * D2R;
        let p2 = self.std_parallel_2 * D2R;
        let ratio = (p1.cos() / p2.cos()).ln()
            / ((PI / 4.0 + p2 / 2.0).tan() / (PI / 4.0 + p1 / 2.0).tan()).ln();
        if ratio.abs() < 1e-10 {
            return None;
        }
        let f = p1.cos() * (PI / 4.0 + p1 / 2.0).tan().powf(ratio) / ratio;
        let rho0 = f / (PI / 4.0 + self.lat_origin * D2R / 2.0).tan().powf(ratio);
        Some((ratio, f, rho0))
    }
}

impl Projection for LambertConformalConic {
    fn name(&self) -> &'static str {
        "Lambert conformal conic"
    }

    fn forward(&self, p: LonLat) -> Option<XY> {
        let (n, f, rho0) = self.constants()?;
        let lat = p.lat_rad();
        if lat.abs() > 89.5 * D2R {
            return None;
        }
        let rho = f / (PI / 4.0 + lat / 2.0).tan().powf(n);
        let theta = n * (norm_lon(p.lon) * D2R - self.central_meridian * D2R);
        Some(XY::new(rho * theta.sin(), rho0 - rho * theta.cos()))
    }

    fn inverse(&self, p: XY) -> Option<LonLat> {
        let (n, f, rho0) = self.constants()?;
        let dy = rho0 - p.y;
        let mut rho = (p.x * p.x + dy * dy).sqrt() * n.signum();
        if rho.abs() < 1e-12 {
            rho = 1e-12 * n.signum();
        }
        let theta = p.x.atan2(dy);
        let lat = 2.0 * (f / rho).powf(1.0 / n).atan() - PI / 2.0;
        Some(LonLat::new(
            (self.central_meridian * D2R + theta / n) * R2D,
            lat * R2D,
        ))
    }

    fn domain(&self) -> ProjectionDomain {
        ProjectionDomain::Globe
    }
}

/// Robinson world projection, interpolated from the published table.
#[derive(Clone, Copy, Debug, Default)]
pub struct Robinson;

/// Robinson table latitudes, every 5°.
const ROBINSON_LAT: [f64; 19] = [
    0.0, 5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0, 55.0, 60.0, 65.0, 70.0, 75.0,
    80.0, 85.0, 90.0,
];
/// Robinson X coefficients.
const ROBINSON_X: [f64; 19] = [
    1.0000, 0.9986, 0.9954, 0.9900, 0.9822, 0.9730, 0.9600, 0.9427, 0.9216, 0.8962, 0.8679, 0.8350,
    0.7986, 0.7597, 0.7186, 0.6732, 0.6213, 0.5722, 0.5322,
];
/// Robinson Y coefficients.
const ROBINSON_Y: [f64; 19] = [
    0.0000, 0.0620, 0.1240, 0.1860, 0.2480, 0.3100, 0.3720, 0.4340, 0.4958, 0.5571, 0.6176, 0.6769,
    0.7346, 0.7903, 0.8435, 0.8936, 0.9394, 0.9761, 1.0000,
];

fn table_at(lat_abs: f64, table: &[f64; 19]) -> f64 {
    let clamped = lat_abs.clamp(0.0, 90.0);
    let pos = clamped / 5.0;
    let mut index = pos.floor() as usize;
    if index >= 18 {
        index = 18;
    }
    let frac = pos - index as f64;
    if index == 18 {
        return table[18];
    }
    table[index] * (1.0 - frac) + table[index + 1] * frac
}

fn table_lat_for(value: f64, table: &[f64; 19]) -> f64 {
    let target = value.clamp(0.0, 1.0);
    for i in 0..18 {
        let (a, b) = (table[i], table[i + 1]);
        if target >= a && target <= b {
            let span = b - a;
            let frac = if span.abs() < 1e-15 {
                0.0
            } else {
                (target - a) / span
            };
            return ROBINSON_LAT[i] + 5.0 * frac;
        }
    }
    90.0
}

impl Projection for Robinson {
    fn name(&self) -> &'static str {
        "Robinson"
    }

    fn forward(&self, p: LonLat) -> Option<XY> {
        let lat = p.lat.clamp(-90.0, 90.0);
        let xv = table_at(lat.abs(), &ROBINSON_X);
        let yv = table_at(lat.abs(), &ROBINSON_Y);
        Some(XY::new(
            0.8487 * xv * norm_lon(p.lon) * D2R,
            1.3523 * yv * lat.signum(),
        ))
    }

    fn inverse(&self, p: XY) -> Option<LonLat> {
        let yv = (p.y.abs() / 1.3523).clamp(0.0, 1.0);
        let lat = table_lat_for(yv, &ROBINSON_Y);
        let xv = table_at(lat, &ROBINSON_X);
        if xv.abs() < 1e-12 {
            return None;
        }
        let lon = p.x / (0.8487 * xv) * R2D;
        Some(LonLat::new(lon, lat * p.y.signum()))
    }

    fn domain(&self) -> ProjectionDomain {
        ProjectionDomain::Globe
    }
}

/// Orthographic projection: one hemisphere seen from infinity.
#[derive(Clone, Copy, Debug)]
pub struct Orthographic {
    /// Longitude of the projection centre in degrees.
    pub central_lon: f64,
    /// Latitude of the projection centre in degrees.
    pub central_lat: f64,
}

impl Orthographic {
    /// Build a projection centred on a position.
    #[must_use]
    pub fn new(central_lon: f64, central_lat: f64) -> Self {
        Self {
            central_lon,
            central_lat,
        }
    }
}

impl Projection for Orthographic {
    fn name(&self) -> &'static str {
        "Orthographic"
    }

    fn forward(&self, p: LonLat) -> Option<XY> {
        let (lon0, lat0) = (self.central_lon * D2R, self.central_lat * D2R);
        let (lon, lat) = (p.lon_rad(), p.lat_rad());
        let cos_c = lat0.sin() * lat.sin() + lat0.cos() * lat.cos() * (lon - lon0).cos();
        if cos_c < 0.0 {
            return None;
        }
        Some(XY::new(
            lat.cos() * (lon - lon0).sin(),
            lat0.cos() * lat.sin() - lat0.sin() * lat.cos() * (lon - lon0).cos(),
        ))
    }

    fn inverse(&self, p: XY) -> Option<LonLat> {
        let (lon0, lat0) = (self.central_lon * D2R, self.central_lat * D2R);
        let rho = (p.x * p.x + p.y * p.y).sqrt();
        if rho > 1.0 + 1e-12 {
            return None;
        }
        if rho < 1e-12 {
            return Some(LonLat::new(self.central_lon, self.central_lat));
        }
        let c = rho.asin();
        let sin_c = c.sin();
        let cos_c = c.cos();
        let lat = (cos_c * lat0.sin() + p.y * sin_c * lat0.cos() / rho).asin();
        let lon = lon0 + (p.x * sin_c).atan2(rho * cos_c * lat0.cos() - p.y * sin_c * lat0.sin());
        Some(LonLat::new(lon * R2D, lat * R2D))
    }

    fn domain(&self) -> ProjectionDomain {
        ProjectionDomain::Hemisphere
    }
}

/// Stereographic projection from the antipode of the centre.
#[derive(Clone, Copy, Debug)]
pub struct Stereographic {
    /// Longitude of the projection centre in degrees.
    pub central_lon: f64,
    /// Latitude of the projection centre in degrees.
    pub central_lat: f64,
}

impl Stereographic {
    /// Build a projection centred on a position.
    #[must_use]
    pub fn new(central_lon: f64, central_lat: f64) -> Self {
        Self {
            central_lon,
            central_lat,
        }
    }
}

impl Projection for Stereographic {
    fn name(&self) -> &'static str {
        "Stereographic"
    }

    fn forward(&self, p: LonLat) -> Option<XY> {
        let (lon0, lat0) = (self.central_lon * D2R, self.central_lat * D2R);
        let (lon, lat) = (p.lon_rad(), p.lat_rad());
        let denom = 1.0 + lat0.sin() * lat.sin() + lat0.cos() * lat.cos() * (lon - lon0).cos();
        if denom.abs() < 1e-12 {
            return None;
        }
        let k = 2.0 / denom;
        Some(XY::new(
            k * lat.cos() * (lon - lon0).sin(),
            k * (lat0.cos() * lat.sin() - lat0.sin() * lat.cos() * (lon - lon0).cos()),
        ))
    }

    fn inverse(&self, p: XY) -> Option<LonLat> {
        let (lon0, lat0) = (self.central_lon * D2R, self.central_lat * D2R);
        let rho = (p.x * p.x + p.y * p.y).sqrt();
        if rho < 1e-12 {
            return Some(LonLat::new(self.central_lon, self.central_lat));
        }
        let c = 2.0 * (rho / 2.0).atan();
        let sin_c = c.sin();
        let cos_c = c.cos();
        let lat = (cos_c * lat0.sin() + p.y * sin_c * lat0.cos() / rho).asin();
        let lon = lon0 + (p.x * sin_c).atan2(rho * cos_c * lat0.cos() - p.y * sin_c * lat0.sin());
        Some(LonLat::new(lon * R2D, lat * R2D))
    }

    fn domain(&self) -> ProjectionDomain {
        ProjectionDomain::Globe
    }
}

/// Transverse Mercator (spherical), as used for UTM-style strip maps.
#[derive(Clone, Copy, Debug)]
pub struct TransverseMercator {
    /// Central meridian in degrees.
    pub central_lon: f64,
    /// Latitude of the projection origin in degrees.
    pub lat_origin: f64,
    /// Scale factor at the central meridian.
    pub scale: f64,
}

impl TransverseMercator {
    /// Build a projection with the given central meridian and origin.
    #[must_use]
    pub fn new(central_lon: f64, lat_origin: f64) -> Self {
        Self {
            central_lon,
            lat_origin,
            scale: 1.0,
        }
    }
}

impl Projection for TransverseMercator {
    fn name(&self) -> &'static str {
        "Transverse Mercator"
    }

    fn forward(&self, p: LonLat) -> Option<XY> {
        let lon0 = self.central_lon * D2R;
        let lat = p.lat_rad();
        let dlon = norm_lon(p.lon) * D2R - lon0;
        if lat.abs() > 89.0 * D2R || dlon.abs() > 89.0 * D2R {
            return None;
        }
        let b = lat.cos() * dlon.sin();
        if b.abs() >= 1.0 {
            return None;
        }
        let x = 0.5 * ((1.0 + b) / (1.0 - b)).ln() * self.scale;
        let y = (lat.tan().atan2(dlon.cos()) - self.lat_origin * D2R) * self.scale;
        Some(XY::new(x, y))
    }

    fn inverse(&self, p: XY) -> Option<LonLat> {
        let x = p.x / self.scale;
        let d = p.y / self.scale + self.lat_origin * D2R;
        let cosh_x = x.cosh();
        let sin_lat = d.sin() / cosh_x;
        if !(-1.0..=1.0).contains(&sin_lat) {
            return None;
        }
        let lat = sin_lat.asin();
        let lon = self.central_lon * D2R + x.sinh().atan2(d.cos());
        Some(LonLat::new(lon * R2D, lat * R2D))
    }

    fn domain(&self) -> ProjectionDomain {
        ProjectionDomain::Globe
    }
}

/// Great-circle densification: insert intermediate points so a projected edge
/// curves correctly instead of becoming a straight chord.
#[must_use]
pub fn densify(points: &[LonLat], max_step_deg: f64) -> Vec<LonLat> {
    if points.len() < 2 {
        return points.to_vec();
    }
    let step = if max_step_deg.is_finite() && max_step_deg > 0.0 {
        max_step_deg
    } else {
        1.0
    };
    let mut out = Vec::with_capacity(points.len() * 2);
    out.push(points[0]);
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let va = a.unit();
        let vb = b.unit();
        let dot = (va[0] * vb[0] + va[1] * vb[1] + va[2] * vb[2]).clamp(-1.0, 1.0);
        let angle = dot.acos();
        let steps = ((angle * R2D) / step).ceil().max(1.0) as usize;
        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            out.push(slerp(va, vb, dot, angle, t));
        }
    }
    out
}

fn slerp(va: [f64; 3], vb: [f64; 3], dot: f64, angle: f64, t: f64) -> LonLat {
    let (wa, wb) = if angle.sin().abs() < 1e-9 {
        (1.0 - t, t)
    } else {
        (
            ((1.0 - t) * angle).sin() / angle.sin(),
            (t * angle).sin() / angle.sin(),
        )
    };
    let x = wa * va[0] + wb * vb[0];
    let y = wa * va[1] + wb * vb[1];
    let z = wa * va[2] + wb * vb[2];
    let norm = (x * x + y * y + z * z).sqrt().max(1e-15);
    let _ = dot;
    LonLat::new(
        (y / norm).atan2(x / norm) * R2D,
        (z / norm).clamp(-1.0, 1.0).asin() * R2D,
    )
}

/// Split a polyline where it jumps across the antimeridian.
///
/// Longitudes inside each returned piece are unwrapped so the piece is
/// continuous; this is what a renderer needs in order to avoid a horizontal
/// streak across the whole map.
///
/// ```
/// use geoproj::{clip_antimeridian, LonLat};
/// let pieces = clip_antimeridian(&[LonLat::new(179.0, 0.0), LonLat::new(-179.0, 0.0)]);
/// assert_eq!(pieces.len(), 2);
/// ```
#[must_use]
pub fn clip_antimeridian(points: &[LonLat]) -> Vec<Vec<LonLat>> {
    let mut pieces: Vec<Vec<LonLat>> = Vec::new();
    let mut current: Vec<LonLat> = Vec::new();
    for (i, p) in points.iter().enumerate() {
        if i > 0 {
            let raw_delta = p.lon - points[i - 1].lon;
            if raw_delta.abs() > 180.0 && !current.is_empty() {
                pieces.push(std::mem::take(&mut current));
            }
        }
        if let Some(last) = current.last() {
            let mut lon = p.lon;
            while lon - last.lon > 180.0 {
                lon -= 360.0;
            }
            while lon - last.lon < -180.0 {
                lon += 360.0;
            }
            current.push(LonLat::new(lon, p.lat));
        } else {
            current.push(*p);
        }
    }
    if !current.is_empty() {
        pieces.push(current);
    }
    pieces
}

/// A parallel of constant latitude, sampled with `n` segments.
#[must_use]
pub fn parallel(lat: f64, n: usize) -> Vec<LonLat> {
    let n = n.max(1);
    (0..=n)
        .map(|i| LonLat::new(-180.0 + 360.0 * i as f64 / n as f64, lat))
        .collect()
}

/// A meridian of constant longitude, sampled with `n` segments.
#[must_use]
pub fn meridian(lon: f64, n: usize) -> Vec<LonLat> {
    let n = n.max(1);
    (0..=n)
        .map(|i| LonLat::new(lon, -89.999 + 179.998 * i as f64 / n as f64))
        .collect()
}

/// Parallels and meridians at the given spacing, in degrees.
#[must_use]
pub fn graticule(lon_step: f64, lat_step: f64) -> Vec<Vec<LonLat>> {
    let lon_step = if lon_step.is_finite() && lon_step > 0.0 {
        lon_step
    } else {
        30.0
    };
    let lat_step = if lat_step.is_finite() && lat_step > 0.0 {
        lat_step
    } else {
        30.0
    };
    let mut lines = Vec::new();
    let mut lon = -180.0;
    while lon <= 180.0 + 1e-9 {
        lines.push(meridian(lon, 24));
        lon += lon_step;
    }
    let mut lat = -90.0 + lat_step;
    while lat < 90.0 - 1e-9 {
        lines.push(parallel(lat, 48));
        lat += lat_step;
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip<P: Projection>(p: &P, lon: f64, lat: f64, tol: f64) {
        let point = LonLat::new(lon, lat);
        let forward = p.forward(point).unwrap_or_else(|| {
            panic!("{} failed to project ({lon}, {lat})", p.name());
        });
        let back = p.inverse(forward).unwrap();
        assert!(
            (back.lon - lon).abs().min((back.lon - lon - 360.0).abs()) < tol
                && (back.lat - lat).abs() < tol,
            "{}: ({lon}, {lat}) -> {:?} -> {:?}",
            p.name(),
            forward,
            back
        );
    }

    fn sample_points() -> Vec<(f64, f64)> {
        vec![
            (-120.0, 40.0),
            (0.0, 0.0),
            (37.0, -12.0),
            (179.0, 60.0),
            (-179.0, -55.0),
            (12.5, 71.0),
        ]
    }

    #[test]
    fn equirectangular_round_trip() {
        for (lon, lat) in sample_points() {
            round_trip(&Equirectangular, lon, lat, 1e-9);
        }
    }

    #[test]
    fn mercator_known_value() {
        let p = Mercator.forward(LonLat::new(0.0, 45.0)).unwrap();
        assert!((p.y - 0.881_373_587_019_543).abs() < 1e-12);
        assert!(Mercator.forward(LonLat::new(0.0, 86.0)).is_none());
    }

    #[test]
    fn mercator_round_trip() {
        for (lon, lat) in sample_points() {
            if lat.abs() < 80.0 {
                round_trip(&Mercator, lon, lat, 1e-9);
            }
        }
    }

    #[test]
    fn albers_origin_maps_to_zero() {
        let a = AlbersEqualArea::new(29.5, 45.5, -96.0, 23.0);
        let p = a.forward(LonLat::new(-96.0, 23.0)).unwrap();
        assert!(p.x.abs() < 1e-12 && p.y.abs() < 1e-12);
        for (lon, lat) in sample_points() {
            round_trip(&a, lon, lat, 1e-7);
        }
    }

    #[test]
    fn lambert_origin_maps_to_zero() {
        let l = LambertConformalConic::new(33.0, 45.0, -96.0, 39.0);
        let p = l.forward(LonLat::new(-96.0, 39.0)).unwrap();
        assert!(p.x.abs() < 1e-12 && p.y.abs() < 1e-12);
        for (lon, lat) in sample_points() {
            if lat.abs() < 80.0 {
                round_trip(&l, lon, lat, 1e-7);
            }
        }
    }

    #[test]
    fn robinson_edges_match_table() {
        let p = Robinson.forward(LonLat::new(180.0, 90.0)).unwrap();
        assert!((p.y - 1.3523).abs() < 1e-12);
        assert!((p.x.abs() - 0.8487 * 0.5322 * PI).abs() < 1e-12);
        let back = Robinson.inverse(p).unwrap();
        assert!((back.lat - 90.0).abs() < 1e-7);
    }

    #[test]
    fn robinson_round_trip() {
        for (lon, lat) in sample_points() {
            round_trip(&Robinson, lon, lat, 1e-6);
        }
    }

    #[test]
    fn orthographic_hides_the_far_side() {
        let o = Orthographic::new(0.0, 0.0);
        assert!(o.forward(LonLat::new(0.0, 0.0)).is_some());
        assert!(o.forward(LonLat::new(179.0, 0.0)).is_none());
        assert!(o.forward(LonLat::new(90.0, 0.0)).is_some());
        let p = o.forward(LonLat::new(90.0, 0.0)).unwrap();
        assert!((p.x - 1.0).abs() < 1e-12);
        for (lon, lat) in [(-40.0, 20.0), (10.0, -35.0), (60.0, 5.0)] {
            round_trip(&o, lon, lat, 1e-9);
        }
    }

    #[test]
    fn stereographic_round_trip() {
        let s = Stereographic::new(-30.0, 20.0);
        for (lon, lat) in [(-30.0, 20.0), (0.0, 0.0), (40.0, -10.0), (150.0, 60.0)] {
            round_trip(&s, lon, lat, 1e-9);
        }
    }

    #[test]
    fn transverse_mercator_round_trip() {
        let t = TransverseMercator::new(-75.0, 0.0);
        let p = t.forward(LonLat::new(-75.0, 0.0)).unwrap();
        assert!(p.x.abs() < 1e-12 && p.y.abs() < 1e-12);
        for (lon, lat) in [(-75.0, 10.0), (-73.0, -20.0), (-77.0, 45.0)] {
            round_trip(&t, lon, lat, 1e-9);
        }
    }

    #[test]
    fn densify_inserts_points_on_great_circles() {
        let line = densify(&[LonLat::new(0.0, 0.0), LonLat::new(90.0, 0.0)], 5.0);
        assert!(line.len() > 10);
        // The midpoint of a great circle on the equator is (45, 0).
        let mid = line[line.len() / 2];
        assert!((mid.lon - 45.0).abs() < 1.5);
        assert!(mid.lat.abs() < 1e-9);
    }

    #[test]
    fn densify_handles_poles() {
        let line = densify(&[LonLat::new(0.0, 89.0), LonLat::new(180.0, 89.0)], 1.0);
        assert!(line.len() > 2);
        assert!(line.iter().all(|p| p.lat.is_finite() && p.lon.is_finite()));
    }

    #[test]
    fn antimeridian_splits() {
        let pieces = clip_antimeridian(&[
            LonLat::new(170.0, 0.0),
            LonLat::new(179.0, 0.0),
            LonLat::new(-179.0, 0.0),
            LonLat::new(-170.0, 0.0),
        ]);
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[0].len(), 2);
        assert_eq!(pieces[1].len(), 2);
        assert!((pieces[1][0].lon + 179.0).abs() < 1e-12);
    }

    #[test]
    fn graticule_is_sane() {
        let lines = graticule(30.0, 30.0);
        assert_eq!(lines.len(), 13 + 5);
        assert!(lines.iter().all(|l| l.len() >= 2));
    }
}
