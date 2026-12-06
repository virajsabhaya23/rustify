# Status — Interactive agent (`plotforge-live`)

Updated 2026-12-06.

## Landed

`crates/plotforge-live` (3,205 lines): `Document` with tables, `PlotSpec`s,
widgets and a render callback; hand-written HTTP/1.1 server on `TcpListener`
(thread per connection, 1 MiB cap, 5 s timeout, `Connection: close`); inline
vanilla-JS client with drag-zoom, reset and tooltips; standalone HTML export;
`ServerHandle` with address, URL and shutdown.

## Verification

37 unit + 14 protocol + 13 state + 2 doc tests = **66 passed**. Protocol tests
speak raw HTTP over `TcpStream` on an ephemeral port: `GET /` 200 (title,
widgets, inline SVG), `/api/state` 200 JSON, `POST /api/update` 200 and changes
output, malformed JSON 400, invalid widget 400, 2 MiB body 413, unknown route
404, wrong method 405, `/api/health` 200. Unit tests cover state merging,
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

## Limitations

Request/response only (no websockets/push), one document per process, no auth or
per-user state, demo-grade HTTP (no TLS/keep-alive/compression), tooltips only on
circle-marked plots, drag-zoom maps the whole card including margins.
