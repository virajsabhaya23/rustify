//! Minimal HTTP/1.1 server: one thread per connection, no async runtime.
//!
//! This is a demo-grade server, not a production one: no TLS, no keep-alive, no
//! chunked encoding, no compression. It is deliberately small enough to audit
//! (about 300 lines) and bounded in every dimension that a public endpoint
//! needs: header size, body size, connection count and socket timeouts.

use std::io::{BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde_json::{Value, json};

use crate::document::Document;
use crate::{Error, Result};

/// Largest accepted request body.
const MAX_BODY: usize = 1024 * 1024;
/// Largest accepted request head.
const MAX_HEAD: usize = 16 * 1024;
/// Concurrent connection ceiling.
const MAX_CONNECTIONS: usize = 64;
/// Socket read and write timeout.
const IO_TIMEOUT: Duration = Duration::from_secs(5);

/// One in-flight connection, counted while it is alive.
///
/// The slot is released on drop, so a connection thread that panics cannot
/// leak it and turn the server into permanent 503s.
struct ActiveGuard {
    counter: Arc<AtomicUsize>,
}

impl ActiveGuard {
    fn acquire(counter: Arc<AtomicUsize>) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        Self { counter }
    }

    fn over_capacity(&self) -> bool {
        self.counter.load(Ordering::SeqCst) > MAX_CONNECTIONS
    }
}

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A running server. Dropping the handle stops the accept loop.
pub struct ServerHandle {
    /// The address the server is listening on (useful with port `0`).
    pub addr: SocketAddr,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl ServerHandle {
    /// Base URL of the running server.
    #[must_use]
    pub fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Stop accepting connections and wait for the accept thread to finish.
    pub fn shutdown(mut self) {
        self.stop_and_join();
    }

    fn stop_and_join(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl std::fmt::Debug for ServerHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerHandle")
            .field("addr", &self.addr)
            .finish_non_exhaustive()
    }
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.stop_and_join();
    }
}

pub(crate) fn serve(document: Document, addr: &str) -> Result<ServerHandle> {
    let listener = TcpListener::bind(addr).map_err(Error::Io)?;
    let addr = listener.local_addr().map_err(Error::Io)?;
    listener.set_nonblocking(true).map_err(Error::Io)?;
    let stop = Arc::new(AtomicBool::new(false));
    let active = Arc::new(AtomicUsize::new(0));
    let document = Arc::new(document);
    let flag = Arc::clone(&stop);

    let join = thread::spawn(move || {
        while !flag.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _peer)) => {
                    let guard = ActiveGuard::acquire(Arc::clone(&active));
                    if guard.over_capacity() {
                        let mut stream = stream;
                        let _ =
                            write_response(&mut stream, &Response::text(503, "server busy"), true);
                        continue;
                    }
                    let document = Arc::clone(&document);
                    // The guard moves into the connection thread and releases
                    // the slot when the thread ends, panics included. If the
                    // spawn fails, the closure (and the guard) is dropped here
                    // and the accept loop keeps running.
                    let _ = thread::Builder::new().spawn(move || {
                        let _guard = guard;
                        let _ = handle(stream, &document);
                    });
                }
                Err(ref error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(2));
                }
                Err(_) => {
                    // `accept` also fails transiently: ECONNABORTED when a peer
                    // resets while its connection waits in the backlog, EMFILE
                    // or EINTR under load. Treating any of those as fatal would
                    // let one aborted client stop the whole dashboard, so back
                    // off for one poll interval and keep accepting.
                    thread::sleep(Duration::from_millis(2));
                }
            }
        }
    });

    Ok(ServerHandle {
        addr,
        stop,
        join: Some(join),
    })
}

fn handle(mut stream: TcpStream, document: &Document) -> std::io::Result<()> {
    // The listener is non-blocking so the accept loop can poll its stop flag.
    // BSD-derived systems (macOS) let the accepted socket inherit that flag,
    // unlike Linux: without this line a handler that wins the race against the
    // client's request gets `WouldBlock` from its first read and drops the
    // connection, which the client sees as a reset. POSIX leaves inheritance
    // unspecified, so set it explicitly on every platform.
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let mut reader = BufReader::new(stream.try_clone()?);

    let mut head = Vec::with_capacity(1024);
    let mut chunk = [0u8; 2048];
    loop {
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            return Ok(());
        }
        head.extend_from_slice(&chunk[..read]);
        if head.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
        if head.len() > MAX_HEAD {
            return write_response(
                &mut stream,
                &Response::text(431, "request header too large"),
                !head.starts_with(b"HEAD "),
            );
        }
    }

    let Some(end) = head
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|position| position + 4)
    else {
        return write_response(
            &mut stream,
            &Response::text(431, "request header too large"),
            !head.starts_with(b"HEAD "),
        );
    };

    let head_text = String::from_utf8_lossy(&head[..end]).into_owned();
    let mut body = head[end..].to_vec();

    let mut lines = head_text.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or("/");

    let mut content_length = 0usize;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse().unwrap_or(0);
            }
        }
    }

    if content_length > MAX_BODY {
        return write_response(
            &mut stream,
            &Response::error(413, "request body too large"),
            method != "HEAD",
        );
    }
    while body.len() < content_length {
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
        if body.len() > MAX_BODY {
            return write_response(
                &mut stream,
                &Response::error(413, "request body too large"),
                method != "HEAD",
            );
        }
    }
    body.truncate(content_length);

    let (path, query) = target
        .split_once('?')
        .map_or((target, ""), |(path, query)| (path, query));

    let response = match path {
        "/" if method == "GET" || method == "HEAD" => Response::html(document.to_html()),
        "/api/health" if method == "GET" || method == "HEAD" => {
            Response::json(json!({"status": "ok", "version": env!("CARGO_PKG_VERSION")}))
        }
        "/api/state" if method == "GET" || method == "HEAD" => {
            match document.default_snapshot_json() {
                Ok(body) => Response::json_body(body),
                Err(error) => Response::error(500, &error.to_string()),
            }
        }
        "/api/update" if method == "POST" => match update(document, &body, query) {
            Ok(body) => Response::json_body(body),
            Err((status, message)) => Response::error(status, &message),
        },
        "/" | "/api/health" | "/api/state" => Response::method_not_allowed("GET, HEAD"),
        "/api/update" => Response::method_not_allowed("POST"),
        _ => Response::not_found(),
    };
    write_response(&mut stream, &response, method != "HEAD")
}

fn update(
    document: &Document,
    body: &[u8],
    query: &str,
) -> std::result::Result<String, (u16, String)> {
    let mut incoming: Value =
        serde_json::from_slice(body).map_err(|error| (400, format!("invalid JSON: {error}")))?;
    merge_zoom(&mut incoming, query).map_err(|message| (400, message))?;
    let snapshot = document
        .render_update(&incoming)
        .map_err(|error| match error {
            crate::Error::InvalidWidget { .. } | crate::Error::InvalidRequest(_) => {
                (400, error.to_string())
            }
            other => (500, other.to_string()),
        })?;
    Ok(document.state_json(&snapshot))
}

fn merge_zoom(body: &mut Value, query: &str) -> std::result::Result<(), String> {
    let Some(zoom) = parse_zoom(query)? else {
        return Ok(());
    };
    let object = body
        .as_object_mut()
        .ok_or_else(|| "request body must be a JSON object".to_string())?;
    let widgets = object
        .entry("widgets".to_string())
        .or_insert_with(|| json!({}));
    let widgets = widgets
        .as_object_mut()
        .ok_or_else(|| "\"widgets\" must be a JSON object".to_string())?;
    for (key, value) in zoom {
        widgets.insert(key.to_string(), Value::from(value));
    }
    Ok(())
}

fn parse_zoom(query: &str) -> std::result::Result<Option<Vec<(&'static str, f64)>>, String> {
    let mut values = Vec::new();
    for pair in query.split('&') {
        let Some((key, raw)) = pair.split_once('=') else {
            continue;
        };
        let name = match key {
            "xmin" => crate::widgets::RESERVED_XMIN,
            "xmax" => crate::widgets::RESERVED_XMAX,
            "ymin" => crate::widgets::RESERVED_YMIN,
            "ymax" => crate::widgets::RESERVED_YMAX,
            _ => continue,
        };
        let text = percent_decode(raw);
        let number: f64 = text
            .parse()
            .map_err(|_| format!("query parameter `{key}` must be a number"))?;
        if !number.is_finite() {
            return Err(format!("query parameter `{key}` must be finite"));
        }
        values.push((name, number));
    }
    Ok(if values.is_empty() {
        None
    } else {
        Some(values)
    })
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = String::with_capacity(value.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(char::from(byte));
                    index += 3;
                    continue;
                }
                out.push('%');
                index += 1;
            }
            b'+' => {
                out.push(' ');
                index += 1;
            }
            byte => {
                out.push(char::from(byte));
                index += 1;
            }
        }
    }
    out
}

struct Response {
    status: u16,
    content_type: &'static str,
    body: Vec<u8>,
    allow: Option<&'static str>,
}

impl Response {
    fn html(body: String) -> Self {
        Self {
            status: 200,
            content_type: "text/html; charset=utf-8",
            body: body.into_bytes(),
            allow: None,
        }
    }

    #[allow(clippy::needless_pass_by_value)] // the value is serialised immediately; no clone needed
    fn json(value: Value) -> Self {
        Self::json_body(value.to_string())
    }

    fn json_body(body: String) -> Self {
        Self {
            status: 200,
            content_type: "application/json; charset=utf-8",
            body: body.into_bytes(),
            allow: None,
        }
    }

    fn error(status: u16, message: &str) -> Self {
        Self {
            status,
            content_type: "application/json; charset=utf-8",
            body: json!({"error": message}).to_string().into_bytes(),
            allow: None,
        }
    }

    fn text(status: u16, message: &str) -> Self {
        Self {
            status,
            content_type: "text/plain; charset=utf-8",
            body: message.as_bytes().to_vec(),
            allow: None,
        }
    }

    fn not_found() -> Self {
        Self::error(404, "not found")
    }

    /// RFC 9110 §15.5.6 requires a 405 to list the methods the resource does
    /// support.
    fn method_not_allowed(allow: &'static str) -> Self {
        let mut response = Self::error(405, "method not allowed");
        response.allow = Some(allow);
        response
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Unknown",
    }
}

fn write_response(
    stream: &mut TcpStream,
    response: &Response,
    include_body: bool,
) -> std::io::Result<()> {
    let allow = response
        .allow
        .map(|allow| format!("Allow: {allow}\r\n"))
        .unwrap_or_default();
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n{allow}\r\n",
        response.status,
        reason(response.status),
        response.content_type,
        response.body.len()
    );
    stream.write_all(head.as_bytes())?;
    // RFC 9110 §9.3.2: a HEAD response carries the same header fields a GET
    // would (including Content-Length) but no content.
    if include_body {
        stream.write_all(&response.body)?;
    }
    stream.flush()?;
    // Half-close instead of just dropping the socket. Closing a socket that
    // still has unread inbound bytes can make macOS send RST, which can discard
    // a response the peer has not finished reading; a FIN lets it read a clean
    // EOF. `Connection: close` means the write half is never used again.
    let _ = stream.shutdown(std::net::Shutdown::Write);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_decoding() {
        assert_eq!(percent_decode("1.5"), "1.5");
        assert_eq!(percent_decode("-1%2E5"), "-1.5");
        assert_eq!(percent_decode("a+b"), "a b");
        assert_eq!(percent_decode("%zz"), "%zz");
    }

    #[test]
    fn zoom_params_are_recognised() {
        let zoom = parse_zoom("xmin=1&xmax=2&other=3").unwrap().unwrap();
        assert_eq!(zoom.len(), 2);
        assert_eq!(zoom[0].0, crate::widgets::RESERVED_XMIN);
        assert!((zoom[1].1 - 2.0).abs() < 1e-12);
    }

    #[test]
    fn bad_zoom_params_error() {
        assert!(parse_zoom("xmin=abc").is_err());
        assert!(parse_zoom("xmin=inf").is_err());
        assert!(parse_zoom("").unwrap().is_none());
    }
}
