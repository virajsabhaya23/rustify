# rustify Python bindings

PyO3 + maturin bindings for `plotforge`, `numforge` and `statforge`. This is the
gradual-adoption path: keep the Python program, move the figure pipeline or a hot
numeric path to Rust.

```bash
cd bindings/python
python3 -m venv .venv && . .venv/bin/activate
pip install maturin
maturin develop --release
python - <<'PY'
import rustify

fig = rustify.Figure(6.0, 4.0)
fig.title("Damped response $e^{-t/6}\\sin t$")
fig.line([0, 1, 2, 3], [0.0, 0.8, 0.9, 0.6], color="#0072B2", width=1.6, label="signal")
fig.xlabel("time $t$ (s)")
fig.legend()
fig.save_svg("figure.svg")

print(rustify.normal_cdf(1.96))          # 0.9750021048517795
print(rustify.ols_summary("y,x\n2,1\n4,2\n5,3\n4,4\n5,5\n", "y ~ x"))
PY
```

## What is exposed

| Python | Rust |
| --- | --- |
| `rustify.Figure(w, h)` | `plotforge::Figure` |
| `.title/.xlabel/.ylabel/.line/.scatter/.bar/.hist/.legend/.grid` | the `Axes` façade |
| `.svg()`, `.pdf()`, `.save_svg()`, `.save_pdf()` | the SVG/PDF backends |
| `rustify.erf`, `rustify.ln_gamma`, `rustify.normal_cdf` | `numforge::special`, `numforge::dist` |
| `rustify.ols_summary(csv, formula)` | `statforge::ols` + `Summary` display |

## Deliberate limits

* `Figure::theme()` consumes the figure in Rust, so it is not exposed in 0.1.
* No NumPy zero-copy: sequences are copied into `Vec<f64>`. That is fine for
  figure-sized data and honest about the cost.
* No `statforge` result object — only the formatted summary. A structured result
  (`params`, `bse`, `pvalues`) is a 0.2 item; it needs a stable Python object
  design, not a dict of floats.
* The wheel is `abi3-py39`, so one build works on CPython ≥ 3.9.

## Why this is a separate workspace

The library workspace must build on a machine with no Python at all (CI, WASM,
embedded). Keeping PyO3 out of it means `cargo test --workspace` never needs an
interpreter, and the bindings can rev their PyO3 version independently.

## License

Dual-licensed under [MIT](../../LICENSE-MIT) or [Apache-2.0](../../LICENSE-APACHE),
at your option.
