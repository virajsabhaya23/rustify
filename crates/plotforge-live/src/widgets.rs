//! Widget definitions and the widget-state value type.
//!
//! State is a plain JSON object: it round-trips through `/api/update` without a
//! schema and can carry new widget kinds later without breaking old clients.
//! Reserved keys (leading underscore) hold pan/zoom limits.

use serde_json::{Map, Value};

use crate::{Error, Result};

/// Reserved key: zoomed x minimum.
pub const RESERVED_XMIN: &str = "_xmin";
/// Reserved key: zoomed x maximum.
pub const RESERVED_XMAX: &str = "_xmax";
/// Reserved key: zoomed y minimum.
pub const RESERVED_YMIN: &str = "_ymin";
/// Reserved key: zoomed y maximum.
pub const RESERVED_YMAX: &str = "_ymax";

/// A control rendered above the plots.
#[derive(Clone, Debug, PartialEq)]
pub enum Widget {
    /// Numeric range control.
    Slider {
        /// State key.
        key: String,
        /// Minimum value.
        min: f64,
        /// Maximum value.
        max: f64,
        /// Current value.
        value: f64,
        /// Step size.
        step: f64,
        /// Display label.
        label: String,
    },
    /// Single-choice control.
    Select {
        /// State key.
        key: String,
        /// Allowed values.
        options: Vec<String>,
        /// Current value.
        value: String,
        /// Display label.
        label: String,
    },
    /// Boolean toggle.
    Checkbox {
        /// State key.
        key: String,
        /// Current value.
        value: bool,
        /// Display label.
        label: String,
    },
}

impl Widget {
    /// Build a slider, clamping the initial value into range.
    #[must_use]
    pub fn slider(key: &str, min: f64, max: f64, value: f64) -> Self {
        let (min, max) = if min <= max { (min, max) } else { (max, min) };
        Widget::Slider {
            key: key.to_string(),
            min,
            max,
            value: value.clamp(min, max),
            step: ((max - min) / 100.0).max(1e-9),
            label: key.to_string(),
        }
    }

    /// Build a select. An unknown initial value falls back to the first option.
    #[must_use]
    pub fn select(key: &str, options: &[&str], value: &str) -> Self {
        let options: Vec<String> = options.iter().map(ToString::to_string).collect();
        let value = if options.iter().any(|option| option == value) {
            value.to_string()
        } else {
            options.first().cloned().unwrap_or_default()
        };
        Widget::Select {
            key: key.to_string(),
            options,
            value,
            label: key.to_string(),
        }
    }

    /// Build a checkbox.
    #[must_use]
    pub fn checkbox(key: &str, value: bool) -> Self {
        Widget::Checkbox {
            key: key.to_string(),
            value,
            label: key.to_string(),
        }
    }

    /// The state key this widget writes.
    #[must_use]
    pub fn key(&self) -> &str {
        match self {
            Widget::Slider { key, .. }
            | Widget::Select { key, .. }
            | Widget::Checkbox { key, .. } => key,
        }
    }

    /// The display label.
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Widget::Slider { label, .. }
            | Widget::Select { label, .. }
            | Widget::Checkbox { label, .. } => label,
        }
    }

    /// Mutable access to the display label, for builder-style customisation.
    pub fn label_mut(&mut self) -> &mut String {
        match self {
            Widget::Slider { label, .. }
            | Widget::Select { label, .. }
            | Widget::Checkbox { label, .. } => label,
        }
    }

    /// `"slider"`, `"select"` or `"checkbox"`.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Widget::Slider { .. } => "slider",
            Widget::Select { .. } => "select",
            Widget::Checkbox { .. } => "checkbox",
        }
    }

    /// The default state value contributed by this widget.
    #[must_use]
    pub fn default_value(&self) -> Value {
        match self {
            Widget::Slider { value, .. } => Value::from(*value),
            Widget::Select { value, .. } => Value::String(value.clone()),
            Widget::Checkbox { value, .. } => Value::Bool(*value),
        }
    }

    /// Slider bounds, if this is a slider.
    #[must_use]
    pub fn range(&self) -> Option<(f64, f64)> {
        match self {
            Widget::Slider { min, max, .. } => Some((*min, *max)),
            _ => None,
        }
    }

    /// Allowed values, if this is a select.
    #[must_use]
    pub fn options(&self) -> Option<&[String]> {
        match self {
            Widget::Select { options, .. } => Some(options),
            _ => None,
        }
    }

    /// Validate and normalise an incoming value for this widget.
    ///
    /// Sliders accept numbers or numeric strings and clamp into range; selects
    /// require one of their options; checkboxes require a boolean.
    pub(crate) fn coerce(&self, value: &Value) -> Result<Value> {
        match self {
            Widget::Slider { key, min, max, .. } => {
                let number = value
                    .as_f64()
                    .or_else(|| value.as_str().and_then(|text| text.parse::<f64>().ok()))
                    .ok_or_else(|| Error::InvalidWidget {
                        key: key.clone(),
                        message: "slider value must be a number".to_string(),
                    })?;
                if !number.is_finite() {
                    return Err(Error::InvalidWidget {
                        key: key.clone(),
                        message: "slider value must be finite".to_string(),
                    });
                }
                Ok(Value::from(number.clamp(*min, *max)))
            }
            Widget::Checkbox { key, .. } => match value {
                Value::Bool(flag) => Ok(Value::Bool(*flag)),
                _ => Err(Error::InvalidWidget {
                    key: key.clone(),
                    message: "checkbox value must be a boolean".to_string(),
                }),
            },
            Widget::Select { key, options, .. } => {
                let text = value.as_str().ok_or_else(|| Error::InvalidWidget {
                    key: key.clone(),
                    message: "select value must be a string".to_string(),
                })?;
                if options.iter().any(|option| option == text) {
                    Ok(Value::String(text.to_string()))
                } else {
                    Err(Error::InvalidWidget {
                        key: key.clone(),
                        message: format!("value `{text}` is not one of the options"),
                    })
                }
            }
        }
    }
}

/// Widget values plus reserved pan/zoom keys.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WidgetState {
    values: Map<String, Value>,
}

impl WidgetState {
    /// Empty state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of stored keys.
    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Whether no keys are stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// Borrow a raw value.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }

    /// Store a raw value.
    pub fn set(&mut self, key: impl Into<String>, value: Value) {
        self.values.insert(key.into(), value);
    }

    /// Remove a key, if present.
    pub fn remove(&mut self, key: &str) {
        self.values.remove(key);
    }

    /// Merge an object of values; JSON `null` removes the key.
    pub fn merge(&mut self, values: &Map<String, Value>) {
        for (key, value) in values {
            if value.is_null() {
                self.values.remove(key);
            } else {
                self.values.insert(key.clone(), value.clone());
            }
        }
    }

    /// Borrow the underlying object.
    #[must_use]
    pub fn as_object(&self) -> &Map<String, Value> {
        &self.values
    }

    /// Read a numeric value (numbers or numeric strings).
    #[must_use]
    pub fn f64(&self, key: &str) -> Option<f64> {
        self.values.get(key).and_then(|value| {
            value
                .as_f64()
                .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        })
    }

    /// Read an integer value.
    #[must_use]
    pub fn i64(&self, key: &str) -> Option<i64> {
        self.f64(key).and_then(|number| {
            if number.is_finite() {
                #[allow(clippy::cast_possible_truncation)]
                Some(number as i64)
            } else {
                None
            }
        })
    }

    /// Read a string value.
    #[must_use]
    pub fn string(&self, key: &str) -> Option<&str> {
        self.values.get(key).and_then(Value::as_str)
    }

    /// Read a boolean value.
    #[must_use]
    pub fn bool(&self, key: &str) -> Option<bool> {
        self.values.get(key).and_then(Value::as_bool)
    }

    /// Read a numeric pair, requiring both keys.
    #[must_use]
    pub fn f64_pair(&self, low: &str, high: &str) -> Option<(f64, f64)> {
        let low = self.f64(low)?;
        let high = self.f64(high)?;
        if low.is_finite() && high.is_finite() && high > low {
            Some((low, high))
        } else {
            None
        }
    }

    /// Parse a state object.
    ///
    /// # Errors
    ///
    /// Fails when the value is not a JSON object.
    pub fn from_value(value: &Value) -> Result<Self> {
        match value {
            Value::Object(map) => Ok(Self {
                values: map.clone(),
            }),
            Value::Null => Ok(Self::new()),
            _ => Err(Error::InvalidRequest(
                "widget state must be a JSON object".to_string(),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn slider_clamps_on_construction() {
        let widget = Widget::slider("w", 0.0, 10.0, 99.0);
        assert_eq!(widget.default_value(), json!(10.0));
    }

    #[test]
    fn slider_coerces_numbers_and_strings() {
        let widget = Widget::slider("w", 0.0, 10.0, 5.0);
        assert_eq!(widget.coerce(&json!(3)).unwrap(), json!(3.0));
        assert_eq!(widget.coerce(&json!("7")).unwrap(), json!(7.0));
        assert_eq!(widget.coerce(&json!(42)).unwrap(), json!(10.0));
        assert!(widget.coerce(&json!("nope")).is_err());
    }

    #[test]
    fn select_rejects_unknown_options() {
        let widget = Widget::select("r", &["all", "eu"], "all");
        assert!(widget.coerce(&json!("eu")).is_ok());
        assert!(widget.coerce(&json!("us")).is_err());
        assert!(widget.coerce(&json!(1)).is_err());
    }

    #[test]
    fn checkbox_requires_bool() {
        let widget = Widget::checkbox("t", false);
        assert_eq!(widget.coerce(&json!(true)).unwrap(), json!(true));
        assert!(widget.coerce(&json!("true")).is_err());
    }

    #[test]
    fn merge_deletes_on_null() {
        let mut state = WidgetState::new();
        state.set("a", json!(1.0));
        let mut incoming = Map::new();
        incoming.insert("a".to_string(), Value::Null);
        incoming.insert("b".to_string(), json!("x"));
        state.merge(&incoming);
        assert!(state.get("a").is_none());
        assert_eq!(state.string("b"), Some("x"));
    }

    #[test]
    fn pair_requires_order() {
        let mut state = WidgetState::new();
        state.set(RESERVED_XMIN, json!(5.0));
        state.set(RESERVED_XMAX, json!(1.0));
        assert!(state.f64_pair(RESERVED_XMIN, RESERVED_XMAX).is_none());
        state.set(RESERVED_XMAX, json!(9.0));
        assert_eq!(
            state.f64_pair(RESERVED_XMIN, RESERVED_XMAX),
            Some((5.0, 9.0))
        );
    }

    #[test]
    fn from_value_rejects_non_objects() {
        assert!(WidgetState::from_value(&json!([1, 2])).is_err());
        assert!(WidgetState::from_value(&json!(null)).unwrap().is_empty());
    }
}
