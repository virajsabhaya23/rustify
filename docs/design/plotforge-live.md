# Design: `plotforge-live` — the missing Bokeh/Dash layer

Owner: Interactive agent · Status: 0.1 built · Contract: `docs/api-contracts.md` §5

## Problem

Bokeh (5.6M/month), Dash (8.0M), Panel (1.2M) and Streamlit (22.0M) all solve
the same problem: a Python process owns the data and the callback, and the
browser is a thin client. Rust has **no native equivalent**. The `plotly` and
`charming` crates emit JavaScript that a browser must execute, which means the
Rust process is a template engine, not the application.

The capability matrix is therefore 0.10 covered by the best native crate, the
largest gap in the analysis (5.8). That is why this crate exists.

## API

```rust
let mut doc = Document::new("Sales");
doc.add_table("sales", sales_table);
doc.add_plot(PlotSpec::line("sales", "day", "revenue").title("Revenue"));
doc.slider("window", 1.0, 90.0, 30.0);
doc.select("region", &["all", "north", "south"], "all");
doc.checkbox("trend", true);

doc.on_change(|state, doc| {
    let window = state.number("window").unwrap_or(30.0) as usize;
    let region = state.text("region").unwrap_or("all");
    doc.replace_table("sales", derived(window, region));
    Ok(())
});

let server = doc.serve("127.0.0.1:8080")?;  // non-blocking, returns the bound addr
doc.save_html("dashboard.html")?;           // standalone, no external URLs
```

## Architecture

* **Document** is immutable from the server's point of view. Each request clones
  it, resets plots to base state, applies widget values, runs the renderer, and
  renders every `PlotSpec` through `plotforge` to SVG. Requests are independent:
  no locks, no cross-request state leaks, trivially reproducible.
* **HTTP** is hand-written HTTP/1.1 on `std::net::TcpListener`: thread per
  connection, `Connection: close`, 1 MiB body cap, 5 s timeout. No tokio, no
  hyper. The surface is four routes; a full server framework would be more code
  than the feature. Transient `accept` failures (a peer that resets while its
  connection waits in the backlog, descriptor pressure) are retried after a 2 ms
  back-off instead of ending the loop,   and a connection thread that cannot be
  spawned drops only that connection. The listener is non-blocking so the accept
  loop can poll its stop flag, but each accepted socket is explicitly set back
  to blocking: on macOS it inherits the listener's non-blocking flag, which
  would make a handler drop a client that has not sent its request yet.
* **Client** is ~200 lines of vanilla JS embedded as a `const &str`: render
  widgets, POST state, swap `innerHTML`, drag-to-zoom, double-click reset, hover
  tooltips from `data-tip` attributes injected into the SVG.
* **Zoom** merges `?xmin=&xmax=&ymin=&ymax=` into reserved widget state keys
  (`_xmin`…). The response includes the effective `bounds` so a second drag does
  not compute from stale limits — a real bug caught by the tests.

## Why it is differentiated

1. **No client-side charting library.** The browser never receives data or a
   spec; it receives rendered SVG. That removes an entire class of
   version-skew and hydration bugs.
2. **No build step.** The HTML is one string; `save_html` produces a file that
   works from the filesystem.
3. **Deterministic rendering.** The same widget state produces byte-identical
   SVG, so a dashboard can be snapshotted in a test.
4. **Honest scope.** Request/response, one document, no auth, no TLS — stated in
   the docs instead of half-implemented.

## Non-goals for 0.1

WebSockets/streaming, multi-document sessions, authentication, TLS, and
horizontal scaling. Each is a roadmap item with a reason.

## WASM and native

Native only: it owns a socket. The standalone `to_html` output is static and
works anywhere.

## Benchmarks it must beat

The Python alternatives are frameworks, so wall-clock is dominated by process
startup; the meaningful numbers are per-request latency and page size.

| Metric | Target | Measured |
| --- | --- | --- |
| Full render pass, 10k-point line, 4 plots | < 100 ms | criterion `protocol` bench |
| State JSON build, 4 plots | < 1 ms | criterion `protocol` bench |
| Standalone HTML page | < 50 KB | 10.5 KB (example dashboard) |
| Update round-trip (localhost, 90-day data) | < 20 ms | exercised by protocol tests |

## Test plan (as built)

Unit, raw-TCP protocol, state and doc tests. Protocol tests speak **raw HTTP
over `TcpStream`** against an ephemeral port: `GET /` 200 with widgets and inline
SVG; `/api/state` valid JSON; `POST /api/update` changes output; malformed JSON
400; invalid widget 400; 2 MiB body 413; unknown route 404; wrong method 405;
`/api/health` ok. Unit tests cover defaults, merging, reserved keys, unknown
keys, column errors, HTML escaping (XSS attempt in a title), and self-containment
(no external URLs). Proptest: arbitrary widget JSON never panics the merge.
