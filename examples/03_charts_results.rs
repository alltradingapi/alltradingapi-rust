//! Save a chart image, check a trade result, and scan several assets at once.
//!
//! Run with:  ATA_API_KEY=ap_yourkey cargo run --example charts_results

#![allow(clippy::result_large_err)]

use std::fs;

use alltradingapi::{Client, ResultOptions, ScanOptions, ScreenshotOptions};

fn main() -> Result<(), alltradingapi::Error> {
    let ata = Client::new()?;

    // 1. Chart screenshot -> PNG bytes.
    let png = ata.screenshot(
        "EURUSD_otc",
        ScreenshotOptions {
            timeframe: Some("1m".into()),
            ..Default::default()
        },
    )?;
    fs::write("chart.png", &png).expect("write chart.png");
    println!("saved chart.png ({} bytes)", png.len());

    // 2. Trade-result check.
    let outcome = ata.result(
        "EURUSD_otc",
        ResultOptions {
            mtg: Some(1),
            ..ResultOptions::new("20:00", "call")
        },
    )?;
    println!("result: {:?} (won = {})", outcome.result(), outcome.won());

    // 3. Fan-out scan across several assets; failures stay per-asset.
    let results = ata.scan(
        &["EURUSD_otc", "GBPUSD_otc", "BRLUSD_otc"],
        ScanOptions {
            concurrency: Some(3),
            ..Default::default()
        },
    );
    for (symbol, value) in &results {
        match value {
            Ok(candles) => println!("{symbol}: {} candles", candles.len()),
            Err(err) => println!("{symbol}: failed ({})", err.code()),
        }
    }

    Ok(())
}
