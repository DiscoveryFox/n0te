# MiTeX's Typst definitions (for formulas on the iPad)

The `specs/` folder and `mitex.typ` are MiTeX 0.2.4's Typst package (`@preview/mitex:0.2.4`,
https://github.com/mitex-rs/mitex, Apache-2.0, see `LICENSE`), as published in
https://github.com/typst/packages. `crates/desktop/src/typst_math.rs` evaluates the Typst code
the `mitex` crate (also 0.2.4) makes from LaTeX math against `mitex-scope` from these files.

n0te's changes, in `specs/latex/standard.typ`:

- `@preview/xarrow` (GPL-3.0) is not imported; `xarrow` is defined in a line with Typst's own
  `math.stretch` instead (`\xrightarrow{…}` and friends).
- `\KaTeX` no longer uses the symbol `kai`, which Typst 0.15 removed.

`mitex.typ` (it loads MiTeX's WASM converter, not shipped) is kept for reference only.
