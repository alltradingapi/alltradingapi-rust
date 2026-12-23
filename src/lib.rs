//! # alltradingapi
//!
//! Rust client for the [All Trading API](https://alltradingapi.com) — candles,
//! assets, saved candles, candle history, chart images, trade result checks,
//! signals and market analysis for Quotex, Pocket Option and Binolla. The Rust sibling of
//! [`alltradingapi-js`](https://github.com/alltradingapi/alltradingapi-js) and
//! [`alltradingapi-python`](https://github.com/alltradingapi/alltradingapi-python).
//!
//! - Strict client-side parameter validation (saves a round trip)
//! - Automatic retries on rate limits and server errors, honouring `Retry-After`
//! - Typed models with convenience helpers
//!
//! Independent, unofficial API provider. Not affiliated with, endorsed by, or
//! connected to Quotex, Pocket Option or Binolla. This SDK provides market data only; it cannot place
//! trades and is not financial advice.
//!
//! ## Quick start
//!
//! ```no_run
//! use alltradingapi::{Client, CandleOptions};
//!
//! # fn main() -> Result<(), alltradingapi::Error> {
//! let ata = Client::builder().api_key("ap_...").build()?;
//!
//! let candles = ata.candles("EURUSD_otc", CandleOptions {
//!     hours: Some(2),
//!     timeframe: Some("1m".into()),
//!     ..Default::default()
//! })?;
//! if let Some(last) = candles.last() {
//!     println!("last close: {}", last.close());
//! }
//! # Ok(())
//! # }
//! ```

// The `Error` type deliberately carries rich context (status, payload, redacted
// URL), which makes it larger than the `result_large_err` threshold. That trade
// is intentional across all three sibling SDKs, so we opt out of that one lint.
#![allow(clippy::result_large_err)]

mod brokers;
mod cache;
mod client;
mod config;
mod errors;
mod models;
mod params;
mod transport;
mod update;
mod utils;

// ---------------------------------------------------------------------------
// Public surface
// ---------------------------------------------------------------------------

/// Installed SDK version string.
pub const VERSION: &str = config::VERSION;

pub use brokers::{
    Broker, BrokerAssetsOptions, BrokerCandleOptions, BrokerName, BrokerScanOptions,
};
pub use client::{
    AnalysisOptions, AnalyzerVersion, AssetsOptions, CandleOptions, Client, ClientBuilder,
    FutureOptions, ResultOptions, SavedOptions, ScanOptions, ScreenshotOptions, SignalOptions,
};
pub use config::AuthMode;
pub use errors::{error_from_response, update_hint, Error, ErrorContext, ErrorKind};
pub use models::{
    coerce_outcome, Analysis, ApiObject, Asset, Candle, Direction, FutureSignal, FutureSignals,
    ImageCheck, SavedCandles, TimeframeInfo, TradeOutcome, TradeResult,
};
pub use params::{
    allowed_params, allowed_params_for, validate_params, validate_params_for, ParamValue,
};
pub use transport::{QueryParam, Response, Transport, TransportOptions};
pub use update::{
    compare_versions, is_outdated, parse_version, resolve_policy, upgrade_command, UpdateInfo,
    UpdatePolicy,
};
pub use utils::{is_valid_asset, is_valid_asset_for, is_valid_date, is_valid_time, redact_url};

/// Expose timeframe helpers at the crate root.
pub mod timeframes {
    pub use crate::config::{timeframe_seconds, TIMEFRAME_LABELS};
}
