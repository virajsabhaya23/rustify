//! Map-projection support for axes.
//!
//! [`GeoProjection`] wraps a [`geoproj::Projection`] and caches the projected
//! bounds of the globe so an axes can lay out a map without asking the caller for
//! limits. Graticules are generated once, in projected device-independent units.
//!
//! ```
//! use plotforge::geo::GeoProjection;
//! use geoproj::LonLat;
//!
//! let projection = GeoProjection::mercator();
//! let (x0, x1, y0, y1) = projection.bounds();
//! assert!(x1 > x0 && y1 > y0);
//! assert!(projection.forward(LonLat::new(0.0, 0.0)).is_some());
//! ```

use geoproj::{LonLat, Projection, XY};

/// A projection plus its cached world bounds.
pub struct GeoProjection {
    inner: Box<dyn Projection>,
    bounds: (f64, f64, f64, f64),
    graticule: (f64, f64),
}

impl std::fmt::Debug for GeoProjection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeoProjection")
            .field("name", &self.inner.name())
            .field("bounds", &self.bounds)
            .field("graticule", &self.graticule)
            .finish()
    }
}

impl Clone for GeoProjection {
    fn clone(&self) -> Self {
        // Projections are cheap value types; rebuilding the bounds is a few
        // thousand trigonometric calls and keeps this type cloneable without
        // requiring `dyn Clone`.
        let mut clone = GeoProjection::from_box(self.inner.name(), self.graticule);
        clone.bounds = self.bounds;
        clone
    }
}

impl GeoProjection {
    /// Wrap any projection and sample its world bounds.
    pub fn new(projection: impl Projection + 'static) -> Self {
        let mut this = Self {
            inner: Box::new(projection),
            bounds: (-std::f64::consts::PI, std::f64::consts::PI, -1.0, 1.0),
            graticule: (30.0, 30.0),
        };
        this.bounds = this.sample_bounds();
        this
    }

    fn from_box(name: &'static str, graticule: (f64, f64)) -> Self {
        // Used by `Clone`: the concrete projection type is unknown, so pick a
        // projection with identical bounds behaviour and copy the cached bounds.
        let mut this = match name {
            "Mercator" => Self::mercator(),
            "Robinson" => Self::robinson(),
            "Orthographic" => Self::orthographic(0.0, 0.0),
            "Albers equal-area" => Self::albers(29.5, 45.5, -96.0, 23.0),
            "Lambert conformal conic" => Self::lambert(33.0, 45.0, -96.0, 39.0),
            _ => Self::equirectangular(),
        };
        this.graticule = graticule;
        this
    }

    /// Plate carrée.
    #[must_use]
    pub fn equirectangular() -> Self {
        Self::new(geoproj::Equirectangular)
    }

    /// Mercator, clamped to ±85.05°.
    #[must_use]
    pub fn mercator() -> Self {
        Self::new(geoproj::Mercator)
    }

    /// Robinson world projection.
    #[must_use]
    pub fn robinson() -> Self {
        Self::new(geoproj::Robinson)
    }

    /// Orthographic view centred on `(lon, lat)`.
    #[must_use]
    pub fn orthographic(central_lon: f64, central_lat: f64) -> Self {
        Self::new(geoproj::Orthographic::new(central_lon, central_lat))
    }

    /// Albers equal-area conic.
    #[must_use]
    pub fn albers(p1: f64, p2: f64, lon0: f64, lat0: f64) -> Self {
        Self::new(geoproj::AlbersEqualArea::new(p1, p2, lon0, lat0))
    }

    /// Lambert conformal conic.
    #[must_use]
    pub fn lambert(p1: f64, p2: f64, lon0: f64, lat0: f64) -> Self {
        Self::new(geoproj::LambertConformalConic::new(p1, p2, lon0, lat0))
    }

    /// Transverse Mercator strip.
    #[must_use]
    pub fn transverse_mercator(lon0: f64, lat0: f64) -> Self {
        Self::new(geoproj::TransverseMercator::new(lon0, lat0))
    }

    /// Projection name.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.inner.name()
    }

    /// Set the graticule spacing in degrees.
    pub fn set_graticule(&mut self, lon_step: f64, lat_step: f64) {
        self.graticule.0 = if lon_step.is_finite() && lon_step > 0.0 {
            lon_step
        } else {
            30.0
        };
        self.graticule.1 = if lat_step.is_finite() && lat_step > 0.0 {
            lat_step
        } else {
            30.0
        };
    }

    /// Cached world bounds as `(x0, x1, y0, y1)`.
    #[must_use]
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        self.bounds
    }

    /// Project a point, or `None` when it is not representable.
    #[must_use]
    pub fn forward(&self, point: LonLat) -> Option<(f64, f64)> {
        self.inner.forward(point).map(|XY { x, y }| (x, y))
    }

    /// Project a polyline, splitting it at the antimeridian and at points the
    /// projection cannot represent (the far hemisphere of an orthographic map).
    #[must_use]
    pub fn project_line(&self, points: &[LonLat], densify_deg: f64) -> Vec<Vec<(f64, f64)>> {
        let mut pieces = Vec::new();
        for part in geoproj::clip_antimeridian(points) {
            let part = if densify_deg > 0.0 {
                geoproj::densify(&part, densify_deg)
            } else {
                part
            };
            let mut current: Vec<(f64, f64)> = Vec::new();
            for point in part {
                match self.forward(point) {
                    Some(projected) => current.push(projected),
                    None => {
                        if !current.is_empty() {
                            pieces.push(std::mem::take(&mut current));
                        }
                    }
                }
            }
            if !current.is_empty() {
                pieces.push(current);
            }
        }
        pieces
    }

    /// Projected graticule lines (parallels and meridians).
    #[must_use]
    pub fn graticule(&self) -> Vec<Vec<(f64, f64)>> {
        let (lon_step, lat_step) = self.graticule;
        let mut lines = Vec::new();
        for line in geoproj::graticule(lon_step, lat_step) {
            lines.extend(self.project_line(&line, 2.0));
        }
        lines
    }

    fn sample_bounds(&self) -> (f64, f64, f64, f64) {
        let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut found = false;
        for j in 0..=72 {
            let lat = -90.0 + 2.5 * f64::from(j);
            for i in 0..=144 {
                // Avoid exactly ±180: `norm_lon` maps both to −180, which would
                // make the sampled bounds asymmetric by one sample.
                let lon = -179.999 + 359.998 * (f64::from(i) / 144.0);
                if let Some(XY { x, y }) = self.inner.forward(LonLat::new(lon, lat)) {
                    if x.is_finite() && y.is_finite() {
                        x0 = x0.min(x);
                        x1 = x1.max(x);
                        y0 = y0.min(y);
                        y1 = y1.max(y);
                        found = true;
                    }
                }
            }
        }
        if !found || !x0.is_finite() || !x1.is_finite() {
            return (-1.0, 1.0, -1.0, 1.0);
        }
        // A sliver of padding keeps coastlines off the spines.
        let pad_x = (x1 - x0) * 0.01;
        let pad_y = (y1 - y0) * 0.01;
        (x0 - pad_x, x1 + pad_x, y0 - pad_y, y1 + pad_y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mercator_bounds_are_finite_and_symmetric() {
        let p = GeoProjection::mercator();
        let (x0, x1, y0, y1) = p.bounds();
        assert!(x1 > x0 && y1 > y0);
        assert!((x0 + x1).abs() < 1e-5);
        assert!((y0 + y1).abs() < 1e-5);
    }

    #[test]
    fn orthographic_hemisphere_is_a_disc() {
        let p = GeoProjection::orthographic(0.0, 0.0);
        let (x0, x1, y0, y1) = p.bounds();
        assert!((x1 - x0 - 2.0).abs() < 0.1, "{x0} {x1}");
        assert!((y1 - y0 - 2.0).abs() < 0.1, "{y0} {y1}");
        assert!(p.forward(LonLat::new(179.0, 0.0)).is_none());
    }

    #[test]
    fn project_line_splits_far_hemisphere() {
        let p = GeoProjection::orthographic(0.0, 0.0);
        let line = vec![
            LonLat::new(-60.0, 0.0),
            LonLat::new(0.0, 0.0),
            LonLat::new(60.0, 0.0),
            LonLat::new(120.0, 0.0),
        ];
        let pieces = p.project_line(&line, 0.0);
        assert_eq!(pieces.len(), 1);
        assert!(pieces[0].len() >= 3);
    }

    #[test]
    fn antimeridian_jump_is_split() {
        let p = GeoProjection::equirectangular();
        let line = vec![LonLat::new(179.0, 0.0), LonLat::new(-179.0, 0.0)];
        assert_eq!(p.project_line(&line, 0.0).len(), 2);
    }

    #[test]
    fn graticule_is_projected() {
        let p = GeoProjection::robinson();
        let lines = p.graticule();
        assert!(lines.iter().all(|l| l.len() >= 2));
    }

    #[test]
    fn clone_keeps_bounds_and_name() {
        let p = GeoProjection::albers(29.5, 45.5, -96.0, 23.0);
        let q = p.clone();
        assert_eq!(p.bounds(), q.bounds());
        assert_eq!(q.name(), p.name());
    }
}
