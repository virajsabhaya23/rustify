//! The document model: tables, plot specs, widgets and a render callback.
//!
//! A [`Document`] is immutable from the server's point of view. Every request
//! takes a cheap clone, resets the plot list to the base state, runs the
//! `on_change` callback and renders. That makes concurrent requests
//! independent — no locks, no cross-request state leaks — and makes the whole
//! pipeline trivially reproducible.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Map, Value, json};

use crate::html;
use crate::http::{self, ServerHandle};
use crate::spec::PlotSpec;
use crate::table::Table;
use crate::widgets::{
    RESERVED_XMAX, RESERVED_XMIN, RESERVED_YMAX, RESERVED_YMIN, Widget, WidgetState,
};
use crate::{Error, Result};

type Renderer = Arc<dyn Fn(&WidgetState, &mut Document) -> Result<()> + Send + Sync>;

/// Identifier of a table registered with a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TableId(usize);

impl TableId {
    /// Position of the table in the document.
    #[must_use]
    pub fn index(self) -> usize {
        self.0
    }
}

/// One rendered plot.
#[derive(Clone, Debug, PartialEq)]
pub struct PlotOutput {
    /// Stable DOM id (`p0`, `p1`, …).
    pub id: String,
    /// Self-contained SVG document.
    pub svg: String,
    /// Effective `[xmin, xmax, ymin, ymax]`, used by the client for drag-zoom.
    pub bounds: Option<[f64; 4]>,
}

/// A rendered document: widget values plus plots.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    /// The widget state the snapshot was rendered for.
    pub widgets: WidgetState,
    /// One entry per plot, in registration order.
    pub plots: Vec<PlotOutput>,
}

/// A server-rendered interactive document.
#[derive(Clone, Default)]
pub struct Document {
    title: String,
    tables: Vec<(String, Table)>,
    base_plots: Vec<PlotSpec>,
    plots: Vec<PlotSpec>,
    widgets: Vec<Widget>,
    defaults: WidgetState,
    renderer: Option<Renderer>,
    rendering: bool,
}

impl std::fmt::Debug for Document {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Document")
            .field("title", &self.title)
            .field("tables", &self.tables.len())
            .field("plots", &self.base_plots.len())
            .field("widgets", &self.widgets)
            .finish_non_exhaustive()
    }
}

impl Document {
    /// Create an empty document with a title.
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    /// The document title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Rename the document.
    pub fn set_title(&mut self, title: impl Into<String>) {
        self.title = title.into();
    }

    /// Register (or replace) a named table.
    pub fn add_table(&mut self, name: &str, table: Table) -> TableId {
        if let Some(index) = self
            .tables
            .iter()
            .position(|(existing, _)| existing == name)
        {
            self.tables[index].1 = table;
            return TableId(index);
        }
        self.tables.push((name.to_string(), table));
        TableId(self.tables.len() - 1)
    }

    /// Look up a table by name.
    #[must_use]
    pub fn table(&self, name: &str) -> Option<&Table> {
        self.tables
            .iter()
            .find(|(existing, _)| existing == name)
            .map(|(_, table)| table)
    }

    /// Names of all registered tables.
    #[must_use]
    pub fn table_names(&self) -> Vec<&str> {
        self.tables.iter().map(|(name, _)| name.as_str()).collect()
    }

    /// Add a plot to the base document (and therefore to every render).
    pub fn add_plot(&mut self, spec: PlotSpec) {
        if !self.rendering {
            self.base_plots.push(spec.clone());
        }
        self.plots.push(spec);
    }

    /// Plots registered on the base document, before any render callback runs.
    #[must_use]
    pub fn base_plots(&self) -> &[PlotSpec] {
        &self.base_plots
    }

    /// Add or replace a slider, returning it for label customisation.
    pub fn slider(&mut self, key: &str, min: f64, max: f64, value: f64) -> &mut Widget {
        let index = self.upsert_widget(Widget::slider(key, min, max, value));
        let default = self.widgets[index].default_value();
        self.defaults.set(key.to_string(), default);
        &mut self.widgets[index]
    }

    /// Add or replace a select, returning it for label customisation.
    pub fn select(&mut self, key: &str, options: &[&str], value: &str) -> &mut Widget {
        let index = self.upsert_widget(Widget::select(key, options, value));
        let default = self.widgets[index].default_value();
        self.defaults.set(key.to_string(), default);
        &mut self.widgets[index]
    }

    /// Add or replace a checkbox, returning it for label customisation.
    pub fn checkbox(&mut self, key: &str, value: bool) -> &mut Widget {
        let index = self.upsert_widget(Widget::checkbox(key, value));
        let default = self.widgets[index].default_value();
        self.defaults.set(key.to_string(), default);
        &mut self.widgets[index]
    }

    fn upsert_widget(&mut self, widget: Widget) -> usize {
        if let Some(index) = self
            .widgets
            .iter()
            .position(|existing| existing.key() == widget.key())
        {
            self.widgets[index] = widget;
            index
        } else {
            self.widgets.push(widget);
            self.widgets.len() - 1
        }
    }

    /// All widgets, in registration order.
    #[must_use]
    pub fn widgets(&self) -> &[Widget] {
        &self.widgets
    }

    /// Default widget state.
    #[must_use]
    pub fn defaults(&self) -> &WidgetState {
        &self.defaults
    }

    /// Register the callback that rebuilds derived tables and plots.
    ///
    /// The callback receives the merged widget state and must be deterministic:
    /// it runs for every request that renders the document.
    pub fn on_change(
        &mut self,
        callback: impl Fn(&WidgetState, &mut Document) -> Result<()> + Send + Sync + 'static,
    ) {
        self.renderer = Some(Arc::new(callback));
    }

    /// Merge an incoming update into the defaults, validating widget values.
    ///
    /// Unknown non-reserved keys are ignored. Reserved keys (`_xmin`, `_xmax`,
    /// `_ymin`, `_ymax`) accept numbers or `null`, where `null` clears the zoom.
    ///
    /// # Errors
    ///
    /// Rejects a non-object body, a non-object `"widgets"` member, wrong value
    /// types, and select values outside their options.
    pub fn apply_update(&self, incoming: &Value) -> Result<WidgetState> {
        let mut state = self.defaults.clone();
        let Value::Object(object) = incoming else {
            return Err(Error::InvalidRequest(
                "request body must be a JSON object".to_string(),
            ));
        };
        let widgets = match object.get("widgets") {
            Some(Value::Object(widgets)) => widgets,
            Some(_) => {
                return Err(Error::InvalidRequest(
                    "\"widgets\" must be a JSON object".to_string(),
                ));
            }
            None => object,
        };
        for (key, value) in widgets {
            if let Some(widget) = self.widgets.iter().find(|widget| widget.key() == key) {
                state.set(key.clone(), widget.coerce(value)?);
            } else if key.starts_with('_') {
                Self::apply_reserved(&mut state, key, value)?;
            }
        }
        Ok(state)
    }

    fn apply_reserved(state: &mut WidgetState, key: &str, value: &Value) -> Result<()> {
        if !matches!(
            key,
            RESERVED_XMIN | RESERVED_XMAX | RESERVED_YMIN | RESERVED_YMAX
        ) {
            return Ok(());
        }
        if value.is_null() {
            state.remove(key);
            return Ok(());
        }
        let number = value
            .as_f64()
            .or_else(|| value.as_str().and_then(|text| text.parse::<f64>().ok()))
            .filter(|number| number.is_finite())
            .ok_or_else(|| {
                Error::InvalidRequest(format!(
                    "reserved key `{key}` must be a finite number or null"
                ))
            })?;
        state.set(key.to_string(), Value::from(number));
        Ok(())
    }

    /// Render the document for a given state.
    ///
    /// # Errors
    ///
    /// Fails when the renderer errors, a plot references a missing table or
    /// column, or a column has the wrong type.
    pub fn snapshot(&self, state: &WidgetState) -> Result<Snapshot> {
        let mut work = self.clone();
        work.rendering = true;
        work.plots = work.base_plots.clone();
        if let Some(renderer) = work.renderer.clone() {
            renderer(state, &mut work)?;
        }
        work.rendering = false;

        let mut outputs = Vec::with_capacity(work.plots.len());
        for (index, spec) in work.plots.iter().enumerate() {
            let table = work
                .tables
                .iter()
                .find(|(name, _)| name == &spec.table)
                .map(|(_, table)| table)
                .ok_or_else(|| Error::UnknownTable(spec.table.clone()))?;
            let svg = crate::render::plot_to_svg(spec, table)?;
            let svg = crate::render::inject_tooltips(svg, spec, table);
            let (xlim, ylim) = spec.effective_limits(table, Some(state));
            let bounds = match (xlim, ylim) {
                (Some((x0, x1)), Some((y0, y1))) => Some([x0, x1, y0, y1]),
                _ => None,
            };
            outputs.push(PlotOutput {
                id: format!("p{index}"),
                svg,
                bounds,
            });
        }
        Ok(Snapshot {
            widgets: state.clone(),
            plots: outputs,
        })
    }

    /// Validate an update and render the resulting snapshot.
    ///
    /// # Errors
    ///
    /// Propagates [`Document::apply_update`] and [`Document::snapshot`] errors.
    pub fn render_update(&self, incoming: &Value) -> Result<Snapshot> {
        let state = self.apply_update(incoming)?;
        self.snapshot(&state)
    }

    /// Render the default state as the JSON wire format.
    ///
    /// # Errors
    ///
    /// Propagates rendering errors.
    pub fn default_snapshot_json(&self) -> Result<String> {
        let snapshot = self.snapshot(&self.defaults)?;
        Ok(self.state_json(&snapshot))
    }

    /// Serialise a snapshot to the `/api/state` JSON shape.
    ///
    /// Each plot carries `id`, `svg` and `bounds`. `bounds` is
    /// `[xmin, xmax, ymin, ymax]` for plots whose limits resolve (needed by the
    /// client so a second drag-zoom starts from the current view), or `null`
    /// when they do not.
    #[must_use]
    pub fn state_json(&self, snapshot: &Snapshot) -> String {
        let plots: Vec<Value> = snapshot
            .plots
            .iter()
            .map(|plot| {
                let bounds = plot.bounds.map_or(Value::Null, |b| json!(b));
                json!({"id": plot.id, "svg": plot.svg, "bounds": bounds})
            })
            .collect();
        json!({"widgets": snapshot.widgets.as_object(), "plots": plots}).to_string()
    }

    /// A self-contained HTML page with inline CSS, JS and the initial SVG.
    ///
    /// If the initial render fails, the page shows the error instead of
    /// panicking: a broken dashboard should still explain itself.
    #[must_use]
    pub fn to_html(&self) -> String {
        match self.snapshot(&self.defaults) {
            Ok(snapshot) => html::document_shell(self, &snapshot),
            Err(error) => html::error_shell(self, &error.to_string()),
        }
    }

    /// Write [`Document::to_html`] to a file.
    ///
    /// # Errors
    ///
    /// Propagates filesystem errors.
    pub fn save_html(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        std::fs::write(path, self.to_html())
    }

    /// Start the HTTP server on `addr` (for example `127.0.0.1:0`).
    ///
    /// # Errors
    ///
    /// Fails when the address cannot be bound or the listener misconfigured.
    pub fn serve(&self, addr: &str) -> Result<ServerHandle> {
        http::serve(self.clone(), addr)
    }

    pub(crate) fn title_text(&self) -> &str {
        &self.title
    }
}

/// Reserved keys accepted by [`Document::apply_update`].
#[must_use]
pub fn reserved_keys() -> &'static [&'static str] {
    &[RESERVED_XMIN, RESERVED_XMAX, RESERVED_YMIN, RESERVED_YMAX]
}

/// Convenience: build an incoming-update value from a widget map.
///
/// Takes the map by value so the request path does not clone every widget value.
#[must_use]
#[allow(clippy::needless_pass_by_value)]
pub fn update_body(widgets: Map<String, Value>) -> Value {
    json!({ "widgets": widgets })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> Document {
        let table = Table::new()
            .with_float("x", vec![0.0, 1.0, 2.0])
            .unwrap()
            .with_float("y", vec![0.0, 2.0, 4.0])
            .unwrap();
        let mut doc = Document::new("Test");
        doc.add_table("t", table);
        doc.add_plot(PlotSpec::line("t", "x", "y"));
        doc
    }

    #[test]
    fn widgets_set_defaults() {
        let mut doc = doc();
        doc.slider("window", 1.0, 90.0, 30.0);
        doc.checkbox("trend", true);
        assert_eq!(doc.defaults().f64("window"), Some(30.0));
        assert_eq!(doc.defaults().bool("trend"), Some(true));
        assert_eq!(doc.widgets().len(), 2);
    }

    #[test]
    fn update_validates_and_clamps() {
        let mut doc = doc();
        doc.slider("window", 1.0, 90.0, 30.0);
        let state = doc
            .apply_update(&json!({"widgets": {"window": 500}}))
            .unwrap();
        assert_eq!(state.f64("window"), Some(90.0));
    }

    #[test]
    fn unknown_widget_keys_are_ignored() {
        let doc = doc();
        let state = doc
            .apply_update(&json!({"widgets": {"nope": 1, "other": "x"}}))
            .unwrap();
        assert!(!state.as_object().contains_key("nope"));
    }

    #[test]
    fn reserved_zoom_keys_round_trip_and_clear() {
        let doc = doc();
        let state = doc
            .apply_update(&json!({"widgets": {"_xmin": 0.5, "_xmax": 1.5}}))
            .unwrap();
        assert_eq!(
            state.f64_pair(RESERVED_XMIN, RESERVED_XMAX),
            Some((0.5, 1.5))
        );
        let cleared = doc
            .apply_update(&json!({"widgets": {"_xmin": null}}))
            .unwrap();
        assert!(cleared.get(RESERVED_XMIN).is_none());
    }

    #[test]
    fn bad_bodies_are_rejected() {
        let doc = doc();
        assert!(doc.apply_update(&json!([])).is_err());
        assert!(doc.apply_update(&json!({"widgets": 3})).is_err());
        assert!(
            doc.apply_update(&json!({"widgets": {"_xmin": "abc"}}))
                .is_err()
        );
    }

    #[test]
    fn renderer_rebuilds_plots_deterministically() {
        let mut doc = doc();
        doc.slider("window", 1.0, 3.0, 3.0);
        doc.on_change(|state, doc| {
            let window = state.i64("window").unwrap_or(3).clamp(1, 3);
            let base = doc.table("t").cloned().unwrap_or_default();
            let len = base.len();
            let start = len.saturating_sub(window as usize);
            doc.add_table("visible", base.slice(start, len)?);
            doc.add_plot(PlotSpec::scatter("visible", "x", "y").title("window"));
            Ok(())
        });
        let first = doc.snapshot(doc.defaults()).unwrap();
        let second = doc.snapshot(doc.defaults()).unwrap();
        assert_eq!(first.plots.len(), 2);
        assert_eq!(first, second);
    }

    #[test]
    fn adding_plots_inside_a_render_does_not_accumulate() {
        let mut doc = doc();
        doc.on_change(|_state, doc| {
            doc.add_plot(PlotSpec::line("t", "x", "y"));
            Ok(())
        });
        for _ in 0..3 {
            let snapshot = doc.snapshot(doc.defaults()).unwrap();
            assert_eq!(snapshot.plots.len(), 2);
        }
    }

    #[test]
    fn table_replacement_keeps_id() {
        let mut doc = doc();
        let first = doc.add_table("t", Table::new());
        let second = doc.add_table("t", Table::new());
        assert_eq!(first, second);
        assert_eq!(doc.table_names(), vec!["t"]);
    }

    #[test]
    fn update_body_helper_builds_widgets_member() {
        let mut widgets = Map::new();
        widgets.insert("a".to_string(), Value::from(1.0));
        let body = update_body(widgets);
        assert!(body.get("widgets").is_some());
    }
}
