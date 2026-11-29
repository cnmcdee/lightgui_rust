# lightgui-designer

The LightGUI visual designer on gtk-rs 0.18 (GTK 3.24) — a port of
`src/main.cpp` (4,751 lines) + `ui/designer.ui` from lightgui
(HEAD `eb0b5fc`).

## What it is

- **Main window** (`LightGUI — C++/GTK`, 1150x720): menu bar, `GtkFixed`
  canvas in a scrolled window, statusbar. Canvas widgets are real GTK
  widgets: click to select, drag to move, Delete removes.
- **Widget palette** (`LightGUI — Widgets`, 250x780): the combined
  **583-entry palette** — the 36 LightGUI buttons from `designer.ui`
  (with 16x16 glyphs) plus all 547 XFrame widgets in their 11 section
  groups, built in code from `data/palette.json` with 16x16 `.ico`
  icons. XFrame clicks write the shared selection file
  (`/tmp/lightgui-selection.txt`, or `$LIGHTGUI_SELECTION`), exactly
  as the standalone XFrame palette does.
- **Object Inspector** (`LightGUI — Object Inspector`, 340x700): its
  own top-level window, separate from the layout window. Property
  editor (per-type tables + common props from `lightgui-core`),
  geometry spins, events pane (`signal → handler()` checkbuttons),
  plus the Bulk parameter and Colour palette sections. The 340px
  width is not in the `.ui` (which says 300): like the C build, the
  bulk combo-with-entry and colour grid widen the inspector's box to
  340 at startup — verified against the C binary on the same display.
- **Code window** (`LightGUI — Code`, 1000x700): its own top-level
  window showing the generated C++/GTK code for the current canvas,
  regenerated from `lightgui-gen` on every open and Generate.
- The four windows open together and park in a cascade (palette left
  of main, inspector right, code below/right) instead of stacking over
  the canvas; closing one only hides it and its View-menu entry brings
  it back.

`ui/designer.ui` is embedded verbatim via `include_str!` and loaded
through `GtkBuilder`. The six windows of the combined IDE (`./ide` in
the C repo) are these four plus the XFrame palette and XFrame layout
windows, which live in the sibling `xframe-palette` / `xframe-layout`
crates.

## Wiring

- `lightgui-core`: palette types, property/event tables, `.fdj`
  load/save (`File → Open/Save`), canonicalisation.
- `lightgui-gen`: `File → Generate` writes a C++/GTK project; the
  code window shows it.
- `data/palette.json` (583 entries) and `data/registry.json` (547
  widgets) are embedded at compile time (`src/palette.rs`).

## Build & run

```sh
cargo build -p lightgui-designer
./target/debug/lightgui-designer        # needs an X display
```

## Tests

```sh
cargo test -p lightgui-designer        # palette + seam tests, no display
```

- `tests/palette.rs` — 583 counts, 11 sections, families, registry
  cross-checks.
- `tests/seam.rs` — Rust port of
  `widgets/tests/test_layout_to_lightgui.py`: all 547 registry names
  through the layout → `.fdj` converter, real `lightgui-core` load,
  real `lightgui-gen` generate. With
  `LIGHTGUI_SEAM_CMAKE_BUILD=1` it also CMake-builds the generated
  project (step 4 of the Python test).

Live (Xvfb) hooks, same names as the C++ designer:

```sh
LIGHTGUI_SELFTEST=1 xvfb-run -a ./target/debug/lightgui-designer
# -> SELFTEST PASS items=1, exit 0

LIGHTGUI_PALETTE_SELFTEST=/tmp/pal.log xvfb-run -a ./target/debug/lightgui-designer
# -> SUMMARY pass=583 fail=0, exit 0

LIGHTGUI_PALETTE_DUMP=/tmp/pal.txt xvfb-run -a ./target/debug/lightgui-designer
# -> 36 LIGHTGUI + 547 XFRAME position lines
```

`LIGHTGUI_ICONS` overrides the XFrame `.ico` directory;
`LIGHTGUI_SELECTION` overrides the selection file path.

## Deliberately not here (sibling crates own them)

- GDB debugger window/settings/toggles → `lightgui-debug`. The Debug
  menu entries report that on the statusbar instead of pretending.
- Codeview widget (syntax highlight, folding, breakpoints), themes,
  preferences, CMake build → `lightgui-support`. Same treatment for
  their menu entries.
- XFrame palette / layout windows → `xframe-palette` /
  `xframe-layout`.

## Known gaps vs `src/main.cpp`

- StockChart draws candles from its CSV data file (fake seeded
  candles until one loads); compare series and indicator panes are
  model-only, not drawn.
- Spreadsheet rows/columns are model-only at design time (the
  generator still emits them); the design-time grid stays 5x4.
- The code window shows generated code as plain monospace text — the
  full codeview widget (highlight/folding/breakpoints) is the
  `lightgui-support` crate's job.
- `Shape`/`Plot` draw simple design-time placeholders (outline /
  sine wave), not the full C draw routines.
