//! The [`Client`] — typed access to every API of the service.
//!
//! Quotex calls live on the client itself:
//!
//! - [`Client::assets`]     -> `/qx_assets`     (asset data)
//! - [`Client::candles`]    -> `/qx_candles`    (current candles)
//! - [`Client::history`]    -> `/qx_history`    (candle history)
//! - [`Client::saved`]      -> `/qx_saved`      (saved candles)
//! - [`Client::screenshot`] -> `/qx_ss_pro_v2`  (chart image, PNG bytes)
//! - [`Client::result`]     -> `/qx_result`     (trade result check)
//! - [`Client::timeframes`] -> `/qx_timeframes` (timeframes of the saved candles)
//! - [`Client::signal`]     -> `/qx_signal`     (next-candle direction)
//! - [`Client::future`]     -> `/qx_future`     (upcoming entries for a time window)
//! - [`Client::check`]      -> `/qx_check`      (find the asset in a chart image)
//! - [`Client::analyzer`]   -> `/qx_analyzer_v4` (market read; also v3, v5 and v6)
//! - [`Client::market_trend`] -> `/qx_market_trend` (trend, support/resistance, safety)
//!
//! [`Client::pocket`] (Pocket Option, `/po_*`) and [`Client::binolla`]
//! (Binolla, `/bi_*`) offer the calls those brokers have.
//!
//! Key resolution order (first hit wins):
//!
//! 1. explicit per-call `api_key`
//! 2. `keys[product]` (product id such as `"quotex-quotes"`)
//! 3. `keys["default"]`
//! 4. constructor `api_key`
//! 5. environment `ATA_API_KEY`
//! 6. environment `ATA_KEY_<PRODUCT_UPPER_SNAKE>` (e.g. `ATA_KEY_QUOTEX_QUOTES`)

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use serde_json::Value;

use crate::brokers::{products, route, Broker, BrokerName};
use crate::cache::TtlCache;
use crate::config::{self, AuthMode};
use crate::errors::{Error, ErrorContext, ErrorKind};
use crate::models::{
    Analysis, Asset, Candle, FutureSignals, ImageCheck, SavedCandles, TimeframeInfo, TradeResult,
};
use crate::params::{validate_params_for, ParamValue};
use crate::transport::{Response, Transport, TransportOptions};
use crate::update::UpdatePolicy;
use crate::utils::redact_url;

const CONSTRUCTOR_KEY: &str = "__constructor__";

// ---------------------------------------------------------------------------
// Per-call option structs
// ---------------------------------------------------------------------------

/// Options for [`Client::assets`].
#[derive(Clone, Debug, Default)]
pub struct AssetsOptions {
    pub only_open: bool,
    pub refresh: bool,
    pub account: Option<i64>,
    pub api_key: Option<String>,
}

/// Options shared by [`Client::candles`] and [`Client::history`].
#[derive(Clone, Debug, Default)]
pub struct CandleOptions {
    pub hours: Option<i64>,
    pub timeframe: Option<String>,
    pub timezone: Option<String>,
    pub offset: Option<i64>,
    pub timestamp: Option<i64>,
    pub period: Option<i64>,
    pub account: Option<i64>,
    /// Server-side hint at feed latency; the SDK pads transport timeout by 5 s.
    pub timeout: Option<i64>,
    pub verbose_logging: Option<bool>,
    pub api_key: Option<String>,
}

/// Options for [`Client::saved`].
#[derive(Clone, Debug, Default)]
pub struct SavedOptions {
    pub timeframe: Option<String>,
    pub count: Option<i64>,
    pub timezone: Option<String>,
    pub raw: Option<bool>,
    pub nocache: Option<bool>,
    pub api_key: Option<String>,
}

/// Options for [`Client::screenshot`].
#[derive(Clone, Debug, Default)]
pub struct ScreenshotOptions {
    pub timeframe: Option<String>,
    pub timezone: Option<String>,
    pub time: Option<String>,
    pub result: Option<String>,
    pub names: Option<String>,
    /// Chart theme, `"1"` to `"6"`.
    pub theme: Option<String>,
    /// `false` hides the EMA line.
    pub ema: Option<bool>,
    pub ema_period: Option<i64>,
    /// `false` hides the trend channel, `"mid"` keeps its centre line.
    pub channel: Option<ParamValue>,
    /// `"all"` draws every support/resistance level, `"old"` the older ones.
    pub snr: Option<String>,
    /// `true` draws the best chart pattern, `"all"` every one.
    pub patterns: Option<ParamValue>,
    /// Only this pattern, e.g. `DOUBLE_TOP`.
    pub pattern: Option<String>,
    /// `false` hides the pattern's target line.
    pub ptarget: Option<bool>,
    pub zigzag: Option<bool>,
    pub zz_depth: Option<i64>,
    pub zz_deviation: Option<f64>,
    pub zz_backstep: Option<i64>,
    pub zzf: Option<f64>,
    pub api_key: Option<String>,
}

/// Options for [`Client::result`] (`time` and `direction` are required).
#[derive(Clone, Debug, Default)]
pub struct ResultOptions {
    pub time: String,
    pub direction: String,
    /// `YYYY-MM-DD`; looks up an older day in the saved candles.
    pub date: Option<String>,
    pub timeframe: Option<String>,
    pub timezone: Option<String>,
    pub mtg: Option<i64>,
    pub api_key: Option<String>,
}

impl ResultOptions {
    pub fn new(time: impl Into<String>, direction: impl Into<String>) -> Self {
        ResultOptions {
            time: time.into(),
            direction: direction.into(),
            ..Default::default()
        }
    }
}

/// Options for [`Client::signal`].
#[derive(Clone, Debug, Default)]
pub struct SignalOptions {
    pub timeframe: Option<String>,
    pub timezone: Option<String>,
    pub api_key: Option<String>,
}

/// Which analyzer to ask. Each version has its own key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnalyzerVersion {
    /// Takes only `timeframe` and `timezone`.
    V3,
    #[default]
    V4,
    V5,
    /// Covers a limited set of assets and names them in its error.
    V6,
}

/// Options for [`Client::analyzer`] and [`Client::market_trend`].
#[derive(Clone, Debug, Default)]
pub struct AnalysisOptions {
    pub timeframe: Option<String>,
    pub timezone: Option<String>,
    /// Timeframes to combine, e.g. `"1m,5m,15m"`.
    pub timeframes: Option<String>,
    /// `auto`, `otc` or `real`.
    pub market_type: Option<String>,
    pub hours: Option<i64>,
    /// Candles to read: 50..=2000, or 60..=1500 for market trend.
    pub count: Option<i64>,
    /// `false` skips the backtest.
    pub backtest: Option<bool>,
    pub backtest_bars: Option<i64>,
    pub all_strategies: Option<bool>,
    /// `false` analyses the asset even while it is closed.
    pub check_open: Option<bool>,
    pub api_key: Option<String>,
}

/// Options for [`Client::future`] (`start_time` and `end_time` are required).
#[derive(Clone, Debug, Default)]
pub struct FutureOptions {
    /// Start of the window, 24-hour `HH:MM`.
    pub start_time: String,
    /// End of the window, 24-hour `HH:MM`.
    pub end_time: String,
    /// Up to 20 symbols; empty uses the server's default.
    pub assets: Vec<String>,
    pub timezone: Option<String>,
    pub timeframe: Option<String>,
    /// Days of history to learn from (default 3).
    pub days: Option<i64>,
    /// `blackout`, `flow` or `normal`.
    pub mode: Option<String>,
    /// Lowest hit rate to accept (default 50).
    pub min_percentage: Option<f64>,
    pub filter: Option<i64>,
    pub separate: Option<i64>,
    /// `today`, `preday` or `preday2`.
    pub data_type: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub adb_percentage: Option<f64>,
    /// Backtest over `start_date`..`end_date` (`normal` mode only).
    pub advance_backtest: Option<bool>,
    /// Needs `adb_percentage`.
    pub remove_duplicate: Option<bool>,
    pub api_key: Option<String>,
}

impl FutureOptions {
    pub fn new(start_time: impl Into<String>, end_time: impl Into<String>) -> Self {
        FutureOptions {
            start_time: start_time.into(),
            end_time: end_time.into(),
            ..Default::default()
        }
    }
}

/// Options for [`Client::scan`].
#[derive(Clone, Debug, Default)]
pub struct ScanOptions<T = CandleOptions> {
    pub concurrency: Option<usize>,
    pub candles: T,
}

/// Per-request settings of [`Client::call`].
#[derive(Default)]
struct CallOptions<'a> {
    api_key: Option<&'a str>,
    /// Always applies.
    timeout: Option<f64>,
    /// Applies only when the client has no timeout of its own.
    slow: Option<f64>,
    body: Option<&'a [u8]>,
}

// ---------------------------------------------------------------------------
// Client builder
// ---------------------------------------------------------------------------

/// Fluent builder for [`Client`].
#[derive(Clone, Debug, Default)]
pub struct ClientBuilder {
    api_key: Option<String>,
    keys: HashMap<String, String>,
    base_url: Option<String>,
    read_timeout: Option<f64>,
    connect_timeout: Option<f64>,
    max_retries: Option<u32>,
    backoff_factor: Option<f64>,
    retry_statuses: Option<Vec<u16>>,
    user_agent: Option<String>,
    auth_mode: Option<AuthMode>,
    cache_ttl: Option<f64>,
    update_policy: Option<UpdatePolicy>,
    max_concurrency: Option<usize>,
}

impl ClientBuilder {
    pub fn api_key(mut self, key: impl Into<String>) -> Self {
        self.api_key = Some(key.into());
        self
    }
    /// Register a product-specific or `"default"` key.
    pub fn key(mut self, product: impl Into<String>, key: impl Into<String>) -> Self {
        let key = key.into();
        if !key.is_empty() {
            self.keys.insert(product.into(), key);
        }
        self
    }
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = Some(url.into());
        self
    }
    /// Read timeout in seconds (default 30, longer for calls known to be slow).
    pub fn timeout(mut self, seconds: f64) -> Self {
        self.read_timeout = Some(seconds);
        self
    }
    /// Connect timeout in seconds.
    pub fn connect_timeout(mut self, seconds: f64) -> Self {
        self.connect_timeout = Some(seconds);
        self
    }
    pub fn max_retries(mut self, retries: u32) -> Self {
        self.max_retries = Some(retries);
        self
    }
    pub fn backoff_factor(mut self, factor: f64) -> Self {
        self.backoff_factor = Some(factor);
        self
    }
    pub fn retry_statuses(mut self, statuses: Vec<u16>) -> Self {
        self.retry_statuses = Some(statuses);
        self
    }
    /// Send this User-Agent instead of a random real-browser one per request.
    pub fn user_agent(mut self, ua: impl Into<String>) -> Self {
        self.user_agent = Some(ua.into());
        self
    }
    pub fn auth_mode(mut self, mode: AuthMode) -> Self {
        self.auth_mode = Some(mode);
        self
    }
    pub fn cache_ttl(mut self, seconds: f64) -> Self {
        self.cache_ttl = Some(seconds);
        self
    }
    pub fn update_policy(mut self, policy: UpdatePolicy) -> Self {
        self.update_policy = Some(policy);
        self
    }
    pub fn max_concurrency(mut self, concurrency: usize) -> Self {
        self.max_concurrency = Some(concurrency);
        self
    }

    /// Construct the [`Client`].
    pub fn build(self) -> Result<Client, Error> {
        let auth_mode = self.auth_mode.unwrap_or(config::DEFAULT_AUTH_MODE);

        let mut keys = HashMap::new();
        for (product, key) in self.keys {
            if !key.is_empty() {
                keys.insert(product, key);
            }
        }
        if let Some(api_key) = self.api_key {
            if !api_key.is_empty() {
                keys.insert(CONSTRUCTOR_KEY.to_string(), api_key);
            }
        }

        let cache_ttl = self.cache_ttl.unwrap_or(config::DEFAULT_CACHE_TTL);
        let transport = Transport::new(TransportOptions {
            base_url: self
                .base_url
                .unwrap_or_else(|| config::BASE_URL.to_string()),
            connect_timeout: self
                .connect_timeout
                .unwrap_or(config::DEFAULT_CONNECT_TIMEOUT),
            max_retries: self.max_retries.unwrap_or(config::DEFAULT_MAX_RETRIES),
            backoff_factor: self
                .backoff_factor
                .unwrap_or(config::DEFAULT_BACKOFF_FACTOR),
            retry_statuses: self
                .retry_statuses
                .unwrap_or_else(|| config::DEFAULT_RETRY_STATUSES.to_vec()),
            user_agent: self.user_agent,
        })?;

        Ok(Client {
            keys,
            auth_mode,
            read_timeout: self.read_timeout,
            cache: Mutex::new(TtlCache::new(cache_ttl)),
            max_concurrency: self
                .max_concurrency
                .unwrap_or(config::DEFAULT_MAX_CONCURRENCY)
                .max(1),
            transport,
        })
    }
}

// ---------------------------------------------------------------------------
// Client
// ---------------------------------------------------------------------------

/// Typed access to the All Trading API.
pub struct Client {
    keys: HashMap<String, String>,
    auth_mode: AuthMode,
    read_timeout: Option<f64>,
    cache: Mutex<TtlCache>,
    max_concurrency: usize,
    transport: Transport,
}

impl Client {
    /// Build a client from environment configuration (`ATA_*` variables).
    pub fn new() -> Result<Client, Error> {
        ClientBuilder::default().build()
    }

    /// Start a [`ClientBuilder`].
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// Installed SDK version string.
    pub fn version(&self) -> &'static str {
        config::VERSION
    }

    /// Drop all client-side cached responses.
    pub fn clear_cache(&self) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.clear();
        }
    }

    /// Pocket Option (`/po_*`).
    pub fn pocket(&self) -> Broker<'_> {
        Broker::new(self, BrokerName::Pocket)
    }

    /// Binolla (`/bi_*`).
    pub fn binolla(&self) -> Broker<'_> {
        Broker::new(self, BrokerName::Binolla)
    }

    // ------------------------------------------------------------------
    // Key resolution
    // ------------------------------------------------------------------
    fn resolve_key(
        &self,
        broker: BrokerName,
        call: &str,
        api_key: Option<&str>,
    ) -> Result<String, Error> {
        if let Some(key) = api_key.filter(|k| !k.is_empty()) {
            return Ok(key.to_string());
        }
        let wanted = products(broker, call);
        let names = wanted.iter().map(String::as_str);
        for name in names.chain(["default", CONSTRUCTOR_KEY]) {
            if let Some(key) = self.keys.get(name) {
                return Ok(key.clone());
            }
        }
        let env_names: Vec<String> = wanted
            .iter()
            .map(|p| {
                let upper = p.to_ascii_uppercase().replace('-', "_");
                format!("{}{upper}", config::ENV_KEY_PREFIX)
            })
            .collect();
        for name in std::iter::once(config::ENV_API_KEY).chain(env_names.iter().map(String::as_str))
        {
            if let Some(key) = std::env::var(name).ok().filter(|k| !k.is_empty()) {
                return Ok(key);
            }
        }
        Err(Error::authentication(format!(
            "No API key available for '{call}'. Pass api_key=..., build the client with \
             .key(\"{}\", \"ap_...\"), or set the environment variable ATA_API_KEY \
             (or {}). Each product needs its own key from https://alltradingapi.com.",
            wanted.first().map(String::as_str).unwrap_or("default"),
            env_names
                .first()
                .map(String::as_str)
                .unwrap_or("ATA_KEY_<PRODUCT>")
        )))
    }

    /// Validate `params`, resolve the key and send one request.
    fn call(
        &self,
        broker: BrokerName,
        call: &str,
        params: &[(&str, ParamValue)],
        options: CallOptions<'_>,
    ) -> Result<Response, Error> {
        let mut query = validate_params_for(broker, call, params)?;
        let path = route(broker, call)
            .ok_or_else(|| Error::configuration(format!("Unknown endpoint '{call}'.")))?;
        let key = self.resolve_key(broker, call, options.api_key)?;
        let mut headers: Vec<(String, String)> = Vec::new();
        match self.auth_mode {
            AuthMode::Bearer => {
                headers.push(("Authorization".to_string(), format!("Bearer {key}")))
            }
            AuthMode::Query => query.push(("key".to_string(), key)),
        }
        let method = if options.body.is_some() {
            "POST"
        } else {
            "GET"
        };
        let timeout = options.timeout.or(self.read_timeout).or(options.slow);
        self.transport
            .send(method, &path, &query, &headers, options.body, timeout)
    }

    // ------------------------------------------------------------------
    // Asset data
    // ------------------------------------------------------------------
    /// List every tradable asset with open/closed state and payouts.
    pub fn assets(&self, options: AssetsOptions) -> Result<Vec<Asset>, Error> {
        self.get_assets(
            BrokerName::Quotex,
            &[("account", options.account.into())],
            options.only_open,
            options.refresh,
            options.api_key.as_deref(),
        )
    }

    pub(crate) fn get_assets(
        &self,
        broker: BrokerName,
        params: &[(&str, ParamValue)],
        only_open: bool,
        refresh: bool,
        api_key: Option<&str>,
    ) -> Result<Vec<Asset>, Error> {
        let cache_key = format!("{}\u{0}assets\u{0}{params:?}", broker.as_str());
        let cached = if refresh {
            None
        } else {
            self.cache.lock().ok().and_then(|mut c| c.get(&cache_key))
        };
        let payload: Value = match cached {
            Some(hit) => hit,
            None => {
                let options = CallOptions {
                    api_key,
                    ..Default::default()
                };
                let fresh = self.call(broker, "assets", params, options)?.json()?;
                if let Ok(mut cache) = self.cache.lock() {
                    cache.put(cache_key, fresh.clone());
                }
                fresh
            }
        };
        let mut assets = Asset::from_rows(&payload);
        if only_open {
            assets.retain(|a| a.is_open());
        }
        Ok(assets)
    }

    // ------------------------------------------------------------------
    // Candles
    // ------------------------------------------------------------------
    /// Fetch recent candles for `asset` (default ~2h of 1m bars).
    pub fn candles(&self, asset: &str, options: CandleOptions) -> Result<Vec<Candle>, Error> {
        self.candles_call("candles", asset, options)
    }

    /// Fetch candle history for `asset` (same parameters as candles).
    pub fn history(&self, asset: &str, options: CandleOptions) -> Result<Vec<Candle>, Error> {
        self.candles_call("history", asset, options)
    }

    fn candles_call(
        &self,
        call: &str,
        asset: &str,
        options: CandleOptions,
    ) -> Result<Vec<Candle>, Error> {
        self.get_candles(
            BrokerName::Quotex,
            call,
            &[
                ("asset", asset.into()),
                ("account", options.account.into()),
                ("hours", options.hours.into()),
                ("timeframe", options.timeframe.into()),
                ("timezone", options.timezone.into()),
                ("offset", options.offset.into()),
                ("timestamp", options.timestamp.into()),
                ("timeout", options.timeout.into()),
                ("verbose_logging", options.verbose_logging.into()),
                ("period", options.period.into()),
            ],
            options.api_key.as_deref(),
            effective_timeout(options.timeout),
        )
    }

    pub(crate) fn get_candles(
        &self,
        broker: BrokerName,
        call: &str,
        params: &[(&str, ParamValue)],
        api_key: Option<&str>,
        timeout: Option<f64>,
    ) -> Result<Vec<Candle>, Error> {
        let options = CallOptions {
            api_key,
            timeout,
            ..Default::default()
        };
        let rows = self.call(broker, call, params, options)?.json()?;
        Ok(Candle::from_rows(&rows))
    }

    // ------------------------------------------------------------------
    // Saved candles
    // ------------------------------------------------------------------
    /// Fetch server-side saved candles (scanned from the 5s archive).
    pub fn saved(&self, asset: &str, options: SavedOptions) -> Result<SavedCandles, Error> {
        self.get_saved(BrokerName::Quotex, asset, options)
    }

    pub(crate) fn get_saved(
        &self,
        broker: BrokerName,
        asset: &str,
        options: SavedOptions,
    ) -> Result<SavedCandles, Error> {
        let response = self.call(
            broker,
            "saved",
            &[
                ("asset", asset.into()),
                ("timeframe", options.timeframe.into()),
                ("timezone", options.timezone.into()),
                ("count", options.count.into()),
                ("raw", options.raw.into()),
                ("nocache", options.nocache.into()),
            ],
            CallOptions {
                api_key: options.api_key.as_deref(),
                ..Default::default()
            },
        )?;
        Ok(SavedCandles::from_payload(response.json()?))
    }

    /// List the timeframes the saved-candles API can build.
    pub fn timeframes(&self, api_key: Option<&str>) -> Result<Vec<TimeframeInfo>, Error> {
        self.get_timeframes(BrokerName::Quotex, api_key)
    }

    pub(crate) fn get_timeframes(
        &self,
        broker: BrokerName,
        api_key: Option<&str>,
    ) -> Result<Vec<TimeframeInfo>, Error> {
        let options = CallOptions {
            api_key,
            ..Default::default()
        };
        let payload = self.call(broker, "timeframes", &[], options)?.json()?;
        Ok(TimeframeInfo::from_payload(&payload))
    }

    // ------------------------------------------------------------------
    // Chart screenshots
    // ------------------------------------------------------------------
    /// Download a chart screenshot (PNG bytes) for `asset`.
    pub fn screenshot(&self, asset: &str, options: ScreenshotOptions) -> Result<Vec<u8>, Error> {
        self.get_screenshot(BrokerName::Quotex, asset, options)
    }

    pub(crate) fn get_screenshot(
        &self,
        broker: BrokerName,
        asset: &str,
        options: ScreenshotOptions,
    ) -> Result<Vec<u8>, Error> {
        let response = self.call(
            broker,
            "screenshot",
            &[
                ("asset", asset.into()),
                ("timeframe", options.timeframe.into()),
                ("timezone", options.timezone.into()),
                ("time", options.time.into()),
                ("result", options.result.into()),
                ("names", options.names.into()),
                ("theme", options.theme.into()),
                ("ema", options.ema.into()),
                ("ema_period", options.ema_period.into()),
                ("channel", options.channel.into()),
                ("snr", options.snr.into()),
                ("patterns", options.patterns.into()),
                ("pattern", options.pattern.into()),
                ("ptarget", options.ptarget.into()),
                ("zigzag", options.zigzag.into()),
                ("zz_depth", options.zz_depth.into()),
                ("zz_deviation", options.zz_deviation.into()),
                ("zz_backstep", options.zz_backstep.into()),
                ("zzf", options.zzf.into()),
            ],
            CallOptions {
                api_key: options.api_key.as_deref(),
                ..Default::default()
            },
        )?;
        if !response.content_type().starts_with("image/") {
            let url = redact_url(Some(&response.url)).unwrap_or_else(|| response.url.clone());
            return Err(Error::new(
                ErrorKind::All,
                format!(
                    "Expected an image from {} but got Content-Type '{}' (status {}). \
                     The server may have returned an error; check the asset/time parameter values.",
                    route(broker, "screenshot").unwrap_or_default(),
                    response.content_type(),
                    response.status
                ),
            )
            .with_context(ErrorContext {
                status: Some(response.status),
                url: Some(url),
                ..Default::default()
            }));
        }
        Ok(response.content().to_vec())
    }

    // ------------------------------------------------------------------
    // Trade result
    // ------------------------------------------------------------------
    /// Check a past trade entry (call/put at HH:MM) and its outcome(s).
    pub fn result(&self, asset: &str, options: ResultOptions) -> Result<TradeResult, Error> {
        self.get_result(BrokerName::Quotex, asset, options)
    }

    pub(crate) fn get_result(
        &self,
        broker: BrokerName,
        asset: &str,
        options: ResultOptions,
    ) -> Result<TradeResult, Error> {
        let response = self.call(
            broker,
            "result",
            &[
                ("asset", asset.into()),
                ("date", options.date.into()),
                ("time", options.time.into()),
                ("direction", options.direction.into()),
                ("timeframe", options.timeframe.into()),
                ("timezone", options.timezone.into()),
                ("mtg", options.mtg.into()),
            ],
            CallOptions {
                api_key: options.api_key.as_deref(),
                ..Default::default()
            },
        )?;
        Ok(TradeResult::new(response.json()?))
    }

    // ------------------------------------------------------------------
    // Signals and analysis
    // ------------------------------------------------------------------
    /// Next-candle direction for `asset`.
    pub fn signal(&self, asset: &str, options: SignalOptions) -> Result<Analysis, Error> {
        let options = AnalysisOptions {
            timeframe: options.timeframe,
            timezone: options.timezone,
            api_key: options.api_key,
            ..Default::default()
        };
        self.get_analysis(BrokerName::Quotex, "signal", asset, options)
    }

    /// Market read for `asset`: direction, confidence and the full analysis.
    pub fn analyzer(
        &self,
        asset: &str,
        version: AnalyzerVersion,
        options: AnalysisOptions,
    ) -> Result<Analysis, Error> {
        let call = match version {
            AnalyzerVersion::V3 => "analyzer_v3",
            AnalyzerVersion::V4 => "analyzer_v4",
            AnalyzerVersion::V5 => "analyzer_v5",
            AnalyzerVersion::V6 => "analyzer_v6",
        };
        self.get_analysis(BrokerName::Quotex, call, asset, options)
    }

    /// Trend, support/resistance zones, movement and a safety read.
    pub fn market_trend(&self, asset: &str, options: AnalysisOptions) -> Result<Analysis, Error> {
        self.get_analysis(BrokerName::Quotex, "market_trend", asset, options)
    }

    pub(crate) fn get_analysis(
        &self,
        broker: BrokerName,
        call: &str,
        asset: &str,
        options: AnalysisOptions,
    ) -> Result<Analysis, Error> {
        let response = self.call(
            broker,
            call,
            &[
                ("asset", asset.into()),
                ("timeframe", options.timeframe.into()),
                ("timezone", options.timezone.into()),
                ("timeframes", options.timeframes.into()),
                ("market_type", options.market_type.into()),
                ("hours", options.hours.into()),
                ("count", options.count.into()),
                ("backtest", options.backtest.into()),
                ("backtest_bars", options.backtest_bars.into()),
                ("all_strategies", options.all_strategies.into()),
                ("check_open", options.check_open.into()),
            ],
            CallOptions {
                api_key: options.api_key.as_deref(),
                slow: Some(config::ANALYSIS_TIMEOUT),
                ..Default::default()
            },
        )?;
        Ok(Analysis::new(response.json()?))
    }

    /// Upcoming entries between two times of the day.
    pub fn future(&self, options: FutureOptions) -> Result<FutureSignals, Error> {
        let assets = (!options.assets.is_empty()).then(|| options.assets.join(","));
        let response = self.call(
            BrokerName::Quotex,
            "future",
            &[
                ("start_time", options.start_time.into()),
                ("end_time", options.end_time.into()),
                ("asset", assets.into()),
                ("timezone", options.timezone.into()),
                ("timeframe", options.timeframe.into()),
                ("days", options.days.into()),
                ("mode", options.mode.into()),
                ("min_percentage", options.min_percentage.into()),
                ("filter", options.filter.into()),
                ("separate", options.separate.into()),
                ("data_type", options.data_type.into()),
                ("start_date", options.start_date.into()),
                ("end_date", options.end_date.into()),
                ("adb_percentage", options.adb_percentage.into()),
                ("advancebacktest", options.advance_backtest.into()),
                ("removeduplicate", options.remove_duplicate.into()),
            ],
            CallOptions {
                api_key: options.api_key.as_deref(),
                slow: Some(config::ANALYSIS_TIMEOUT),
                ..Default::default()
            },
        )?;
        Ok(FutureSignals::from_payload(response.json()?))
    }

    /// Find the asset shown in a chart image (its bytes, 20 MiB at most).
    ///
    /// This can take a minute or more.
    pub fn check(&self, image: &[u8], api_key: Option<&str>) -> Result<ImageCheck, Error> {
        if image.is_empty() {
            return Err(Error::validation("The image is empty."));
        }
        if image.len() > config::MAX_IMAGE_BYTES {
            return Err(Error::validation("The image is larger than 20 MiB."));
        }
        let options = CallOptions {
            api_key,
            slow: Some(config::CHECK_TIMEOUT),
            body: Some(image),
            ..Default::default()
        };
        let response = self.call(BrokerName::Quotex, "check", &[], options)?;
        Ok(ImageCheck::new(response.json()?))
    }

    // ------------------------------------------------------------------
    // Fan-out
    // ------------------------------------------------------------------
    /// Fetch candles for many assets concurrently; per-asset failures never
    /// abort. Returns a map of `symbol -> Result<Vec<Candle>, Error>`.
    pub fn scan(
        &self,
        symbols: &[&str],
        options: ScanOptions,
    ) -> HashMap<String, Result<Vec<Candle>, Error>> {
        self.fan_out(symbols, options.concurrency, |symbol| {
            self.candles(symbol, options.candles.clone())
        })
    }

    pub(crate) fn fan_out<F>(
        &self,
        symbols: &[&str],
        concurrency: Option<usize>,
        fetch: F,
    ) -> HashMap<String, Result<Vec<Candle>, Error>>
    where
        F: Fn(&str) -> Result<Vec<Candle>, Error> + Sync,
    {
        let list: Vec<String> = symbols.iter().map(|s| s.to_string()).collect();
        let limit = concurrency
            .unwrap_or(self.max_concurrency)
            .clamp(1, self.max_concurrency)
            .min(list.len().max(1));
        let results: Mutex<HashMap<String, Result<Vec<Candle>, Error>>> =
            Mutex::new(HashMap::new());
        let index = AtomicUsize::new(0);

        std::thread::scope(|scope| {
            for _ in 0..limit {
                scope.spawn(|| loop {
                    let current = index.fetch_add(1, Ordering::SeqCst);
                    if current >= list.len() {
                        break;
                    }
                    let symbol = &list[current];
                    let outcome = fetch(symbol);
                    if let Ok(mut map) = results.lock() {
                        map.insert(symbol.clone(), outcome);
                    }
                });
            }
        });

        results.into_inner().unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------
/// The server-side `timeout` param hints at feed latency; pad for transport.
fn effective_timeout(param_timeout: Option<i64>) -> Option<f64> {
    param_timeout.map(|t| t as f64 + 5.0)
}
