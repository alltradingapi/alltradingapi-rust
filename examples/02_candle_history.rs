//! Candle history rendered as a tiny ASCII sparkline.
//!
//! Run with:  ATA_API_KEY=ap_yourkey cargo run --example candle_history

#![allow(clippy::result_large_err)]

use alltradingapi::{CandleOptions, Client};

fn sparkline(values: &[f64]) -> String {
    if values.is_empty() {
        return String::new();
    }
    let bars = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let min = values.iter().cloned().fold(f64::INFINITY, f64::min);
    let max = values.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let span = (max - min).max(f64::EPSILON);
    values
        .iter()
        .map(|v| {
            let idx = (((v - min) / span) * (bars.len() - 1) as f64).round() as usize;
            bars[idx.min(bars.len() - 1)]
        })
        .collect()
}

fn main() -> Result<(), alltradingapi::Error> {
    let ata = Client::new()?;

    let candles = ata.history(
        "EURUSD_otc",
        CandleOptions {
            hours: Some(4),
            timeframe: Some("5m".into()),
            ..Default::default()
        },
    )?;

    let closes: Vec<f64> = candles.iter().map(|c| c.close()).collect();
    println!("{} bars", closes.len());
    println!("{}", sparkline(&closes));
    if let (Some(first), Some(last)) = (candles.first(), candles.last()) {
        println!("open {} -> close {}", first.open(), last.close());
    }

    Ok(())
}
