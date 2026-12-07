//! SVG backend.
//!
//! The output is deterministic: every number is formatted through
//! [`crate::fmt::push_num`], primitives are emitted in scene order, and no
//! attribute depends on a hash map iteration order. Running the same figure
//! twice produces byte-identical files, which is what the golden tests compare.
//!
//! Emission is streaming: path data, paint and stroke attributes are appended
//! straight into the document buffer. A 100k-point line writes 200,000
//! coordinates, so an intermediate `String` per path (or per number) would
//! dominate the backend.

use std::fmt::Write as _;

use crate::canvas::{Anchor, PathOp, Primitive, Rect, Scene, StrokeStyle};
use crate::color::Color;
use crate::fmt::{push_escaped_xml, push_num};

/// Render a scene as a standalone SVG document.
///
/// ```
/// use plotforge::{Figure, Primitive};
///
/// let mut fig = Figure::new(4.0, 3.0);
/// fig.axes(0).line(&[0.0, 1.0, 2.0], &[0.0, 1.0, 4.0]);
/// let svg = fig.svg();
/// assert!(svg.starts_with("<?xml"));
/// assert!(svg.contains("<svg"));
/// assert!(svg.contains("viewBox=\"0 0 288.000 216.000\""));
/// ```
#[must_use]
pub fn render(scene: &Scene) -> String {
    let mut out = String::with_capacity(8 * 1024);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"");
    push_num(&mut out, scene.width);
    out.push_str("pt\" height=\"");
    push_num(&mut out, scene.height);
    out.push_str("pt\" viewBox=\"0 0 ");
    push_num(&mut out, scene.width);
    out.push(' ');
    push_num(&mut out, scene.height);
    out.push_str("\">\n");

    let clips = collect_clips(&scene.primitives);
    if !clips.is_empty() {
        out.push_str("<defs>\n");
        for (index, rect) in clips.iter().enumerate() {
            let _ = write!(out, "<clipPath id=\"c{index}\"><rect x=\"");
            push_num(&mut out, rect.x);
            out.push_str("\" y=\"");
            push_num(&mut out, rect.y);
            out.push_str("\" width=\"");
            push_num(&mut out, rect.w);
            out.push_str("\" height=\"");
            push_num(&mut out, rect.h);
            out.push_str("\"/></clipPath>\n");
        }
        out.push_str("</defs>\n");
    }

    if let Some(background) = scene.background {
        out.push_str("<rect x=\"0.000\" y=\"0.000\" width=\"");
        push_num(&mut out, scene.width);
        out.push_str("\" height=\"");
        push_num(&mut out, scene.height);
        out.push('"');
        push_fill(&mut out, Some(background));
        out.push_str("/>\n");
    }

    for primitive in &scene.primitives {
        emit(&mut out, primitive, &clips);
    }
    out.push_str("</svg>\n");
    out
}

fn collect_clips(primitives: &[Primitive]) -> Vec<Rect> {
    fn walk(primitives: &[Primitive], clips: &mut Vec<Rect>) {
        for primitive in primitives {
            match primitive {
                Primitive::Group {
                    clip: Some(rect),
                    children,
                } => {
                    if !clips.iter().any(|existing| rects_equal(existing, rect)) {
                        clips.push(*rect);
                    }
                    walk(children, clips);
                }
                Primitive::Group {
                    clip: None,
                    children,
                } => walk(children, clips),
                _ => {}
            }
        }
    }
    let mut clips: Vec<Rect> = Vec::new();
    walk(primitives, &mut clips);
    clips
}

fn rects_equal(a: &Rect, b: &Rect) -> bool {
    (a.x - b.x).abs() < 1e-9
        && (a.y - b.y).abs() < 1e-9
        && (a.w - b.w).abs() < 1e-9
        && (a.h - b.h).abs() < 1e-9
}

fn clip_index(clips: &[Rect], rect: &Rect) -> Option<usize> {
    clips
        .iter()
        .position(|existing| rects_equal(existing, rect))
}

/// Append `#rrggbb`, the same hex `format!("#{:02x}{:02x}{:02x}")` produces.
fn push_hex(out: &mut String, color: Color) {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut buffer = [0u8; 7];
    buffer[0] = b'#';
    for (index, channel) in [color.r, color.g, color.b].into_iter().enumerate() {
        buffer[1 + index * 2] = DIGITS[usize::from(channel >> 4)];
        buffer[2 + index * 2] = DIGITS[usize::from(channel & 0xf)];
    }
    // Every byte in the buffer is an ASCII hex digit or `#`.
    let text = std::str::from_utf8(&buffer).unwrap_or("#000000");
    debug_assert_eq!(text.len(), buffer.len(), "the buffer is ASCII hex");
    out.push_str(text);
}

/// Append an opacity attribute, unless the colour is fully opaque.
fn push_opacity(out: &mut String, name: &str, alpha: u8) {
    if alpha != 255 {
        out.push(' ');
        out.push_str(name);
        out.push_str("=\"");
        push_num(out, f64::from(alpha) / 255.0);
        out.push('"');
    }
}

fn push_fill(out: &mut String, fill: Option<Color>) {
    match fill {
        Some(color) => {
            out.push_str(" fill=\"");
            push_hex(out, color);
            out.push('"');
            push_opacity(out, "fill-opacity", color.a);
        }
        None => out.push_str(" fill=\"none\""),
    }
}

fn push_stroke(out: &mut String, stroke: &StrokeStyle) {
    out.push_str(" stroke=\"");
    push_hex(out, stroke.color);
    out.push_str("\" stroke-width=\"");
    push_num(out, stroke.width);
    out.push('"');
    push_opacity(out, "stroke-opacity", stroke.color.a);
    out.push_str(" stroke-linecap=\"round\" stroke-linejoin=\"round\"");
    if let Some(dash) = &stroke.dash {
        if dash.pattern.iter().any(|value| *value > 0.0) {
            out.push_str(" stroke-dasharray=\"");
            for (index, value) in dash.pattern.iter().enumerate() {
                if index > 0 {
                    out.push(' ');
                }
                push_num(out, *value);
            }
            out.push('"');
            if dash.offset != 0.0 {
                out.push_str(" stroke-dashoffset=\"");
                push_num(out, dash.offset);
                out.push('"');
            }
        }
    }
}

#[allow(clippy::too_many_lines)]
fn emit(out: &mut String, primitive: &Primitive, clips: &[Rect]) {
    match primitive {
        Primitive::Path { ops, stroke, fill } => {
            if ops.is_empty() {
                return;
            }
            // Room for the whole path in one go: a long line would otherwise
            // grow the document through repeated doublings and copies.
            out.reserve(ops.len().saturating_mul(20).saturating_add(64));
            out.push_str("<path d=\"");
            for (index, op) in ops.iter().enumerate() {
                if index > 0 {
                    out.push(' ');
                }
                match op {
                    PathOp::MoveTo(x, y) => {
                        out.push_str("M ");
                        push_num(out, *x);
                        out.push(' ');
                        push_num(out, *y);
                    }
                    PathOp::LineTo(x, y) => {
                        out.push_str("L ");
                        push_num(out, *x);
                        out.push(' ');
                        push_num(out, *y);
                    }
                    PathOp::CubicTo {
                        x1,
                        y1,
                        x2,
                        y2,
                        x,
                        y,
                    } => {
                        out.push_str("C ");
                        push_num(out, *x1);
                        out.push(' ');
                        push_num(out, *y1);
                        out.push(' ');
                        push_num(out, *x2);
                        out.push(' ');
                        push_num(out, *y2);
                        out.push(' ');
                        push_num(out, *x);
                        out.push(' ');
                        push_num(out, *y);
                    }
                    PathOp::Close => out.push('Z'),
                }
            }
            out.push('"');
            push_fill(out, *fill);
            if let Some(stroke) = stroke {
                push_stroke(out, stroke);
            }
            out.push_str("/>\n");
        }
        Primitive::Rect { rect, fill, stroke } => {
            out.push_str("<rect x=\"");
            push_num(out, rect.x);
            out.push_str("\" y=\"");
            push_num(out, rect.y);
            out.push_str("\" width=\"");
            push_num(out, rect.w.max(0.0));
            out.push_str("\" height=\"");
            push_num(out, rect.h.max(0.0));
            out.push('"');
            push_fill(out, *fill);
            if let Some(stroke) = stroke {
                push_stroke(out, stroke);
            }
            out.push_str("/>\n");
        }
        Primitive::Text {
            x,
            y,
            width,
            runs,
            anchor,
            angle,
            color,
        } => {
            if runs.is_empty() {
                return;
            }
            let shift = match anchor {
                Anchor::Start => 0.0,
                Anchor::Middle => -width / 2.0,
                Anchor::End => -width,
            };
            for run in runs {
                let family = match run.face {
                    mathtext::FontFace::Serif => "Times New Roman, Times, serif",
                    mathtext::FontFace::SansSerif => "Helvetica, Arial, sans-serif",
                    mathtext::FontFace::Mono => "Courier New, Courier, monospace",
                };
                out.push_str("<text x=\"");
                push_num(out, x + run.x + shift);
                out.push_str("\" y=\"");
                push_num(out, y + run.baseline);
                out.push_str("\" font-family=\"");
                out.push_str(family);
                out.push_str("\" font-size=\"");
                push_num(out, run.size);
                out.push('"');
                if run.italic {
                    out.push_str(" font-style=\"italic\"");
                }
                if run.bold {
                    out.push_str(" font-weight=\"bold\"");
                }
                out.push_str(" fill=\"");
                push_hex(out, *color);
                out.push('"');
                push_opacity(out, "fill-opacity", color.a);
                if angle.abs() > 1e-12 {
                    out.push_str(" transform=\"rotate(");
                    push_num(out, angle.to_degrees());
                    out.push(' ');
                    push_num(out, *x);
                    out.push(' ');
                    push_num(out, *y);
                    out.push_str(")\"");
                }
                out.push('>');
                push_escaped_xml(out, &run.text);
                out.push_str("</text>\n");
            }
        }
        Primitive::Group { clip, children } => {
            if children.is_empty() {
                return;
            }
            out.push_str("<g");
            if let Some(index) = clip.and_then(|rect| clip_index(clips, &rect)) {
                let _ = write!(out, " clip-path=\"url(#c{index})\"");
            }
            out.push_str(">\n");
            for child in children {
                emit(out, child, clips);
            }
            out.push_str("</g>\n");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Scene;

    #[test]
    fn empty_scene_is_a_valid_document() {
        let mut scene = Scene::new(100.0, 50.0);
        scene.background = Some(Color::WHITE);
        let svg = render(&scene);
        assert!(svg.starts_with("<?xml"));
        assert!(svg.contains("viewBox=\"0 0 100.000 50.000\""));
        assert!(svg.contains("#ffffff"));
        assert!(svg.ends_with("</svg>\n"));
    }

    #[test]
    fn coordinates_are_rounded_to_three_decimals() {
        let mut scene = Scene::new(10.0, 10.0);
        scene.push(Primitive::segment(
            (0.123_456, 0.0),
            (9.999_999, 10.0),
            StrokeStyle::default(),
        ));
        let svg = render(&scene);
        assert!(svg.contains("M 0.123 0.000 L 10.000 10.000"));
    }

    #[test]
    fn coordinates_keep_the_rounding_contract() {
        let mut scene = Scene::new(10.0, 10.0);
        scene.push(Primitive::segment(
            (-0.0004, 0.0625),
            (0.1875, 0.0005),
            StrokeStyle::default(),
        ));
        let svg = render(&scene);
        assert!(svg.contains("M -0.000 0.062 L 0.188 0.001"), "{svg}");
    }

    #[test]
    fn no_nan_ever_reaches_output() {
        let mut scene = Scene::new(10.0, 10.0);
        scene.push(Primitive::segment(
            (f64::NAN, 0.0),
            (1.0, f64::INFINITY),
            StrokeStyle::default(),
        ));
        let svg = render(&scene);
        assert!(!svg.contains("NaN"));
        assert!(!svg.contains("inf"));
    }

    #[test]
    fn text_is_escaped_and_anchored() {
        let mut scene = Scene::new(100.0, 100.0);
        let placed = mathtext::render_mixed("a < b & $\\pi$", &mathtext::LayoutOptions::default());
        scene.push(Primitive::text(
            50.0,
            50.0,
            &placed,
            Anchor::Middle,
            0.0,
            Color::BLACK,
        ));
        let svg = render(&scene);
        assert!(svg.contains("&lt;"));
        assert!(svg.contains("&amp;"));
        assert!(svg.contains("π"));
        assert!(!svg.contains("a < b &"));
    }

    #[test]
    fn clips_are_deduplicated_and_referenced() {
        let mut scene = Scene::new(100.0, 100.0);
        let clip = Some(Rect::new(10.0, 10.0, 50.0, 50.0));
        for _ in 0..2 {
            scene.push(Primitive::Group {
                clip,
                children: vec![Primitive::segment(
                    (0.0, 0.0),
                    (1.0, 1.0),
                    StrokeStyle::default(),
                )],
            });
        }
        let svg = render(&scene);
        assert_eq!(svg.matches("<clipPath").count(), 1);
        assert_eq!(svg.matches("clip-path=\"url(#c0)\"").count(), 2);
    }

    #[test]
    fn dashes_are_emitted() {
        let mut scene = Scene::new(10.0, 10.0);
        scene.push(Primitive::segment(
            (0.0, 0.0),
            (10.0, 10.0),
            StrokeStyle::default().dashed(crate::canvas::Dash::new(vec![4.0, 2.0])),
        ));
        let svg = render(&scene);
        assert!(svg.contains("stroke-dasharray=\"4.000 2.000\""));
    }

    #[test]
    fn deterministic_output() {
        let mut scene = Scene::new(120.0, 80.0);
        for i in 0..10 {
            let x = f64::from(i);
            scene.push(Primitive::segment(
                (x, 0.0),
                (x, 80.0),
                StrokeStyle::new(1.0, Color::rgb(10, 20, 30)),
            ));
        }
        assert_eq!(render(&scene), render(&scene));
    }
}
