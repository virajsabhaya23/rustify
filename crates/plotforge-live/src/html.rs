//! The HTML shell and the inline browser client.
//!
//! Everything is inline: no CDN, no fonts, no build step. The client is ~90
//! lines of vanilla JavaScript that posts widget state and swaps the SVG the
//! server returns.

use std::fmt::Write as _;

use crate::document::{Document, Snapshot};
use crate::spec::format_number;
use crate::widgets::Widget;

const CSS: &str = "\
:root{color-scheme:light dark;--bg:#fbfaf7;--fg:#1c1b19;--muted:#6b675f;--line:#e2ddd3;--card:#fff;--accent:#2a5d8f}\n\
@media (prefers-color-scheme:dark){:root{--bg:#141413;--fg:#efece5;--muted:#a19b90;--line:#2f2d2a;--card:#1b1a19;--accent:#7aa9d6}}\n\
*{box-sizing:border-box}\n\
body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.5 -apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif}\n\
.pf-header{padding:28px 32px 8px}\n\
.pf-header h1{margin:0;font-size:24px;letter-spacing:-.01em}\n\
.pf-sub{margin:6px 0 0;color:var(--muted);font-size:13px}\n\
.pf-controls{display:flex;flex-wrap:wrap;gap:20px;padding:16px 32px 4px}\n\
.pf-w{display:flex;flex-direction:column;gap:6px;min-width:180px}\n\
.pf-w-label{font-size:12px;text-transform:uppercase;letter-spacing:.06em;color:var(--muted)}\n\
.pf-w input[type=range]{width:100%;accent-color:var(--accent)}\n\
.pf-w select,.pf-w input[type=text]{padding:6px 8px;border:1px solid var(--line);border-radius:6px;background:var(--card);color:inherit}\n\
.pf-w output{font-variant-numeric:tabular-nums;font-size:13px;color:var(--muted)}\n\
.pf-w.pf-checkbox{flex-direction:row;align-items:center;gap:8px;min-width:0}\n\
.pf-plots{display:grid;gap:20px;padding:12px 32px 40px}\n\
.pf-plot{background:var(--card);border:1px solid var(--line);border-radius:10px;padding:10px;overflow:hidden;cursor:crosshair}\n\
.pf-plot svg{display:block;width:100%;height:auto}\n\
.pf-empty{color:var(--muted);padding:0 32px}\n\
.pf-tip{position:fixed;display:none;pointer-events:none;background:var(--fg);color:var(--bg);font-size:12px;padding:4px 8px;border-radius:5px;z-index:9}\n\
.pf-error{display:none;margin:0 32px;padding:10px 14px;border-radius:8px;background:#fbe9e7;color:#8a1c12;font-size:13px}\n";

const JS: &str = r#"
(function () {
  "use strict";
  var tip = document.getElementById("pf-tip");
  var banner = document.getElementById("pf-error");

  function readState() {
    var state = {};
    document.querySelectorAll("[data-key]").forEach(function (el) {
      var key = el.getAttribute("data-key");
      if (el.type === "checkbox") { state[key] = el.checked; }
      else if (el.type === "range" || el.type === "number") { state[key] = Number(el.value); }
      else { state[key] = el.value; }
    });
    return state;
  }

  function paint(snapshot) {
    (snapshot.plots || []).forEach(function (plot) {
      var node = document.getElementById(plot.id);
      if (!node) { return; }
      node.innerHTML = plot.svg;
      // Keep the drag-zoom bounds in step with the plot we just swapped in,
      // otherwise a second drag would start from the previous view.
      if (plot.bounds && plot.bounds.length === 4) {
        node.dataset.xmin = plot.bounds[0];
        node.dataset.xmax = plot.bounds[1];
        node.dataset.ymin = plot.bounds[2];
        node.dataset.ymax = plot.bounds[3];
      } else {
        ["xmin", "xmax", "ymin", "ymax"].forEach(function (key) { delete node.dataset[key]; });
      }
    });
    document.querySelectorAll("output[data-out]").forEach(function (out) {
      var input = document.querySelector('[data-key="' + out.getAttribute("data-out") + '"]');
      if (input) { out.textContent = input.type === "range" ? input.value : ""; }
    });
  }

  function fail(message) {
    if (!banner) { return; }
    banner.textContent = String(message);
    banner.style.display = "block";
    window.setTimeout(function () { banner.style.display = "none"; }, 6000);
  }

  function send(extra, query) {
    var body = { widgets: Object.assign({}, readState(), extra || {}) };
    return fetch("/api/update" + (query || ""), {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(body)
    }).then(function (response) {
      if (!response.ok) {
        return response.json().then(function (payload) {
          throw new Error(payload && payload.error ? payload.error : "update failed: " + response.status);
        });
      }
      return response.json();
    }).then(paint).catch(fail);
  }

  document.querySelectorAll("[data-key]").forEach(function (el) {
    el.addEventListener("input", function () { send(); });
    el.addEventListener("change", function () { send(); });
  });

  document.querySelectorAll(".pf-plot").forEach(function (node) {
    var origin = null;
    node.addEventListener("mousedown", function (event) { origin = { x: event.clientX, y: event.clientY }; });
    node.addEventListener("mouseup", function (event) {
      if (!origin) { return; }
      var start = origin;
      origin = null;
      var rect = node.getBoundingClientRect();
      if (!rect.width || !rect.height) { return; }
      if (Math.abs(event.clientX - start.x) < 12 || Math.abs(event.clientY - start.y) < 12) { return; }
      var x0 = parseFloat(node.dataset.xmin), x1 = parseFloat(node.dataset.xmax);
      var y0 = parseFloat(node.dataset.ymin), y1 = parseFloat(node.dataset.ymax);
      if (!isFinite(x0) || !isFinite(x1) || !isFinite(y0) || !isFinite(y1) || x1 <= x0 || y1 <= y0) { return; }
      var left = Math.min(start.x, event.clientX), right = Math.max(start.x, event.clientX);
      var top = Math.min(start.y, event.clientY), bottom = Math.max(start.y, event.clientY);
      var ax = x0 + (left - rect.left) / rect.width * (x1 - x0);
      var bx = x0 + (right - rect.left) / rect.width * (x1 - x0);
      var by = y1 - (top - rect.top) / rect.height * (y1 - y0);
      var ay = y1 - (bottom - rect.top) / rect.height * (y1 - y0);
      send(null, "?xmin=" + ax + "&xmax=" + bx + "&ymin=" + ay + "&ymax=" + by);
    });
    node.addEventListener("dblclick", function () {
      send({ _xmin: null, _xmax: null, _ymin: null, _ymax: null });
    });
  });

  document.addEventListener("mousemove", function (event) {
    if (!tip || !(event.target instanceof Element)) { return; }
    var marked = event.target.closest("[data-tip]");
    if (!marked) { tip.style.display = "none"; return; }
    tip.textContent = marked.getAttribute("data-tip");
    tip.style.display = "block";
    tip.style.left = Math.min(event.clientX + 14, window.innerWidth - 180) + "px";
    tip.style.top = Math.max(event.clientY - 32, 8) + "px";
  });
})();
"#;

pub(crate) fn document_shell(doc: &Document, snapshot: &Snapshot) -> String {
    let title = escape_html(doc.title_text());
    let widgets: String = doc
        .widgets()
        .iter()
        .map(|widget| widget_markup(widget, snapshot))
        .collect();
    let mut plots = String::with_capacity(snapshot.plots.len() * 4096);
    for plot in &snapshot.plots {
        let bounds = plot.bounds.map_or_else(String::new, |b| {
            format!(
                " data-xmin=\"{:.6}\" data-xmax=\"{:.6}\" data-ymin=\"{:.6}\" data-ymax=\"{:.6}\"",
                b[0], b[1], b[2], b[3]
            )
        });
        // Writing to a String cannot fail.
        let _ = write!(
            plots,
            "<div class=\"pf-plot\" id=\"{}\"{}>{}</div>",
            escape_html(&plot.id),
            bounds,
            plot.svg
        );
    }
    let empty = if snapshot.plots.is_empty() {
        "<p class=\"pf-empty\">No plots registered.</p>"
    } else {
        ""
    };
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<title>{title}</title>\n<style>{CSS}</style>\n</head>\n<body>\n\
<header class=\"pf-header\"><h1>{title}</h1>\
<p class=\"pf-sub\">Server-rendered SVG by plotforge-live &middot; pan/zoom and widgets round-trip to Rust</p></header>\n\
<section class=\"pf-controls\">{widgets}</section>\n\
<main class=\"pf-plots\">{plots}{empty}</main>\n\
<div id=\"pf-tip\" class=\"pf-tip\"></div>\n\
<div id=\"pf-error\" class=\"pf-error\"></div>\n\
<script>{JS}</script>\n</body>\n</html>\n"
    )
}

pub(crate) fn error_shell(doc: &Document, message: &str) -> String {
    let title = escape_html(doc.title_text());
    let message = escape_html(message);
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>{title}</title>\
<style>{CSS}</style></head><body><header class=\"pf-header\"><h1>{title}</h1></header>\
<div class=\"pf-error\" style=\"display:block\">Render failed: {message}</div></body></html>\n"
    )
}

fn widget_markup(widget: &Widget, snapshot: &Snapshot) -> String {
    let key = escape_html(widget.key());
    let label = escape_html(widget.label());
    match widget {
        Widget::Slider { min, max, .. } => {
            let value = snapshot.widgets.f64(widget.key()).unwrap_or(*min);
            let step = ((max - min) / 100.0).max(1e-9);
            format!(
                "<label class=\"pf-w pf-slider\"><span class=\"pf-w-label\">{label}</span>\
<input type=\"range\" data-key=\"{key}\" min=\"{min}\" max=\"{max}\" step=\"{step}\" value=\"{value}\">\
<output data-out=\"{key}\">{}</output></label>",
                format_number(value)
            )
        }
        Widget::Select { options, .. } => {
            let current = snapshot.widgets.string(widget.key()).unwrap_or_default();
            let mut options_html = String::with_capacity(options.len() * 48);
            for option in options {
                let selected = if option == current { " selected" } else { "" };
                // Writing to a String cannot fail.
                let _ = write!(
                    options_html,
                    "<option value=\"{}\"{}>{}</option>",
                    escape_html(option),
                    selected,
                    escape_html(option)
                );
            }
            let options = options_html;
            format!(
                "<label class=\"pf-w pf-select\"><span class=\"pf-w-label\">{label}</span>\
<select data-key=\"{key}\">{options}</select></label>"
            )
        }
        Widget::Checkbox { .. } => {
            let checked = if snapshot.widgets.bool(widget.key()).unwrap_or(false) {
                " checked"
            } else {
                ""
            };
            format!(
                "<label class=\"pf-w pf-checkbox\"><input type=\"checkbox\" data-key=\"{key}\"{checked}>\
<span class=\"pf-w-label\">{label}</span></label>"
            )
        }
    }
}

/// Escape text for HTML and XML content and attributes.
pub(crate) fn escape_html(text: &str) -> String {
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

    #[test]
    fn escapes_dangerous_characters() {
        assert_eq!(
            escape_html("<script>\"&'"),
            "&lt;script&gt;&quot;&amp;&#39;"
        );
    }

    #[test]
    fn css_and_js_have_no_external_urls() {
        for asset in [CSS, JS] {
            assert!(!asset.contains("http://"));
            assert!(!asset.contains("https://"));
            assert!(!asset.contains("@import"));
        }
    }
}
