//! A 90-day sales dashboard with two plots, three widgets and a trend line.
//!
//! ```text
//! cargo run -p plotforge-live --example dashboard           # serve on :8080
//! cargo run -p plotforge-live --example dashboard -- --html  # write dashboard.html
//! ```

// The dashboard uses small compile-time constants (a 90-day window, a 7-day
// moving average); the integer/f64 conversions below cannot lose information.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use plotforge_live::{Column, Document, Error, PlotSpec, Result, Table};

const DAYS: usize = 90;
const REGIONS: [&str; 3] = ["emea", "amer", "apac"];

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let doc = build()?;
    if std::env::args().any(|argument| argument == "--html") {
        doc.save_html("dashboard.html")?;
        println!("wrote dashboard.html ({} bytes)", doc.to_html().len());
        return Ok(());
    }
    let server = doc.serve("127.0.0.1:8080")?;
    println!("dashboard: {}", server.url());
    println!("drag to zoom, double-click to reset, Ctrl+C to stop");
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}

fn build() -> Result<Document> {
    let day: Vec<f64> = (0..DAYS).map(|index| index as f64).collect();
    let revenue: Vec<f64> = (0..DAYS)
        .map(|index| {
            let t = index as f64;
            1200.0 + (t * 0.06).sin() * 180.0 + t * 4.0 + (t * 0.7).cos() * 25.0
        })
        .collect();
    let orders: Vec<f64> = (0..DAYS)
        .map(|index| {
            let t = index as f64;
            (40.0 + (t * 0.11).cos() * 9.0 + t * 0.12).round()
        })
        .collect();
    let region: Vec<String> = (0..DAYS)
        .map(|index| REGIONS[index % REGIONS.len()].to_string())
        .collect();
    let label: Vec<String> = (0..DAYS)
        .map(|index| {
            format!(
                "day {} · {} · ${:.0}",
                index + 1,
                REGIONS[index % REGIONS.len()],
                revenue[index]
            )
        })
        .collect();

    let sales = Table::from_columns(vec![
        ("day".to_string(), Column::Float(day)),
        ("revenue".to_string(), Column::Float(revenue)),
        ("orders".to_string(), Column::Float(orders)),
        ("region".to_string(), Column::Text(region)),
        ("label".to_string(), Column::Text(label)),
    ])?;

    // One bar per region, not one per day: aggregate before plotting, otherwise
    // 90 rows produce 90 bars with the three labels repeated 30 times each.
    let by_region = sales.group_sum("region", "orders")?;

    let mut doc = Document::new("Sales dashboard");
    doc.add_table("sales", sales);
    doc.add_table("by_region", by_region);
    doc.slider("window", 7.0, DAYS as f64, 30.0)
        .label_mut()
        .insert_str(0, "Window (days): ");
    doc.select("region", &["all", "emea", "amer", "apac"], "all")
        .label_mut()
        .insert_str(0, "Region: ");
    doc.checkbox("trend", true)
        .label_mut()
        .insert_str(0, "Show 7-day trend line");

    doc.on_change(|state, doc| {
        let base = doc
            .table("sales")
            .cloned()
            .ok_or_else(|| Error::UnknownTable("sales".to_string()))?;
        let region = state.string("region").unwrap_or("all").to_string();
        let filtered = if region == "all" {
            base
        } else {
            base.filter_eq("region", &region)?
        };

        let window = state
            .i64("window")
            .unwrap_or(DAYS as i64)
            .clamp(1, DAYS as i64) as usize;
        let len = filtered.len();
        let view = filtered.slice(len.saturating_sub(window), len)?;

        let mut plotted = view.clone();
        if state.bool("trend").unwrap_or(false) {
            let revenue = view.float("revenue")?.to_vec();
            plotted.push_column(
                "trend".to_string(),
                Column::Float(moving_average(&revenue, 7)),
            )?;
        }
        doc.add_table("view", plotted);

        doc.add_plot(
            PlotSpec::scatter("view", "day", "revenue")
                .title(if region == "all" {
                    "Daily revenue"
                } else {
                    "Daily revenue (filtered)"
                })
                .xlabel("day")
                .ylabel("USD")
                .tips("label"),
        );
        if state.bool("trend").unwrap_or(false) {
            doc.add_plot(
                PlotSpec::line("view", "day", "trend")
                    .title("7-day trend")
                    .xlabel("day")
                    .ylabel("USD"),
            );
        }
        doc.add_plot(
            PlotSpec::bar("by_region", "region", "orders")
                .title("Orders by region")
                .xlabel("region")
                .ylabel("orders"),
        );
        Ok(())
    });

    Ok(doc)
}

/// Trailing moving average with a shrinking window at the start.
fn moving_average(values: &[f64], window: usize) -> Vec<f64> {
    let window = window.max(1);
    let mut out = Vec::with_capacity(values.len());
    let mut sum = 0.0;
    for (index, value) in values.iter().enumerate() {
        sum += value;
        if index >= window {
            sum -= values[index - window];
        }
        let count = (index + 1).min(window);
        out.push(sum / count as f64);
    }
    out
}
