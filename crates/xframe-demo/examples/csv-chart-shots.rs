//! csv-chart-shots — render every data-plotting stock chart kind with the
//! sample OHLCV CSV and save a PNG per kind, plus the blank (no-data)
//! template for comparison.
//!
//! Run it from the workspace root:
//!
//!     cargo run -p xframe-demo --example csv-chart-shots -- [OUT_DIR] [CSV]
//!
//! Defaults: OUT_DIR `target/csv-shots`, CSV
//! `crates/xframe-demo/examples/data/sample-ohlcv.csv`. Prints one line
//! per kind: rows loaded, series plotted, and how many pixels differ
//! from the same widget rendered with no data (the template) — a
//! populated chart must differ by thousands of pixels, a blank one by
//! zero. PNGs are written via PPM + `convert` (ImageMagick), the same
//! route `xframe-test-runner` uses.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use xframe_core::{Canvas, StyleManager};
use xframe_widgets::create;

const KINDS: &[&str] = &[
    "StockAccumulationDistribution",
    "StockAreaChart",
    "StockBaselineChart",
    "StockCandlestickChart",
    "StockCorrelationView",
    "StockHeikinAshi",
    "StockHollowCandles",
    "StockIndexedComparison",
    "StockLineChart",
    "StockMoneyFlowChart",
    "StockMultiSymbolChart",
    "StockOBVChart",
    "StockOHLCBarChart",
    "StockOverlayChart",
    "StockRatioChart",
    "StockRelativePerformance",
    "StockRenko",
    "StockSectorComparison",
    "StockSpreadChart",
    "StockVWAP",
    "StockVolumeBars",
    "StockVolumeCandles",
    "StockVolumeProfile",
];

const W: i32 = 760;
const H: i32 = 560;

fn render(name: &str, csv: Option<&str>) -> Result<(Vec<u32>, usize), String> {
    let mut w = create(name).ok_or_else(|| format!("no widget {}", name))?;
    w.set_bounds(0, 0, W, H);
    let mut rows = 0;
    if let Some(text) = csv {
        rows = w.load_csv_data(text).map_err(|e| format!("{}: {}", name, e))?;
    }
    let mut canvas = Canvas::new(W, H);
    let mut styles = StyleManager::new();
    w.draw(&mut canvas, &mut styles);
    Ok((canvas.data().to_vec(), rows))
}

fn write_png(pixels: &[u32], out: &Path) -> Result<(), String> {
    let ppm = out.with_extension("ppm");
    let mut f = std::fs::File::create(&ppm).map_err(|e| e.to_string())?;
    writeln!(f, "P6\n{} {}\n255", W, H).map_err(|e| e.to_string())?;
    let mut rgb = Vec::with_capacity(pixels.len() * 3);
    for p in pixels {
        rgb.push(((p >> 16) & 0xff) as u8);
        rgb.push(((p >> 8) & 0xff) as u8);
        rgb.push((p & 0xff) as u8);
    }
    f.write_all(&rgb).map_err(|e| e.to_string())?;
    drop(f);
    let ok = std::process::Command::new("convert")
        .arg(&ppm)
        .arg(out)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let _ = std::fs::remove_file(&ppm);
    if ok {
        Ok(())
    } else {
        Err("convert (ImageMagick) failed".to_string())
    }
}

fn run() -> Result<i32, Box<dyn std::error::Error>> {
    let argv: Vec<String> = std::env::args().collect();
    let out_dir = PathBuf::from(argv.get(1).map(String::as_str).unwrap_or("target/csv-shots"));
    let csv_path = argv
        .get(2)
        .map(String::as_str)
        .unwrap_or("crates/xframe-demo/examples/data/sample-ohlcv.csv");
    let csv = std::fs::read_to_string(csv_path)
        .map_err(|e| format!("--csv {}: {}", csv_path, e))?;
    std::fs::create_dir_all(&out_dir)?;
    // Blank template (no data) for the comparison shot.
    let (blank, _) = render("StockCandlestickChart", None)?;
    write_png(&blank, &out_dir.join("blank-StockCandlestickChart.png"))?;
    println!("blank-StockCandlestickChart.png: 0 rows, template (no series)");
    let mut worst = usize::MAX;
    let mut worst_name = "";
    for name in KINDS {
        let (pixels, rows) = render(name, Some(&csv))?;
        let diff = pixels
            .iter()
            .zip(blank.iter())
            .filter(|(a, b)| a != b)
            .count();
        if diff < worst {
            worst = diff;
            worst_name = name;
        }
        write_png(&pixels, &out_dir.join(format!("{}.png", name)))?;
        println!("{}.png: {} rows, {} pixels differ from blank", name, rows, diff);
    }
    println!("least-different kind: {} ({} pixels)", worst_name, worst);
    Ok(0)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("csv-chart-shots: {}", e);
            ExitCode::from(1)
        }
    }
}
