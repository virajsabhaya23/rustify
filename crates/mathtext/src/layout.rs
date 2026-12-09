//! Box layout for parsed math: turns a [`Node`] tree into positioned runs and
//! strokes in a baseline-relative, y-up coordinate system.
//!
//! The final conversion to the public, y-down [`PlacedText`] happens in
//! [`assemble`], so every offset inside this module is easier to reason about:
//! positive `y` is up and the origin is the left edge of the baseline.

use crate::parser::{Accent, Node};
use crate::symbols::{AtomKind, em_width, metrics};
use crate::{FontFace, LayoutOptions, PlacedText, Stroke, TextRun};

#[derive(Clone, Debug)]
struct Item {
    x: f64,
    baseline: f64,
    text: String,
    face: FontFace,
    size: f64,
    italic: bool,
    bold: bool,
}

#[derive(Clone, Debug)]
struct Ink {
    points: Vec<(f64, f64)>,
    thickness: f64,
}

#[derive(Clone, Debug, Default)]
struct Shape {
    width: f64,
    ascent: f64,
    descent: f64,
    items: Vec<Item>,
    ink: Vec<Ink>,
}

#[derive(Clone, Copy, Debug)]
struct Ctx {
    size: f64,
    face: FontFace,
    italic: bool,
    bold: bool,
    display: bool,
    level: u8,
    force_upright: bool,
}

/// Lay out a math node tree with the given options.
pub(crate) fn render(node: &Node, opts: &LayoutOptions) -> PlacedText {
    let ctx = Ctx {
        size: opts.font_size,
        face: opts.face,
        italic: false,
        bold: false,
        display: opts.display,
        level: 0,
        force_upright: false,
    };
    assemble(layout(node, ctx))
}

/// Lay out a plain (non-math) string.
pub(crate) fn render_plain(text: &str, opts: &LayoutOptions) -> PlacedText {
    let ctx = Ctx {
        size: opts.font_size,
        face: opts.face,
        italic: false,
        bold: false,
        display: false,
        level: 0,
        force_upright: false,
    };
    assemble(plain_shape(text, ctx))
}

/// Concatenate laid-out pieces on a shared baseline.
pub(crate) fn merge(parts: Vec<PlacedText>) -> PlacedText {
    let ascent = parts.iter().fold(0.0_f64, |a, p| a.max(p.ascent));
    let descent = parts.iter().fold(0.0_f64, |a, p| a.max(p.descent));
    let mut runs = Vec::new();
    let mut strokes = Vec::new();
    let mut cursor = 0.0;
    for part in parts {
        let dy = ascent - part.ascent;
        for mut run in part.runs {
            run.x += cursor;
            run.baseline += dy;
            runs.push(run);
        }
        for mut stroke in part.strokes {
            for point in &mut stroke.points {
                point.0 += cursor;
                point.1 += dy;
            }
            strokes.push(stroke);
        }
        cursor += part.width;
    }
    PlacedText {
        runs,
        strokes,
        width: cursor,
        ascent,
        descent,
    }
}

fn assemble(shape: Shape) -> PlacedText {
    let ascent = shape.ascent;
    let runs = shape
        .items
        .into_iter()
        .map(|item| TextRun {
            x: item.x,
            // `item.baseline` is up-positive; the public space is y-down.
            baseline: ascent - item.baseline,
            text: item.text,
            face: item.face,
            size: item.size,
            italic: item.italic,
            bold: item.bold,
        })
        .collect();
    let strokes = shape
        .ink
        .into_iter()
        .map(|ink| Stroke {
            points: ink
                .points
                .into_iter()
                .map(|(x, y)| (x, ascent - y))
                .collect(),
            thickness: ink.thickness,
        })
        .collect();
    PlacedText {
        runs,
        strokes,
        width: shape.width,
        ascent,
        descent: shape.descent,
    }
}

fn plain_shape(text: &str, ctx: Ctx) -> Shape {
    if text.is_empty() {
        return Shape::default();
    }
    let m = metrics(ctx.face);
    let width: f64 = text
        .chars()
        .map(|c| em_width(c, ctx.face, ctx.bold))
        .sum::<f64>()
        * ctx.size;
    Shape {
        width,
        ascent: m.ascent * ctx.size,
        descent: m.descent * ctx.size,
        items: vec![Item {
            x: 0.0,
            baseline: 0.0,
            text: text.to_string(),
            face: ctx.face,
            size: ctx.size,
            italic: ctx.italic,
            bold: ctx.bold,
        }],
        ink: Vec::new(),
    }
}

#[allow(clippy::too_many_lines)]
fn layout(node: &Node, ctx: Ctx) -> Shape {
    match node {
        Node::Seq(nodes) => layout_seq(nodes, ctx),
        Node::Sym {
            ch,
            kind,
            italic,
            width_em,
        } => {
            let m = metrics(ctx.face);
            let width = width_em.unwrap_or_else(|| em_width(*ch, ctx.face, ctx.bold)) * ctx.size;
            let (ascent, descent) = if *kind == AtomKind::Op {
                (0.75 * ctx.size, 0.25 * ctx.size)
            } else {
                (m.ascent * ctx.size, m.descent * ctx.size)
            };
            Shape {
                width,
                ascent,
                descent,
                items: vec![Item {
                    x: 0.0,
                    baseline: 0.0,
                    text: ch.to_string(),
                    face: ctx.face,
                    size: ctx.size,
                    italic: !ctx.force_upright && (*italic || ctx.italic),
                    bold: ctx.bold,
                }],
                ink: Vec::new(),
            }
        }
        Node::Space(em) => Shape {
            width: em * ctx.size,
            ..Shape::default()
        },
        Node::Text(text) => plain_shape(
            text,
            Ctx {
                italic: false,
                force_upright: true,
                ..ctx
            },
        ),
        Node::Styled {
            face,
            italic,
            bold,
            body,
        } => {
            let inner = Ctx {
                face: face.unwrap_or(ctx.face),
                italic: italic.unwrap_or(ctx.italic),
                bold: ctx.bold || *bold,
                force_upright: matches!(italic, Some(false)),
                ..ctx
            };
            layout(body, inner)
        }
        Node::Frac { num, den } => {
            let em = ctx.size;
            let body_size = if ctx.display {
                ctx.size
            } else {
                ctx.size * 0.7
            };
            let inner = Ctx {
                size: body_size,
                level: ctx.level + 1,
                ..ctx
            };
            let n = layout(num, inner);
            let d = layout(den, inner);
            let axis = 0.25 * em;
            let gap = 0.10 * em;
            let bar = (0.045 * em).max(0.4);
            let width = n.width.max(d.width) + 0.28 * em;
            let num_dy = axis + bar * 0.5 + gap + n.descent;
            let den_dy = axis - bar * 0.5 - gap - d.ascent;
            let nw = n.width;
            let dw = d.width;
            let mut out = Shape {
                width,
                ascent: (num_dy + n.ascent).max(axis),
                descent: (-den_dy + d.descent).max(-axis),
                items: Vec::new(),
                ink: vec![Ink {
                    points: vec![(0.0, axis), (width, axis)],
                    thickness: bar,
                }],
            };
            push_shifted(&mut out, n, (width - nw) * 0.5, num_dy);
            push_shifted(&mut out, d, (width - dw) * 0.5, den_dy);
            out
        }
        Node::Sqrt { body, index } => {
            let em = ctx.size;
            let b = layout(body, ctx);
            // The root index is scriptscript style: TeX shrinks it twice
            // (0.7^2 = 0.49), and matplotlib's mathtext uses 4.9 pt on a 10 pt
            // body for the same reason.
            let index_size = (ctx.size * 0.49).max(3.0);
            let idx = index.as_ref().map(|node| {
                layout(
                    node,
                    Ctx {
                        size: index_size,
                        level: ctx.level + 2,
                        ..ctx
                    },
                )
            });
            let index_width = idx.as_ref().map_or(0.0, |s| s.width);
            // A wide index pushes the radical right; a single digit fits in the
            // empty upper-left notch without moving the radicand.
            let shift = (index_width - 0.30 * em).max(0.0);
            let rad = 0.45 * em;
            let pad = 0.10 * em;
            let bar_y = b.ascent + 0.12 * em;
            let width = shift + rad + b.width + pad;
            let thickness = (0.05 * em).max(0.4);
            let mut out = Shape {
                width,
                ascent: bar_y + 0.06 * em,
                descent: b.descent + 0.06 * em,
                items: Vec::new(),
                ink: vec![Ink {
                    points: vec![
                        (shift, 0.30 * em),
                        (shift + 0.14 * em, 0.16 * em),
                        (shift + rad, bar_y),
                        (width, bar_y),
                    ],
                    thickness,
                }],
            };
            if let Some(idx) = idx {
                // The index's top ends just under the bar, as in TeX.
                let baseline = bar_y - 0.66 * index_size;
                out.ascent = out.ascent.max(baseline + idx.ascent + 0.02 * em);
                push_shifted(&mut out, idx, 0.0, baseline);
            }
            push_shifted(&mut out, b, shift + rad, 0.0);
            out
        }
        Node::Delim { left, right, body } => {
            let em = ctx.size;
            let b = layout(body, ctx);
            let axis = 0.25 * em;
            let m = metrics(ctx.face);
            // The base-14 glyph's font box is 0.896 em; grow it until it covers
            // the body plus a small pad. A one-line body stays at text size.
            let natural = ((m.ascent + m.descent) * em).max(0.5 * em);
            let body_height = b.ascent + b.descent;
            // A one-line body uses the font box, which is 0.896 em; do not grow
            // the delimiter for that (the 2% absorbs metric rounding). A taller
            // body gets a delimiter that covers it plus a small pad.
            let wanted = if body_height <= natural * 1.02 {
                natural
            } else {
                body_height + 0.15 * em
            };
            let size = em * wanted / natural;
            let left = left.map(|ch| delimiter_shape(ch, size, axis, ctx));
            let right = right.map(|ch| delimiter_shape(ch, size, axis, ctx));
            let left_width = left.as_ref().map_or(0.0, |s| s.width);
            let right_width = right.as_ref().map_or(0.0, |s| s.width);
            let body_width = b.width;
            let (body_ascent, body_descent) = (b.ascent, b.descent);
            let mut out = Shape {
                width: left_width + body_width + right_width,
                ascent: body_ascent,
                descent: body_descent,
                items: Vec::new(),
                ink: Vec::new(),
            };
            if let Some(left) = left {
                out.ascent = out.ascent.max(left.ascent);
                out.descent = out.descent.max(left.descent);
                push_shifted(&mut out, left, 0.0, 0.0);
            }
            push_shifted(&mut out, b, left_width, 0.0);
            if let Some(right) = right {
                out.ascent = out.ascent.max(right.ascent);
                out.descent = out.descent.max(right.descent);
                push_shifted(&mut out, right, left_width + body_width, 0.0);
            }
            out
        }
        Node::Accent { mark, body } => {
            let em = ctx.size;
            let mut out = layout(body, ctx);
            let w = out.width;
            let top = out.ascent;
            match mark {
                Accent::Hat => {
                    out.ink.push(Ink {
                        points: vec![
                            (-0.02 * w, top + 0.10 * em),
                            (0.50 * w, top + 0.24 * em),
                            (1.02 * w, top + 0.10 * em),
                        ],
                        thickness: (0.05 * em).max(0.4),
                    });
                    out.ascent = top + 0.28 * em;
                }
                Accent::Bar => {
                    out.ink.push(Ink {
                        points: vec![(0.0, top + 0.16 * em), (w, top + 0.16 * em)],
                        thickness: (0.05 * em).max(0.4),
                    });
                    out.ascent = top + 0.20 * em;
                }
                Accent::Vec => {
                    let thickness = (0.04 * em).max(0.35);
                    out.ink.push(Ink {
                        points: vec![(0.0, top + 0.14 * em), (w, top + 0.14 * em)],
                        thickness,
                    });
                    out.ink.push(Ink {
                        points: vec![
                            ((w - 0.16 * em).max(0.0), top + 0.22 * em),
                            (w, top + 0.14 * em),
                            ((w - 0.16 * em).max(0.0), top + 0.06 * em),
                        ],
                        thickness,
                    });
                    out.ascent = top + 0.26 * em;
                }
                Accent::Dot => {
                    out.ink.push(Ink {
                        points: vec![(0.45 * w, top + 0.18 * em), (0.55 * w, top + 0.18 * em)],
                        thickness: (0.10 * em).max(0.6),
                    });
                    out.ascent = top + 0.26 * em;
                }
                Accent::Tilde => {
                    let tw = em_width('~', ctx.face, ctx.bold) * em;
                    out.items.push(Item {
                        x: (w - tw) * 0.5,
                        baseline: top + 0.12 * em,
                        text: "~".to_string(),
                        face: ctx.face,
                        size: em,
                        italic: false,
                        bold: ctx.bold,
                    });
                    out.ascent = top + 0.28 * em;
                }
            }
            out
        }
        Node::Scripts { base, sup, sub } => {
            layout_scripts(base, sup.as_deref(), sub.as_deref(), ctx)
        }
    }
}

/// One scaled delimiter glyph, centred on the math axis.
fn delimiter_shape(ch: char, size: f64, axis: f64, ctx: Ctx) -> Shape {
    let m = metrics(ctx.face);
    let width = em_width(ch, ctx.face, ctx.bold) * size;
    // Centre the font box on the axis: half the (ascent - descent) sits above
    // the baseline, so move the baseline down by the difference.
    let baseline = axis - (m.ascent - m.descent) * 0.5 * size;
    Shape {
        width,
        ascent: baseline + m.ascent * size,
        descent: -(baseline - m.descent * size),
        items: vec![Item {
            x: 0.0,
            baseline,
            text: ch.to_string(),
            face: ctx.face,
            size,
            italic: false,
            bold: ctx.bold,
        }],
        ink: Vec::new(),
    }
}

fn layout_scripts(base: &Node, sup: Option<&Node>, sub: Option<&Node>, ctx: Ctx) -> Shape {
    let em = ctx.size;
    let b = layout(base, ctx);
    let script_size = (ctx.size * 0.7).max(4.0);
    let script_ctx = Ctx {
        size: script_size,
        level: ctx.level + 1,
        ..ctx
    };
    let sup_shape = sup.map(|n| layout(n, script_ctx));
    let sub_shape = sub.map(|n| layout(n, script_ctx));

    // Large operators in display style take their limits above and below.
    let (sup_shape, sub_shape) = match (sup_shape, sub_shape) {
        (Some(sup_s), Some(sub_s)) if ctx.display && kind_of(base) == AtomKind::Op => {
            let gap = 0.20 * em;
            let sup_dy = b.ascent + gap + sup_s.descent;
            let sub_dy = -(b.descent + gap + sub_s.ascent);
            let width = b.width.max(sup_s.width).max(sub_s.width);
            let mut out = Shape {
                width,
                ascent: sup_dy + sup_s.ascent,
                descent: -sub_dy + sub_s.descent,
                items: Vec::new(),
                ink: Vec::new(),
            };
            let bw = b.width;
            let sw = sup_s.width;
            let tw = sub_s.width;
            push_shifted(&mut out, b, (width - bw) * 0.5, 0.0);
            push_shifted(&mut out, sup_s, (width - sw) * 0.5, sup_dy);
            push_shifted(&mut out, sub_s, (width - tw) * 0.5, sub_dy);
            return out;
        }
        // Fall through to side scripts when only one limit is present.
        other => other,
    };

    let sup_dy = 0.42 * em;
    let sub_dy = -0.22 * em;
    let gap = 0.04 * em;
    let script_width = sup_shape
        .as_ref()
        .map_or(0.0, |s| s.width)
        .max(sub_shape.as_ref().map_or(0.0, |s| s.width));
    let width = b.width
        + if script_width > 0.0 {
            gap + script_width
        } else {
            0.0
        };
    let start_x = b.width + gap;
    let mut out = Shape {
        width,
        ascent: b.ascent,
        descent: b.descent,
        items: Vec::new(),
        ink: Vec::new(),
    };
    push_shifted(&mut out, b, 0.0, 0.0);
    if let Some(s) = sup_shape {
        out.ascent = out.ascent.max(sup_dy + s.ascent);
        push_shifted(&mut out, s, start_x, sup_dy);
    }
    if let Some(s) = sub_shape {
        out.descent = out.descent.max(-sub_dy + s.descent);
        push_shifted(&mut out, s, start_x, sub_dy);
    }
    out
}

fn layout_seq(nodes: &[Node], ctx: Ctx) -> Shape {
    let mut out = Shape::default();
    let mut cursor = 0.0;
    let mut prev: Option<AtomKind> = None;
    for node in nodes {
        let kind = kind_of(node);
        if let Some(previous) = prev {
            cursor += spacing(previous, kind, ctx.size);
        }
        let child = layout(node, ctx);
        out.ascent = out.ascent.max(child.ascent);
        out.descent = out.descent.max(child.descent);
        let width = child.width;
        push_shifted(&mut out, child, cursor, 0.0);
        cursor += width;
        prev = Some(kind);
    }
    out.width = cursor;
    out
}

fn push_shifted(out: &mut Shape, child: Shape, dx: f64, dy: f64) {
    for mut item in child.items {
        item.x += dx;
        item.baseline += dy;
        out.items.push(item);
    }
    for mut ink in child.ink {
        for point in &mut ink.points {
            point.0 += dx;
            point.1 += dy;
        }
        out.ink.push(ink);
    }
}

fn kind_of(node: &Node) -> AtomKind {
    match node {
        Node::Sym { kind, .. } => *kind,
        Node::Scripts { base, .. } => kind_of(base),
        Node::Styled { body, .. } => kind_of(body),
        _ => AtomKind::Ord,
    }
}

/// Inter-atom spacing, a simplified version of TeX's eight-class table.
fn spacing(previous: AtomKind, current: AtomKind, em: f64) -> f64 {
    use AtomKind::{Bin, Close, Op, Open, Ord, Punct, Rel};
    let tight = matches!(current, Punct) || matches!(previous, Punct);
    if tight {
        return 0.17 * em;
    }
    if current == Rel || previous == Rel {
        return 0.28 * em;
    }
    if current == Bin && matches!(previous, Ord | Close | Op) {
        return 0.22 * em;
    }
    if previous == Bin && matches!(current, Ord | Open | Op) {
        return 0.22 * em;
    }
    if previous == Op || current == Op {
        return 0.17 * em;
    }
    0.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse;

    fn laid(src: &str) -> PlacedText {
        let parsed = parse(src);
        render(&Node::Seq(parsed.nodes), &LayoutOptions::default())
    }

    #[test]
    fn single_symbol_advances() {
        let p = laid("x");
        assert!((p.width - 5.0).abs() < 0.1, "width was {}", p.width);
        assert_eq!(p.runs.len(), 1);
        assert!((p.ascent - 6.83).abs() < 0.01);
    }

    #[test]
    fn fraction_is_taller_than_its_parts() {
        let p = laid("\\frac{a}{b}");
        assert_eq!(p.strokes.len(), 1, "fraction bar");
        let plain = laid("a");
        assert!(p.ascent > plain.ascent);
        assert!(p.descent > plain.descent);
    }

    #[test]
    fn fraction_bar_sits_between_numerator_and_denominator() {
        let p = laid("\\frac{a}{b}");
        let bar = &p.strokes[0];
        let bar_y = bar.points[0].1;
        let num = p
            .runs
            .iter()
            .min_by(|a, b| a.baseline.total_cmp(&b.baseline))
            .unwrap();
        let den = p
            .runs
            .iter()
            .max_by(|a, b| a.baseline.total_cmp(&b.baseline))
            .unwrap();
        assert!(num.baseline < bar_y, "numerator above the bar");
        assert!(den.baseline > bar_y, "denominator below the bar");
    }

    #[test]
    fn sqrt_draws_a_radical() {
        let p = laid("\\sqrt{x}");
        assert_eq!(p.strokes.len(), 1);
        assert_eq!(p.strokes[0].points.len(), 4);
        assert!(p.width > laid("x").width);
    }

    #[test]
    fn scripts_raise_and_lower() {
        let p = laid("x^2_3");
        assert_eq!(p.runs.len(), 3);
        let base = p.runs[0].baseline;
        let sup = p.runs[1].baseline;
        let sub = p.runs[2].baseline;
        assert!(sup < base, "superscript baseline above base");
        assert!(sub > base, "subscript baseline below base");
    }

    #[test]
    fn nested_fraction_narrows() {
        let p = laid("\\frac{\\frac{1}{2}}{3}");
        let plain = laid("\\frac{1}{2}");
        assert!(p.width > plain.width);
        assert!(p.runs.len() == 3);
    }

    #[test]
    fn operators_get_binary_spacing() {
        let tight = laid("a+b");
        let spaced = laid("ab");
        assert!(tight.width > spaced.width);
    }

    #[test]
    fn display_limits_go_above_and_below() {
        let opts = LayoutOptions {
            display: true,
            ..LayoutOptions::default()
        };
        let parsed = parse("\\sum_{i=1}^{n}");
        let p = render(&Node::Seq(parsed.nodes), &opts);
        let sum = p.runs.iter().find(|r| r.text == "∑").unwrap();
        let sup = p.runs.iter().find(|r| r.text == "n").unwrap();
        assert!(sup.baseline < sum.baseline);
    }

    #[test]
    fn accents_add_ink() {
        assert!(!laid("\\hat{x}").strokes.is_empty());
        assert!(!laid("\\bar{x}").strokes.is_empty());
        assert!(!laid("\\vec{x}").strokes.is_empty());
    }

    #[test]
    fn text_is_upright() {
        let p = laid("\\text{if}");
        assert!(p.runs.iter().all(|r| !r.italic));
    }

    #[test]
    fn empty_input_is_zero_sized() {
        let p = laid("");
        assert_eq!(p.width, 0.0);
        assert!(p.runs.is_empty());
    }
}
