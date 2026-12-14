# PNG output: the `resvg` bridge

`plotforge` writes SVG and PDF. It has no built-in PNG backend. This page gives
a tested recipe that turns a figure's SVG into a PNG with `resvg`.

## Why not built in

A spike compared both options; the method, numbers and decision are in
[`plans/plotforge-png.md`](plans/plotforge-png.md). In short: the 8×8 bitmap
font was blocky at 300 DPI and had no glyph for 11 of 19 probed math symbols,
so it was rejected. `resvg` gives clean text but needs system fonts and adds 62
crates, so it stays outside the crate. This page documents that accepted path.

## Recipe

Tested with `resvg` 0.51.0, `usvg` 0.51.0 and `tiny-skia` 0.12.0 on macOS,
2026-12-14.

`Cargo.toml`:

```toml
[dependencies]
plotforge = { path = "/path/to/rustify/crates/plotforge" } # not published yet
resvg = { version = "0.51", default-features = false, features = [
    "text",
    "system-fonts",
] }
```

`main.rs`:

```rust
use std::error::Error;

use plotforge::prelude::*;

fn main() -> Result<(), Box<dyn Error>> {
    let x: Vec<f64> = (0..40).map(|i| f64::from(i) * 0.25).collect();
    let y: Vec<f64> = x.iter().map(|v| v.sin()).collect();
    let sampled: Vec<f64> = x.iter().map(|v| v.sin() + 0.12 * (3.0 * v).cos()).collect();
    let sample_x: Vec<f64> = (0..40).map(|i| f64::from(i) * 0.25 + 0.06).collect();

    let mut fig = Figure::new(5.2, 3.3)
        .theme(Theme::paper())
        .title(r"Damped oscillation $e^{-t/20}\mathrm{sin}\,t$");
    fig.axes(0)
        .line(&x, &y)
        .color(Color::hex("#0072B2"))
        .width(1.6)
        .label(r"$\mathrm{sin}\,t$");
    fig.axes(0)
        .scatter(&sample_x, &sampled)
        .marker(Marker::Circle)
        .marker_size(1.8)
        .color(Color::hex("#D55E00"))
        .label("samples");
    fig.axes(0)
        .hline(0.0)
        .color(Color::hex("#999999"))
        .dash(Dash::new(vec![3.0, 2.0]))
        .width(0.8);
    fig.axes(0)
        .set_xlabel("time $t$ (s)")
        .set_ylabel(r"amplitude $A\,\mathrm{sin}(\omega t)$")
        .grid(true)
        .legend(true);

    write_png(&fig, 300.0, "figure.png")
}

fn write_png(fig: &Figure, dpi: f64, path: &str) -> Result<(), Box<dyn Error>> {
    let svg = fig.svg();

    // The SVG carries font family names, not glyphs. Without system fonts,
    // resvg draws no text and reports no error.
    let fonts = resvg::usvg::FontdbResolver::system();
    let resolvers = resvg::usvg::Resolvers {
        font: &fonts,
        ..Default::default()
    };
    let options = resvg::usvg::Options {
        dpi: dpi as f32,
        ..Default::default()
    };
    let tree = resvg::usvg::Tree::from_str(&svg, &options, &resolvers)?;

    let size = tree.size();
    let width = size.width().round().max(1.0) as u32;
    let height = size.height().round().max(1.0) as u32;
    let mut pixmap =
        resvg::tiny_skia::Pixmap::new(width, height).ok_or("empty PNG size")?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    std::fs::write(path, pixmap.encode_png()?)?;
    Ok(())
}
```

`dpi` sets the scale: 96 for screen, 300 for print, 600 for line art. The SVG is
in points (`1 pt = 1/72 in`), so `dpi / 72` is the pixel scale.

## Measured

A 5.2 × 3.3 in figure with a line, markers, a dashed rule, a title, labels with
`ω` and a legend. Timings on one Apple Silicon Mac (one run; the first 96 DPI
render includes the font scan):

| DPI | Pixels | PNG | Render |
| ---: | --- | ---: | ---: |
| 96 | 499 × 317 | 16,377 B | 80 ms cold, 3.6 ms warm |
| 300 | 1560 × 990 | 65,252 B | 19.7 ms |
| 600 | 3120 × 1980 | 147,866 B | 66.7 ms |

The first render scans 790 system faces, so it is much slower than later
renders; the scan alone took 79 ms in a separate run. Reuse one
`FontdbResolver` for many figures; a new process scans again.

The 300 DPI text was compared with the bitmap prototype at the same scale. The
bridge has clean Times shapes, true italics and Greek; the bitmap was blocky.

## Caveats

1. **System fonts are required.** The SVG stores family names, not glyphs. With
   an empty font database, every text element disappears and no error is
   raised. Measured: 7,755 dark pixels in the title band with fonts, 0 without.
   In a container, install fonts (for example DejaVu or Liberation), or load a
   font file into a `fontdb::Database` and build a `FontdbResolver::new` (not
   tested in this spike).
2. **Output depends on the fonts.** Two runs on this machine with the same fonts
   produced identical bytes (SHA-256). Another machine, or another font version,
   can differ. Use SVG or PDF for golden tests; do not commit PNG goldens.
3. **Font fallback.** The SVG asks for `Times New Roman, Times, serif` (or
   Helvetica/Courier). If the first family is missing, fontdb picks the next
   family or the serif default. Greek letters may come from a fallback face, so
   they can differ in shape from the Latin text.
4. **Math is the `mathtext` subset.** `resvg` draws only the runs that
   `mathtext` produces. For example, `\sin` is not a known command and renders
   literally; write `\mathrm{sin}`.
5. **Memory.** A 600 DPI 6 × 4 in figure is 3600 × 2400 px, about 35 MB of RGBA
   before encoding. Larger sizes can fail to allocate.
