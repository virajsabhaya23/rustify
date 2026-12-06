//! The single adapter between a [`PlotSpec`] and `plotforge`.
//!
//! Keeping every `plotforge` call in this module means a change in the rendering
//! API is a one-file change, and the rest of the crate stays unit-testable.

use plotforge::{Color, Figure, ScaleKind};

use crate::spec::{PlotKind, PlotSpec};
use crate::table::Table;
use crate::{Error, Result};

/// Default series colour (colour-blind-safe blue).
const SERIES: &str = "#2A5D8F";
/// Secondary series colour (muted red) for bars.
const SECONDARY: &str = "#B4483F";

/// Render one spec to a standalone SVG document.
pub(crate) fn plot_to_svg(spec: &PlotSpec, table: &Table) -> Result<String> {
    let mut figure = Figure::new(spec.width_in, spec.height_in);
    {
        let axes = figure.axes(0);
        if !spec.title.is_empty() {
            axes.set_title(spec.title.clone());
        }
        if !spec.xlabel.is_empty() {
            axes.set_xlabel(spec.xlabel.clone());
        }
        if !spec.ylabel.is_empty() {
            axes.set_ylabel(spec.ylabel.clone());
        }
        if let Some((low, high)) = spec.xlim {
            axes.set_xlim(low, high);
        }
        if let Some((low, high)) = spec.ylim {
            axes.set_ylim(low, high);
        }
        if spec.log_y {
            axes.set_yscale(ScaleKind::Log10);
        }
        match spec.kind {
            PlotKind::Line => {
                let (x, y) = xy(spec, table)?;
                axes.line(x, y).color(Color::hex(SERIES)).width(1.6);
            }
            PlotKind::Scatter => {
                let (x, y) = xy(spec, table)?;
                axes.scatter(x, y).color(Color::hex(SERIES));
            }
            PlotKind::Bar => {
                let y_name = spec.y.as_deref().ok_or_else(|| {
                    Error::Render(format!("bar plot `{}` needs a y column", spec.title))
                })?;
                let labels = table.labels_in(&spec.table, &spec.x)?;
                let values = table.column_in(&spec.table, y_name)?.as_float(y_name)?;
                axes.bar(&labels, values).color(Color::hex(SECONDARY));
            }
            PlotKind::Hist => {
                let values = table.column_in(&spec.table, &spec.x)?.as_float(&spec.x)?;
                axes.hist(values, spec.bins).color(Color::hex(SERIES));
            }
        }
    }
    Ok(figure.svg())
}

fn xy<'a>(spec: &PlotSpec, table: &'a Table) -> Result<(&'a [f64], &'a [f64])> {
    let y_name = spec
        .y
        .as_deref()
        .ok_or_else(|| Error::Render(format!("plot `{}` needs a y column", spec.title)))?;
    let x = table.column_in(&spec.table, &spec.x)?.as_float(&spec.x)?;
    let y = table.column_in(&spec.table, y_name)?.as_float(y_name)?;
    if x.len() != y.len() {
        return Err(Error::LengthMismatch {
            expected: x.len(),
            found: y.len(),
        });
    }
    Ok((x, y))
}

/// Annotate `<circle>` markers with `data-tip` attributes for the client.
pub(crate) fn inject_tooltips(svg: String, spec: &PlotSpec, table: &Table) -> String {
    let Some(column) = spec.tip_column.as_deref() else {
        return svg;
    };
    let Ok(source) = table.column_in(&spec.table, column) else {
        return svg;
    };
    let Ok(tips) = source.as_text(column) else {
        return svg;
    };
    let mut out = String::with_capacity(svg.len() + tips.len() * 8);
    let mut rest = svg.as_str();
    let mut index = 0usize;
    while let Some(position) = rest.find("<circle") {
        let split = position + "<circle".len();
        let (head, tail) = rest.split_at(split);
        out.push_str(head);
        if let Some(tip) = tips.get(index) {
            out.push_str(" data-tip=\"");
            out.push_str(&escape_xml(tip));
            out.push('"');
            index += 1;
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}

fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        Table::from_columns(vec![
            (
                "x".to_string(),
                crate::table::Column::Float(vec![0.0, 1.0, 2.0]),
            ),
            (
                "y".to_string(),
                crate::table::Column::Float(vec![1.0, 4.0, 9.0]),
            ),
            (
                "label".to_string(),
                crate::table::Column::Text(vec!["one".into(), "two".into(), "three".into()]),
            ),
        ])
        .unwrap()
    }

    #[test]
    fn tooltips_are_injected_into_markers() {
        let svg = "<svg><circle cx=\"1\" cy=\"2\"/><circle cx=\"3\" cy=\"4\"/></svg>".to_string();
        let spec = PlotSpec::scatter("t", "x", "y").tips("label");
        let annotated = inject_tooltips(svg, &spec, &table());
        assert_eq!(annotated.matches("data-tip=").count(), 2);
        assert!(annotated.contains("data-tip=\"one\""));
        assert!(annotated.contains("data-tip=\"two\""));
    }

    #[test]
    fn tooltips_escape_markup() {
        let table = Table::from_columns(vec![
            ("x".to_string(), crate::table::Column::Float(vec![0.0])),
            ("y".to_string(), crate::table::Column::Float(vec![1.0])),
            (
                "label".to_string(),
                crate::table::Column::Text(vec!["<script>\"".into()]),
            ),
        ])
        .unwrap();
        let svg = "<circle />".to_string();
        let spec = PlotSpec::scatter("t", "x", "y").tips("label");
        let annotated = inject_tooltips(svg, &spec, &table);
        assert!(!annotated.contains("<script>"));
        assert!(annotated.contains("&lt;script&gt;"));
    }

    #[test]
    fn missing_tip_column_is_ignored() {
        let svg = "<circle />".to_string();
        let spec = PlotSpec::scatter("t", "x", "y").tips("nope");
        assert_eq!(inject_tooltips(svg, &spec, &table()), "<circle />");
    }
}
