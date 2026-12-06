//! SVG backend.
//!
//! The output is deterministic: every number is formatted through
//! [`crate::fmt::num`], primitives are emitted in scene order, and no attribute
//! depends on a hash map iteration order. Running the same figure twice produces
//! byte-identical files, which is what the golden tests compare.

use std::fmt::Write as _;

use crate::canvas::{Anchor, PathOp, Primitive, Rect, Scene, StrokeStyle};
use crate::color::Color;
use crate::fmt::{escape_xml, num};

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
    let width = num(scene.width);
    let height = num(scene.height);
    let _ = write!(
        out,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}pt\" height=\"{height}pt\" \
         viewBox=\"0 0 {width} {height}\">\n"
    );

    let clips = collect_clips(&scene.primitives);
    if !clips.is_empty() {
        out.push_str("<defs>\n");
        for (index, rect) in clips.iter().enumerate() {
            let _ = write!(
                out,
                "<clipPath id=\"c{index}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath>\n",
                num(rect.x),
                num(rect.y),
                num(rect.w),
                num(rect.h)
            );
        }
        out.push_str("</defs>\n");
    }

    if let Some(background) = scene.background {
        let (paint, opacity) = paint(background);
        let _ = write!(
            out,
            "<rect x=\"0.000\" y=\"0.000\" width=\"{width}\" height=\"{height}\" fill=\"{paint}\"{}/>\n",
            opacity_attribute("fill-opacity", opacity)
        );
    }

    for primitive in &scene.primitives {
        emit(&mut out, primitive, &clips, 0);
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

fn opacity_attribute(name: &str, opacity: Option<f64>) -> String {
    match opacity {
        Some(value) => format!(" {name}=\"{}\"", num(value)),
        None => String::new(),
    }
}

/// Split a colour into an opaque hex paint plus an optional opacity.
fn paint(color: Color) -> (String, Option<f64>) {
    let hex = format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
    if color.a == 255 {
        (hex, None)
    } else {
        (hex, Some(f64::from(color.a) / 255.0))
    }
}

#[allow(clippy::only_used_in_recursion, clippy::too_many_lines)]
fn emit(out: &mut String, primitive: &Primitive, clips: &[Rect], depth: usize) {
    match primitive {
        Primitive::Path { ops, stroke, fill } => {
            if ops.is_empty() {
                return;
            }
            let mut d = String::with_capacity(ops.len() * 16);
            for op in ops {
                match op {
                    PathOp::MoveTo(x, y) => {
                        let _ = write!(d, "M {} {} ", num(*x), num(*y));
                    }
                    PathOp::LineTo(x, y) => {
                        let _ = write!(d, "L {} {} ", num(*x), num(*y));
                    }
                    PathOp::CubicTo {
                        x1,
                        y1,
                        x2,
                        y2,
                        x,
                        y,
                    } => {
                        let _ = write!(
                            d,
                            "C {} {} {} {} {} {} ",
                            num(*x1),
                            num(*y1),
                            num(*x2),
                            num(*y2),
                            num(*x),
                            num(*y)
                        );
                    }
                    PathOp::Close => d.push_str("Z "),
                }
            }
            let _ = write!(out, "<path d=\"{}\"", d.trim_end());
            if let Some(fill) = fill {
                let (hex, opacity) = paint(*fill);
                let _ = write!(
                    out,
                    " fill=\"{hex}\"{}",
                    opacity_attribute("fill-opacity", opacity)
                );
            } else {
                out.push_str(" fill=\"none\"");
            }
            if let Some(stroke) = stroke {
                out.push_str(&stroke_attributes(stroke));
            }
            out.push_str("/>\n");
        }
        Primitive::Rect { rect, fill, stroke } => {
            let _ = write!(
                out,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"",
                num(rect.x),
                num(rect.y),
                num(rect.w.max(0.0)),
                num(rect.h.max(0.0))
            );
            if let Some(fill) = fill {
                let (hex, opacity) = paint(*fill);
                let _ = write!(
                    out,
                    " fill=\"{hex}\"{}",
                    opacity_attribute("fill-opacity", opacity)
                );
            } else {
                out.push_str(" fill=\"none\"");
            }
            if let Some(stroke) = stroke {
                out.push_str(&stroke_attributes(stroke));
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
            let rotation = if angle.abs() > 1e-12 {
                format!(
                    " transform=\"rotate({} {} {})\"",
                    num(angle.to_degrees()),
                    num(*x),
                    num(*y)
                )
            } else {
                String::new()
            };
            let (hex, opacity) = paint(*color);
            let opacity_attribute = opacity_attribute("fill-opacity", opacity);
            for run in runs {
                let family = match run.face {
                    mathtext::FontFace::Serif => "Times New Roman, Times, serif",
                    mathtext::FontFace::SansSerif => "Helvetica, Arial, sans-serif",
                    mathtext::FontFace::Mono => "Courier New, Courier, monospace",
                };
                let style = if run.italic {
                    " font-style=\"italic\""
                } else {
                    ""
                };
                let weight = if run.bold {
                    " font-weight=\"bold\""
                } else {
                    ""
                };
                let _ = write!(
                    out,
                    "<text x=\"{}\" y=\"{}\" font-family=\"{family}\" font-size=\"{}\"{style}{weight} \
                     fill=\"{hex}\"{opacity_attribute}{rotation}>{}</text>\n",
                    num(x + run.x + shift),
                    num(y + run.baseline),
                    num(run.size),
                    escape_xml(&run.text)
                );
            }
        }
        Primitive::Group { clip, children } => {
            if children.is_empty() {
                return;
            }
            let attribute = match clip.and_then(|rect| clip_index(clips, &rect)) {
                Some(index) => format!(" clip-path=\"url(#c{index})\""),
                None => String::new(),
            };
            let _ = write!(out, "<g{attribute}>\n");
            for child in children {
                emit(out, child, clips, depth + 1);
            }
            out.push_str("</g>\n");
        }
    }
}

fn stroke_attributes(stroke: &StrokeStyle) -> String {
    let (hex, opacity) = paint(stroke.color);
    let mut out = format!(" stroke=\"{hex}\" stroke-width=\"{}\"", num(stroke.width));
    out.push_str(&opacity_attribute("stroke-opacity", opacity));
    out.push_str(" stroke-linecap=\"round\" stroke-linejoin=\"round\"");
    if let Some(dash) = &stroke.dash {
        if dash.pattern.iter().any(|value| *value > 0.0) {
            let pattern: Vec<String> = dash.pattern.iter().map(|value| num(*value)).collect();
            let _ = write!(out, " stroke-dasharray=\"{}\"", pattern.join(" "));
            if dash.offset != 0.0 {
                let _ = write!(out, " stroke-dashoffset=\"{}\"", num(dash.offset));
            }
        }
    }
    out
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
