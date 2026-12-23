//! Broker routes and the [`Broker`] access object.
//!
//! The same calls work for three brokers. Quotex lives directly on the client
//! (`ata.candles(..)`); Pocket Option and Binolla are reached through
//! `ata.pocket()` and `ata.binolla()`. Every broker has its own product keys
//! (`pocket-quotes`, `binolla-saved`, ...).

use std::collections::HashMap;

use crate::client::{
    AnalysisOptions, Client, ResultOptions, SavedOptions, ScanOptions, ScreenshotOptions,
};
use crate::errors::Error;
use crate::models::{Analysis, Asset, Candle, SavedCandles, TimeframeInfo, TradeResult};
use crate::params::ParamValue;

/// The brokers the API covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BrokerName {
    Quotex,
    Pocket,
    Binolla,
}

impl BrokerName {
    pub const ALL: [BrokerName; 3] = [BrokerName::Quotex, BrokerName::Pocket, BrokerName::Binolla];

    /// Name used in product ids, e.g. `pocket` in `pocket-quotes`.
    pub fn as_str(self) -> &'static str {
        match self {
            BrokerName::Quotex => "quotex",
            BrokerName::Pocket => "pocket",
            BrokerName::Binolla => "binolla",
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            BrokerName::Quotex => "qx",
            BrokerName::Pocket => "po",
            BrokerName::Binolla => "bi",
        }
    }
}

/// `(route, product)` of `call` without the broker prefix.
fn entry(broker: BrokerName, call: &str) -> Option<(&'static str, &'static str)> {
    let quotex = broker == BrokerName::Quotex;
    Some(match call {
        "assets" => ("assets", "assets"),
        "candles" => ("candles", "quotes"),
        "history" => ("history", "realtime"),
        "saved" => ("saved", "saved"),
        "timeframes" => ("timeframes", "timeframes"),
        "screenshot" => ("ss_pro_v2", "screenshots"),
        "result" => ("result", "results"),
        "analyzer_v4" => ("analyzer_v4", "analyzer-v4"),
        "market_trend" => ("market_trend", "market-trend"),
        "signal" if quotex => ("signal", "signals"),
        "future" if quotex => ("future", "future"),
        "check" if quotex => ("check", "check"),
        "analyzer_v3" if quotex => ("analyzer", "analyzer"),
        "analyzer_v5" if quotex => ("analyzer_v5", "analyzer-v5"),
        "analyzer_v6" if quotex => ("analyzer_v6", "analyzer-v6"),
        _ => return None,
    })
}

/// The public route of `call`, e.g. `/po_candles`.
pub(crate) fn route(broker: BrokerName, call: &str) -> Option<String> {
    entry(broker, call).map(|(route, _)| format!("/{}_{route}", broker.prefix()))
}

/// Product ids whose key works for `call`, best match first.
pub(crate) fn products(broker: BrokerName, call: &str) -> Vec<String> {
    let mut found = Vec::new();
    if let Some((_, product)) = entry(broker, call) {
        found.push(format!("{}-{product}", broker.as_str()));
        if call == "timeframes" {
            // The timeframe list is included with the saved-candles key.
            found.push(format!("{}-saved", broker.as_str()));
        }
    }
    found
}

/// Options for [`Broker::candles`] and [`Broker::history`].
#[derive(Clone, Debug, Default)]
pub struct BrokerCandleOptions {
    pub hours: Option<i64>,
    pub timeframe: Option<String>,
    pub timezone: Option<String>,
    pub api_key: Option<String>,
}

/// Options for [`Broker::assets`].
#[derive(Clone, Debug, Default)]
pub struct BrokerAssetsOptions {
    pub only_open: bool,
    pub refresh: bool,
    pub api_key: Option<String>,
}

/// Options for [`Broker::scan`].
pub type BrokerScanOptions = ScanOptions<BrokerCandleOptions>;

/// The API calls of one broker, sharing the client's keys and connections.
///
/// Built by [`Client::pocket`] and [`Client::binolla`].
#[derive(Clone, Copy)]
pub struct Broker<'a> {
    client: &'a Client,
    name: BrokerName,
}

impl<'a> Broker<'a> {
    pub(crate) fn new(client: &'a Client, name: BrokerName) -> Self {
        Broker { client, name }
    }

    pub fn name(&self) -> BrokerName {
        self.name
    }

    /// List every asset of this broker with open state and payout.
    pub fn assets(&self, options: BrokerAssetsOptions) -> Result<Vec<Asset>, Error> {
        self.client.get_assets(
            self.name,
            &[],
            options.only_open,
            options.refresh,
            options.api_key.as_deref(),
        )
    }

    /// Fetch recent candles for `asset`.
    pub fn candles(&self, asset: &str, options: BrokerCandleOptions) -> Result<Vec<Candle>, Error> {
        self.get_candles("candles", asset, options)
    }

    /// Fetch candle history for `asset` (same parameters as candles).
    pub fn history(&self, asset: &str, options: BrokerCandleOptions) -> Result<Vec<Candle>, Error> {
        self.get_candles("history", asset, options)
    }

    fn get_candles(
        &self,
        call: &str,
        asset: &str,
        options: BrokerCandleOptions,
    ) -> Result<Vec<Candle>, Error> {
        self.client.get_candles(
            self.name,
            call,
            &[
                ("asset", ParamValue::from(asset)),
                ("hours", options.hours.into()),
                ("timeframe", options.timeframe.into()),
                ("timezone", options.timezone.into()),
            ],
            options.api_key.as_deref(),
            None,
        )
    }

    /// Fetch saved candles from the archive.
    pub fn saved(&self, asset: &str, options: SavedOptions) -> Result<SavedCandles, Error> {
        self.client.get_saved(self.name, asset, options)
    }

    /// List the timeframes the saved-candles API can build.
    pub fn timeframes(&self, api_key: Option<&str>) -> Result<Vec<TimeframeInfo>, Error> {
        self.client.get_timeframes(self.name, api_key)
    }

    /// Download a chart image (PNG bytes).
    pub fn screenshot(&self, asset: &str, options: ScreenshotOptions) -> Result<Vec<u8>, Error> {
        self.client.get_screenshot(self.name, asset, options)
    }

    /// Check a past trade entry; `date` looks up an older day.
    pub fn result(&self, asset: &str, options: ResultOptions) -> Result<TradeResult, Error> {
        self.client.get_result(self.name, asset, options)
    }

    /// Multi-timeframe market read (v4).
    pub fn analyzer(&self, asset: &str, options: AnalysisOptions) -> Result<Analysis, Error> {
        self.client
            .get_analysis(self.name, "analyzer_v4", asset, options)
    }

    /// Trend, support/resistance zones, movement and a safety read.
    pub fn market_trend(&self, asset: &str, options: AnalysisOptions) -> Result<Analysis, Error> {
        self.client
            .get_analysis(self.name, "market_trend", asset, options)
    }

    /// Candles for many assets at once; failures stay per asset.
    pub fn scan(
        &self,
        symbols: &[&str],
        options: BrokerScanOptions,
    ) -> HashMap<String, Result<Vec<Candle>, Error>> {
        self.client.fan_out(symbols, options.concurrency, |symbol| {
            self.candles(symbol, options.candles.clone())
        })
    }
}
