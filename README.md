# lightgui_rust — LightGUI ported to Rust

Rust port of [LightGUI](https://github.com/cnmcdee/lightgui)
(HEAD `eb0b5fc`): an XFrame-native form designer with 547 XFrame widgets.
See `PORTING_PLAN.md` for the survey and module map.

## Workspace

| Crate | C++ source | Status |
|---|---|---|
| `crates/lightgui-core` | `src/model.h`, `src/props.h`, `src/events.h`, `src/project_io.cpp`, `canonicalize()` in `src/main.cpp` | done |
| `crates/lightgui-gen` | `src/generator.cpp` / `src/generator.h` (emits C++/XFrame, byte-identical) | done |
| `crates/lightgui-debug` | `src/debugger.cpp` / `src/debugger.h` (GDB/MI) | in progress |
| `crates/lightgui-support` | data extraction (registry, palette, indicators) | in progress |

`probe/` is the step-0 crates.io probe (standalone, excluded from the
workspace). `data/` / `tools/` are generated data + extraction tooling.

## Build / test

```sh
cargo test    # workspace; rustc/cargo are login-shell-only: use `bash -lc`
cargo build   # must be warning-free (the C++ build was zero-warning)
```

Rust 1.100.1 stable, GTK 3.24 (gtk-rs 0.18), serde/serde_json 1.0.

## Docs

- `docs/stock-charts-csv.md` — how the stock chart widgets ingest
  plotting data (CSV format, per-kind series, clear/populate, limits).
