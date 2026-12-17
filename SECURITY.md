# Security Policy

## Supported versions

`0.1.x` is the current release line. Security fixes are made on `main` and
released there; older commits are not maintained separately.

## Reporting a vulnerability

Do not open a public issue for a suspected vulnerability. Report it privately
through GitHub's private vulnerability reporting:

1. Open the repository's **Security** tab.
2. Select **Report a vulnerability** (or use
   <https://github.com/virajsabhaya23/rustify/security/advisories/new>).
3. Include the affected crate or binding, the commit or version, a minimal
   reproduction, and the impact you expect.

If private reporting is unavailable, contact the maintainer through the contact
links on <https://github.com/virajsabhaya23> and ask for a private channel before
sharing details.

## Scope

The workspace crates (`mathtext`, `geoproj`, `plotforge`, `plotforge-live`,
`numforge`, `statforge`, `learnforge`), the Python bindings in
`bindings/python`, and the CI workflow are in scope. Reports that are especially
useful include:

- Panics, unbounded memory use, or stack overflow on untrusted input.
- Incorrect escaping or markup injection in SVG, PDF, HTML, or live dashboard
  output.
- Request parsing, connection limits, or path handling issues in
  `plotforge-live`'s HTTP server.
- A vulnerable dependency that the workspace can update or mitigate.

The workspace forbids `unsafe` code. Dependency vulnerabilities that are fixed
upstream should be reported there as well; we track advisories with
`cargo deny check`.

## Response

Reports are reviewed on a best-effort basis. The maintainer will acknowledge a
report and agree on a disclosure timeline with the reporter. This project does
not offer a bug bounty.
