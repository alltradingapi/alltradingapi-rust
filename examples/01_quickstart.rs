//! Quickstart: list open assets and fetch recent candles.
//!
//! Run with:  ATA_API_KEY=ap_yourkey cargo run --example quickstart

#![allow(clippy::result_large_err)]

use alltradingapi::{AssetsOptions, CandleOptions, Client};

fn main() -> Result<(), alltradingapi::Error> {
    // Uses ATA_API_KEY from the environment (or pass .api_key("ap_...")).
    let ata = Client::new()?;

    let assets = ata.assets(AssetsOptions {
        only_open: true,
        ..Default::default()
    })?;
    println!("open assets: {}", assets.len());

    let candles = ata.candles(
        "EURUSD_otc",
        CandleOptions {
            hours: Some(2),
            timeframe: Some("1m".into()),
            ..Default::default()
        },
    )?;
    if let Some(last) = candles.last() {
        println!("last close: {}", last.close());
    }

    Ok(())
}
