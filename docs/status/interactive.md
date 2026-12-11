# Status — Interactive agent (`plotforge-live`)

Updated 2026-12-06.

## Landed

`crates/plotforge-live`: `Document` with tables, `PlotSpec`s,
widgets and a render callback; hand-written HTTP/1.1 server on `TcpListener`
(thread per connection, 1 MiB cap, 5 s timeout, `Connection: close`); inline
vanilla-JS client with drag-zoom, reset and tooltips; standalone HTML export;
`ServerHandle` with address, URL and shutdown. HEAD is a first-class method
(mirror of GET, header-only, `curl -I` works), a 405 carries `Allow`, and the
accept loop survives transient errors: an aborted client, descriptor pressure
or a failed thread spawn drops only that connection.

## Verification

Unit, protocol, state and doc tests, all passing. Protocol tests
speak raw HTTP over `TcpStream` on an ephemeral port: `GET /` 200 (title,
widgets, inline SVG), `/api/state` 200 JSON, `POST /api/update` 200 and changes
output, malformed JSON 400, invalid widget 400, 2 MiB body 413, unknown route
404, wrong method 405 with `Allow`, `/api/health` 200, HEAD mirroring GET's
headers without a body, 64 reset connections followed by a successful health
check, and a client that connects, waits 50 ms and only then sends its request
(the regression test for the inherited non-blocking flag). Unit tests cover state merging,
reserved keys, unknown keys, column errors, HTML escaping (XSS in title) and
self-containment. Proptest: arbitrary widget JSON never panics the merge.
`clippy -D warnings` and `fmt --check` clean.

Example dashboard: 90 days, slider/select/checkbox, two plots, `--html` mode;
smoke-tested live (health JSON, update response, clean shutdown). Standalone page
is 10,474 bytes with no external URLs.

## Bugs found and fixed

1. `PlotSpec::log_y` was recorded but ignored — now sets a log y-scale.
2. Zoom drift: the client kept reading stale `data-*` bounds after a re-render,
   so a second drag computed from the initial limits. The response now carries
   `bounds` and the client refreshes on every paint; a regression test asserts a
   zoom round-trips.
3. HEAD was rejected with 405, so `curl -I` and uptime monitors failed. Fixed by
   routing GET and HEAD through the same arm and suppressing only the body,
   including on the 413/431 paths.
4. Intermittent `ConnectionReset` on a second request, reproduced by the
   local full-workspace gate and by runs under load. Root cause: macOS makes an accepted socket
   inherit the listener's non-blocking flag (POSIX says inheritance is
   unspecified), so a handler that read before the client's request arrived got
   `WouldBlock` and dropped the connection. The handler now sets the socket
   blocking explicitly; the regression test (connect, wait 50 ms, then send)
   fails 8/8 without that line. The accept loop also no longer treats a
   transient `accept` error as fatal.
5. The active-connection counter leaked if a connection thread panicked; it is
   now an RAII guard, so a panicking thread cannot turn the server into
   permanent 503s.

## Limitations

Request/response only (no websockets/push), one document per process, no auth or
per-user state, demo-grade HTTP (no TLS/keep-alive/compression), tooltips only on
circle-marked plots, drag-zoom maps the whole card including margins.
