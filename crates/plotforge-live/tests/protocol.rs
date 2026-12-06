//! End-to-end protocol tests over real TCP sockets.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::thread;
use std::time::Duration;

use plotforge_live::{Column, Document, PlotSpec, Table};
use serde_json::Value;

fn document() -> Document {
    let table = Table::from_columns(vec![
        (
            "day".to_string(),
            Column::Float((0..40).map(f64::from).collect()),
        ),
        (
            "revenue".to_string(),
            Column::Float((0..40).map(|day| 100.0 + f64::from(day) * 2.5).collect()),
        ),
        (
            "orders".to_string(),
            Column::Float((0..40).map(|day| 30.0 + f64::from(day % 7)).collect()),
        ),
        (
            "region".to_string(),
            Column::Text(
                (0..40)
                    .map(|i| if i % 2 == 0 { "eu" } else { "us" }.to_string())
                    .collect(),
            ),
        ),
        (
            "label".to_string(),
            Column::Text((0..40).map(|i| format!("day {i}")).collect()),
        ),
    ])
    .unwrap();

    let mut doc = Document::new("Protocol harness");
    doc.add_table("sales", table);
    doc.slider("window", 1.0, 40.0, 40.0);
    doc.select("region", &["all", "eu", "us"], "all");
    doc.checkbox("trend", true);
    doc.on_change(|state, doc| {
        let base = doc.table("sales").cloned().unwrap_or_default();
        let region = state.string("region").unwrap_or("all");
        let filtered = if region == "all" {
            base
        } else {
            base.filter_eq("region", region)?
        };
        let window = usize::try_from(state.i64("window").unwrap_or(40).clamp(1, 40)).unwrap_or(1);
        let len = filtered.len();
        let view = filtered.slice(len.saturating_sub(window), len)?;
        doc.add_table("view", view);
        doc.add_plot(
            PlotSpec::scatter("view", "day", "revenue")
                .title("Revenue")
                .tips("label"),
        );
        Ok(())
    });
    doc
}

/// Issue one request and frame the response by `Content-Length`, not by EOF.
///
/// Reading to EOF makes the test depend on FIN-vs-RST: a peer that closes right
/// after writing can reset the connection on macOS, which surfaced as an
/// intermittent failure of the HEAD test. Real HTTP clients frame by length.
fn call(addr: SocketAddr, request: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream.write_all(request.as_bytes()).expect("write request");
    let mut reader = BufReader::new(stream);
    let mut status = 0u16;
    let mut content_length = 0usize;
    let mut first = true;
    let mut line = String::new();
    loop {
        line.clear();
        let read = reader.read_line(&mut line).expect("read response head");
        assert!(read > 0, "connection closed before the head ended");
        if first {
            status = line
                .split_whitespace()
                .nth(1)
                .unwrap_or("0")
                .parse()
                .expect("status code");
            first = false;
        }
        if line == "\r\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse().unwrap_or(0);
            }
        }
    }
    // A HEAD response has Content-Length but no content (RFC 9110 §9.3.2).
    let mut body = Vec::new();
    if !request.starts_with("HEAD ") {
        body.resize(content_length, 0);
        reader.read_exact(&mut body).expect("read response body");
    }
    (status, String::from_utf8_lossy(&body).into_owned())
}

/// Read the whole response until the server half-closes, without assuming a
/// body: used for HEAD and for inspecting headers.
fn raw(addr: SocketAddr, request: &str) -> String {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream.write_all(request.as_bytes()).expect("write request");
    let mut response = Vec::new();
    stream.read_to_end(&mut response).expect("read to EOF");
    String::from_utf8(response).expect("utf-8 response")
}

fn content_length(head: &str) -> usize {
    head.lines()
        .find_map(|line| line.strip_prefix("Content-Length: "))
        .expect("Content-Length present")
        .trim()
        .parse()
        .expect("numeric Content-Length")
}

fn get(addr: SocketAddr, path: &str) -> (u16, String) {
    call(
        addr,
        &format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n"),
    )
}

fn post(addr: SocketAddr, path: &str, body: &str) -> (u16, String) {
    call(
        addr,
        &format!(
            "POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ),
    )
}

#[test]
fn zoom_bounds_round_trip_to_the_client() {
    let server = document().serve("127.0.0.1:0").unwrap();
    let (status, body) = post(
        server.addr,
        "/api/update?xmin=2&xmax=6&ymin=100&ymax=200",
        r#"{"widgets":{}}"#,
    );
    assert_eq!(status, 200);
    let json: Value = serde_json::from_str(&body).unwrap();
    let bounds = json["plots"][0]["bounds"]
        .as_array()
        .expect("bounds array so the client can chain zooms");
    assert_eq!(bounds.len(), 4);
    assert!((bounds[0].as_f64().unwrap() - 2.0).abs() < 1e-9);
    assert!((bounds[1].as_f64().unwrap() - 6.0).abs() < 1e-9);
    assert!((bounds[2].as_f64().unwrap() - 100.0).abs() < 1e-9);
    assert!((bounds[3].as_f64().unwrap() - 200.0).abs() < 1e-9);

    // Clearing the reserved keys restores the data extent.
    let (status, body) = post(
        server.addr,
        "/api/update",
        r#"{"widgets":{"_xmin":null,"_xmax":null,"_ymin":null,"_ymax":null}}"#,
    );
    assert_eq!(status, 200);
    let json: Value = serde_json::from_str(&body).unwrap();
    let bounds = json["plots"][0]["bounds"].as_array().expect("bounds");
    assert!((bounds[0].as_f64().unwrap() - 0.0).abs() < 1e-9);
    assert!((bounds[1].as_f64().unwrap() - 39.0).abs() < 1e-9);
}

#[test]
fn health_reports_ok() {
    let server = document().serve("127.0.0.1:0").unwrap();
    let (status, body) = get(server.addr, "/api/health");
    assert_eq!(status, 200);
    let json: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["version"], "0.1.0");
}

#[test]
fn root_serves_the_shell_with_widgets_and_svg() {
    let server = document().serve("127.0.0.1:0").unwrap();
    let (status, body) = get(server.addr, "/");
    assert_eq!(status, 200);
    assert!(body.starts_with("<!DOCTYPE html>"));
    assert!(body.contains("Protocol harness"));
    assert!(body.contains("data-key=\"window\""));
    assert!(body.contains("data-key=\"region\""));
    assert!(body.contains("data-key=\"trend\""));
    assert!(body.contains("<svg"));
    assert!(body.contains("id=\"p0\""));
    assert!(!body.contains("src=\"http"));
    assert!(!body.contains("href=\"http"));
    assert!(!body.contains("@import"));
}

#[test]
fn state_returns_widgets_and_plots() {
    let server = document().serve("127.0.0.1:0").unwrap();
    let (status, body) = get(server.addr, "/api/state");
    assert_eq!(status, 200);
    let json: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["widgets"]["window"], 40.0);
    assert_eq!(json["widgets"]["region"], "all");
    let plots = json["plots"].as_array().expect("plots array");
    assert_eq!(plots.len(), 1);
    assert_eq!(plots[0]["id"], "p0");
    assert!(plots[0]["svg"].as_str().unwrap().contains("<svg"));
}

#[test]
fn update_applies_widget_state_and_changes_the_svg() {
    let server = document().serve("127.0.0.1:0").unwrap();
    let (_, before) = get(server.addr, "/api/state");
    let (status, body) = post(server.addr, "/api/update", r#"{"widgets":{"window":7}}"#);
    assert_eq!(status, 200);
    assert_ne!(before, body);
    let json: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["widgets"]["window"], 7.0);
    assert!(json["plots"][0]["svg"].as_str().unwrap().contains("<svg"));
}

#[test]
fn filter_select_changes_the_plot() {
    let server = document().serve("127.0.0.1:0").unwrap();
    let (status, body) = post(server.addr, "/api/update", r#"{"widgets":{"region":"eu"}}"#);
    assert_eq!(status, 200);
    let json: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["widgets"]["region"], "eu");
    assert!(json["plots"][0]["svg"].as_str().unwrap().contains("<svg"));
}

#[test]
fn zoom_query_parameters_reach_the_renderer() {
    let server = document().serve("127.0.0.1:0").unwrap();
    let (status, body) = post(
        server.addr,
        "/api/update?xmin=5&xmax=15&ymin=100&ymax=200",
        r#"{"widgets":{}}"#,
    );
    assert_eq!(status, 200);
    let json: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["widgets"]["_xmin"], 5.0);
    assert_eq!(json["widgets"]["_ymax"], 200.0);
}

#[test]
fn bad_json_is_a_400() {
    let server = document().serve("127.0.0.1:0").unwrap();
    let (status, body) = post(server.addr, "/api/update", "{not json");
    assert_eq!(status, 400);
    let json: Value = serde_json::from_str(&body).unwrap();
    assert!(json["error"].as_str().unwrap().contains("invalid JSON"));
}

#[test]
fn invalid_widget_value_is_a_400() {
    let server = document().serve("127.0.0.1:0").unwrap();
    let (status, _) = post(
        server.addr,
        "/api/update",
        r#"{"widgets":{"region":"mars"}}"#,
    );
    assert_eq!(status, 400);
}

#[test]
fn oversized_body_is_a_413() {
    let server = document().serve("127.0.0.1:0").unwrap();
    let mut stream = TcpStream::connect(server.addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let head = "POST /api/update HTTP/1.1\r\nHost: localhost\r\nContent-Length: 2097152\r\n\r\n";
    stream.write_all(head.as_bytes()).unwrap();
    // The server rejects on the declared length, so a short body is enough.
    let _ = stream.write_all(b"{\"widgets\":{}}");
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 413"), "{response}");
}

#[test]
fn unknown_route_is_a_404() {
    let server = document().serve("127.0.0.1:0").unwrap();
    assert_eq!(get(server.addr, "/nope").0, 404);
}

#[test]
fn wrong_method_is_a_405() {
    let server = document().serve("127.0.0.1:0").unwrap();
    assert_eq!(post(server.addr, "/", "{}").0, 405);
    assert_eq!(get(server.addr, "/api/update").0, 405);
    assert_eq!(post(server.addr, "/api/state", "{}").0, 405);
}

/// Connect with `SO_LINGER(0)` so closing sends RST instead of FIN.
fn reset_connection(addr: SocketAddr) {
    let socket =
        socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None).expect("socket");
    socket
        .set_linger(Some(Duration::ZERO))
        .expect("set SO_LINGER(0)");
    socket.connect(&addr.into()).expect("connect");
    drop(socket);
}

#[test]
fn aborted_connections_do_not_stop_the_server() {
    let server = document().serve("127.0.0.1:0").unwrap();
    // Port scanners and probes that reset instead of closing leave aborted
    // connections in the backlog; `accept` can report ECONNABORTED for one of
    // them. That is transient, and it must not end the accept loop, so the
    // health check below has to succeed.
    for _ in 0..64 {
        reset_connection(server.addr);
    }
    thread::sleep(Duration::from_millis(25));
    let (status, body) = get(server.addr, "/api/health");
    assert_eq!(status, 200, "server stopped after aborted connections");
    assert!(body.contains("\"status\":\"ok\""), "body: {body}");
}

#[test]
fn a_client_that_connects_before_sending_is_served() {
    let server = document().serve("127.0.0.1:0").unwrap();
    let mut stream = TcpStream::connect(server.addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    // The server accepts and calls read before the request exists. If the
    // accepted socket inherited the listener's non-blocking flag, that read
    // returns WouldBlock and the handler drops the connection - a reset the
    // caller cannot explain. The 5 s read timeout is the intended behaviour:
    // wait for a slow client rather than discard it.
    thread::sleep(Duration::from_millis(50));
    stream
        .write_all(b"GET /api/health HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .expect("write request");
    let mut response = String::new();
    stream
        .read_to_string(&mut response)
        .expect("read response to EOF");
    assert!(
        response.starts_with("HTTP/1.1 200"),
        "slow client was dropped: {response:?}"
    );
}

#[test]
fn shutdown_stops_accepting() {
    let server = document().serve("127.0.0.1:0").unwrap();
    let addr = server.addr;
    assert_eq!(get(addr, "/api/health").0, 200);
    server.shutdown();
    let failed = TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_err();
    assert!(failed, "server still accepting after shutdown");
}

#[test]
fn head_mirrors_get_without_a_body() {
    let server = document().serve("127.0.0.1:0").unwrap();
    let (get_status, get_body) = get(server.addr, "/");
    assert_eq!(get_status, 200);

    let response = raw(server.addr, "HEAD / HTTP/1.1\r\nHost: localhost\r\n\r\n");
    let (head, body) = response
        .split_once("\r\n\r\n")
        .expect("head terminator present");
    assert!(head.starts_with("HTTP/1.1 200"), "head: {head}");
    assert_eq!(
        content_length(head),
        get_body.len(),
        "HEAD advertises what GET sends"
    );
    assert!(
        body.is_empty(),
        "HEAD must not carry a body, got {} bytes",
        body.len()
    );
}

#[test]
fn head_response_has_headers_but_no_body() {
    let server = document().serve("127.0.0.1:0").unwrap();
    let response = raw(
        server.addr,
        "HEAD /api/health HTTP/1.1\r\nHost: localhost\r\n\r\n",
    );
    let (head, body) = response
        .split_once("\r\n\r\n")
        .expect("head terminator present");
    assert!(head.starts_with("HTTP/1.1 200"), "head: {head}");
    assert!(head.contains("Content-Length: "), "head: {head}");
    assert!(
        body.is_empty(),
        "HEAD must not carry a body, got {} bytes",
        body.len()
    );
}

#[test]
fn head_on_a_post_route_is_405_with_allow() {
    let server = document().serve("127.0.0.1:0").unwrap();
    let response = raw(
        server.addr,
        "HEAD /api/update HTTP/1.1\r\nHost: localhost\r\n\r\n",
    );
    let (head, body) = response
        .split_once("\r\n\r\n")
        .expect("head terminator present");
    assert!(head.starts_with("HTTP/1.1 405"), "head: {head}");
    assert!(head.contains("Allow: POST"), "head: {head}");
    assert!(body.is_empty(), "HEAD 405 must not carry a body");
}

#[test]
fn post_to_a_get_route_lists_allowed_methods() {
    let server = document().serve("127.0.0.1:0").unwrap();
    let response = raw(
        server.addr,
        "POST / HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\n\r\n",
    );
    let (head, _) = response
        .split_once("\r\n\r\n")
        .expect("head terminator present");
    assert!(head.starts_with("HTTP/1.1 405"), "head: {head}");
    assert!(head.contains("Allow: GET, HEAD"), "head: {head}");
}
