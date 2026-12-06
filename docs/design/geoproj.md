# Design: `geoproj` — map projections for figures

Owner: lead · Status: 0.1 built · Contract: `docs/api-contracts.md` §3

## Problem

Matplotlib has no projections in core; `cartopy` (and `basemap` before it) brings
PROJ, GEOS and a data stack. For a figure that needs "the US in Albers" or "the
world in Robinson", pulling a C library and a data bundle is disproportionate.

`geoproj` is the 1% of that surface a static figure needs: eight projections with
forward **and inverse** transforms, graticules, great-circle densification and
antimeridian clipping. Zero dependencies.

## API

```rust
use geoproj::{AlbersEqualArea, LonLat, Projection};

let albers = AlbersEqualArea::new(29.5, 45.5, -96.0, 23.0);
let origin = albers.forward(LonLat::new(-96.0, 23.0)).unwrap();
assert!(origin.x.abs() < 1e-12 && origin.y.abs() < 1e-12);

for line in geoproj::graticule(30.0, 30.0) {
    let projected: Vec<_> = line.iter().filter_map(|p| albers.forward(*p)).collect();
    // draw projected
}
```

`Projection` is object-safe (`&dyn Projection`), so a plotting crate can store a
projection without a generic parameter.

## Architecture

| Projection | Notes |
| --- | --- |
| `Equirectangular` | trivial, useful as a reference |
| `Mercator` | clamped at ±85.05112878° so output stays finite; domain is a band |
| `AlbersEqualArea` | conic equal-area, standard parallels + origin |
| `LambertConformalConic` | conic conformal, same parameters |
| `Robinson` | 19-point published table, linear interpolation; inverse by table search |
| `Orthographic` | hemisphere; returns `None` on the far side |
| `Stereographic` | full sphere, radius 2 at the equator |
| `TransverseMercator` | spherical, central meridian + scale |

Helpers: `densify` (great-circle slerp so a projected edge curves instead of
becoming a chord), `clip_antimeridian` (split + unwrap so a line does not streak
across the map), `parallel`, `meridian`, `graticule`.

The antimeridian helper is the one that matters in practice: a coastline
polyline crossing ±180° is the single most common map bug, and it is a pure
data-transformation problem, so it is testable without a renderer.

## Why it is differentiated

1. **Inverses are implemented and tested**, not just forward projection. That is
   what makes round-trip property tests possible.
2. **Honest accuracy statement**: spherical formulas, with the error against
   PROJ stated as 0.1–0.3% of map width and a pointer to `proj` for EPSG-exact
   work.
3. **No data, no C library, no build script.** Coastline data is the caller's
   business (a roadmap item offers Natural Earth as an optional crate).

## Non-goals for 0.1

Ellipsoidal/PROJ-exact variants, datum shifts, interrupted/composite projections
(Goode), and embedded coastline datasets.

## Python interop

`plotforge.Figure.geo()` in the Python bindings accepts a projection name and
lon/lat arrays; `geoproj` itself is not exposed separately in 0.1.

## WASM and native

Pure math, no I/O; compiles to `wasm32-unknown-unknown`.

## Benchmarks

`crates/geoproj/benches/projection.rs`: `forward_all` over a 2° graticule for
Mercator, Robinson, Orthographic, Albers and Lambert; densification of a
coastline at 1°; antimeridian clipping. Projection is O(points) arithmetic and
must stay far below path emission.

## Test plan (as built)

14 unit tests: round-trip within `1e-9°` for closed-form projections (`1e-7` for
Lambert/Albers conics, `1e-6` for Robinson's table inverse), origin-maps-to-zero
for Albers/Lambert/TM, published Robinson edge values (`y(90°) = 1.3523`),
Orthographic hides the far hemisphere, densify mid-point of an equatorial great
circle is at 45°, pole-to-pole densification stays finite, antimeridian split
produces two continuous pieces with unwrapped longitudes, and graticule counts.
