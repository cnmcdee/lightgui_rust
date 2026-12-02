# Per-widget examples

One minimal complete Rust program per widget kind
(`examples/<WidgetName>.rs`, 547 files, generated — do not edit by hand;
regenerate with `python3 /opt/lightgui-docs/rust_docs.py gen-examples`).

Every example calls `xframe_demo::run_widget("<Name>", false, None, None)`,
which is the shared runner in `crates/xframe-demo/src/lib.rs`: it opens an
800x600 window, creates the real widget for that registry kind via
`xframe_widgets::create`, draws it with the `default` style, and runs the
event loop (expose / button press-release / motion / key / close) until Esc,
`q`, or window close. The `xframe-demo` binary is the same runner with
flags:

    cargo run -p xframe-demo -- <WidgetName> [--dark] [--hold SECS] [--geometry X,Y,W,H]
    cargo run -p xframe-demo -- --list   # all 547 names

Run one example:

    cargo run -p xframe-demo --example GtkButton

Each example was run under Xvfb and screenshotted by
`xframe-test-runner` (see `/opt/lightgui-docs/rust_results.csv` on
hot_chicago); the screenshots are on the widget's docs page at
https://rustdoc.lightgui.com/<widget>/.
