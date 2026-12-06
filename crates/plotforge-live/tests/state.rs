//! Document semantics, HTML shell and property tests.

use plotforge_live::{
    Column, Document, PlotSpec, RESERVED_XMAX, RESERVED_XMIN, Table, WidgetState,
};
use proptest::prelude::*;
use serde_json::{Map, Value, json};

fn table() -> Table {
    Table::from_columns(vec![
        (
            "x".to_string(),
            Column::Float((0..20).map(f64::from).collect()),
        ),
        (
            "y".to_string(),
            Column::Float((0..20).map(|i| f64::from(i).powi(2)).collect()),
        ),
        (
            "g".to_string(),
            Column::Text(
                (0..20)
                    .map(|i| if i % 2 == 0 { "a" } else { "b" }.to_string())
                    .collect(),
            ),
        ),
    ])
    .unwrap()
}

fn document() -> Document {
    let mut doc = Document::new("State tests");
    doc.add_table("t", table());
    doc.add_plot(PlotSpec::line("t", "x", "y").title("y over x"));
    doc
}

#[test]
fn html_shell_is_self_contained() {
    let html = document().to_html();
    assert!(html.contains("<style>"));
    assert!(html.contains("<script>"));
    assert!(!html.contains("src=\"http"));
    assert!(!html.contains("href=\"http"));
    assert!(!html.contains("@import"));
    assert!(!html.contains("cdn"));
}

#[test]
fn titles_are_escaped() {
    let mut doc = document();
    doc.set_title("<script>alert(1)</script>");
    let html = doc.to_html();
    assert!(!html.contains("<script>alert(1)</script>"));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
}

#[test]
fn html_has_a_stable_initial_render() {
    let doc = document();
    assert_eq!(doc.to_html(), doc.to_html());
}

#[test]
fn snapshot_is_byte_stable() {
    let doc = document();
    let a = doc.snapshot(doc.defaults()).unwrap();
    let b = doc.snapshot(doc.defaults()).unwrap();
    assert_eq!(a, b);
    assert_eq!(a.plots.len(), 1);
    assert!(a.plots[0].svg.contains("<svg"));
    assert!(a.plots[0].bounds.is_some());
}

#[test]
fn update_defaults_are_preserved() {
    let doc = document();
    let state = doc.apply_update(&json!({})).unwrap();
    assert_eq!(state, *doc.defaults());
}

#[test]
fn unknown_keys_do_not_leak_into_state() {
    let mut doc = document();
    doc.slider("w", 0.0, 10.0, 5.0);
    let state = doc
        .apply_update(&json!({"widgets": {"w": 1.0, "garbage": [1, 2, 3]}}))
        .unwrap();
    assert_eq!(state.f64("w"), Some(1.0));
    assert!(state.get("garbage").is_none());
}

#[test]
fn reserved_keys_are_validated() {
    let doc = document();
    let state = doc
        .apply_update(&json!({"widgets": {"_xmin": 1.0, "_xmax": 2.0}}))
        .unwrap();
    assert_eq!(
        state.f64_pair(RESERVED_XMIN, RESERVED_XMAX),
        Some((1.0, 2.0))
    );
    assert!(
        doc.apply_update(&json!({"widgets": {"_xmin": "nope"}}))
            .is_err()
    );
    assert!(
        doc.apply_update(&json!({"widgets": {"_nonsense": 1.0}}))
            .is_ok()
    );
}

#[test]
fn missing_table_is_reported() {
    let mut doc = Document::new("broken");
    doc.add_plot(PlotSpec::line("nope", "x", "y"));
    let error = doc.snapshot(doc.defaults()).unwrap_err();
    assert!(error.to_string().contains("unknown table"));
    assert!(doc.to_html().contains("Render failed"));
}

#[test]
fn missing_column_is_reported() {
    let mut doc = Document::new("broken");
    doc.add_table("t", table());
    doc.add_plot(PlotSpec::line("t", "x", "nope"));
    let error = doc.snapshot(doc.defaults()).unwrap_err();
    assert!(error.to_string().contains("unknown column"));
}

#[test]
fn save_html_writes_a_file() {
    let path = std::env::temp_dir().join("plotforge-live-state-test.html");
    document().save_html(&path).unwrap();
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(written.contains("State tests"));
    let _ = std::fs::remove_file(path);
}

#[test]
fn state_json_shape_matches_the_contract() {
    let doc = document();
    let json = doc.default_snapshot_json().unwrap();
    let value: Value = serde_json::from_str(&json).unwrap();
    assert!(value.get("widgets").is_some());
    let plots = value["plots"].as_array().unwrap();
    assert_eq!(plots[0]["id"], "p0");
    assert!(plots[0]["svg"].as_str().unwrap().contains("<svg"));
}

fn value_strategy() -> impl Strategy<Value = Value> {
    prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        any::<f64>().prop_map(|number| if number.is_finite() {
            Value::from(number)
        } else {
            Value::Null
        }),
        "[A-Za-z_]{0,8}".prop_map(Value::String),
        Just(json!({"nested": 1})),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn arbitrary_updates_never_panic(
        entries in prop::collection::vec(("[A-Za-z_]{0,10}", value_strategy()), 0..12)
    ) {
        let mut doc = document();
        doc.slider("w", 0.0, 1.0, 0.5);
        let mut map = Map::new();
        for (key, value) in entries {
            map.insert(key, value);
        }
        let body = Value::Object(map);
        let _ = doc.apply_update(&body);
        let _ = doc.to_html();
    }

    #[test]
    fn arbitrary_widget_state_round_trips(state in prop::collection::hash_map("[a-z_]{1,6}", any::<f64>(), 0..6)) {
        let mut widget_state = WidgetState::new();
        for (key, value) in state {
            if value.is_finite() {
                widget_state.set(key, Value::from(value));
            }
        }
        let snapshot = document().snapshot(&widget_state).unwrap();
        prop_assert_eq!(snapshot.widgets, widget_state);
    }
}
