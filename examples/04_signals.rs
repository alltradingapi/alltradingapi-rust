//! Signals and market analysis for Quotex, Pocket Option and Binolla.
//!
//! Run with:  ATA_API_KEY=ap_yourkey cargo run --example signals

#![allow(clippy::result_large_err)]

use alltradingapi::{Analysis, AnalysisOptions, Client, Error, SignalOptions};

const ASSET: &str = "EURUSD_otc";

fn show(name: &str, read: Result<Analysis, Error>) {
    match read {
        Ok(read) if read.success() => println!(
            "{name}: {} ({}%) {}",
            read.direction(),
            read.confidence(),
            read.reason()
        ),
        Ok(read) => println!("{name}: no read - {}", read.message()),
        Err(err) if err.is_maintenance() => {
            println!("{name}: maintenance, try again in {:?} s", err.retry_after)
        }
        Err(err) => println!("{name}: {err}"),
    }
}

fn main() -> Result<(), Error> {
    let ata = Client::new()?;
    let options = AnalysisOptions::default;
    show("Quotex signal", ata.signal(ASSET, SignalOptions::default()));
    show(
        "Pocket Option analyzer",
        ata.pocket().analyzer(ASSET, options()),
    );
    show("Binolla analyzer", ata.binolla().analyzer(ASSET, options()));
    Ok(())
}
