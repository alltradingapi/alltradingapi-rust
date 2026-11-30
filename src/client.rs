//! The [`Client`] — typed access to the six v1 endpoints.
//!
//! Endpoints covered:
//!
//! - [`Client::assets`]     -> `/qx_assets`     (asset data)
//! - [`Client::candles`]    -> `/qx_candles`    (current candles)
//! - [`Client::history`]    -> `/qx_history`    (candle history)
//! - [`Client::saved`]      -> `/qx_saved`      (saved candles)
//! - [`Client::screenshot`] -> `/qx_ss_pro_v2`  (chart image, PNG bytes)
//! - [`Client::result`]     -> `/qx_result`     (trade result check)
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

use crate::cache::TtlCache;
use crate::config::{self, AuthMode};
use crate::errors::{Error, ErrorContext, ErrorKind};
use crate::models::{Asset, Candle, SavedCandles, TradeResult};
use crate::params::{validate_params, ParamValue};
use crate::transport::{QueryParam, Response, Transport, TransportOptions};
use crate::update::UpdatePolicy;
use crate::utils::redact_url;

const CONSTRUCTOR_KEY: &str = "__constructor__";

fn route(call: &str) -> Option<&'static str> {
    Some(match call {
        "assets" => "/qx_assets",
        "candles" => "/qx_candles",
        "history" => "/qx_history",
        "saved" => "/qx_saved",
        "screenshot" => "/qx_ss_pro_v2",
        "result" => "/qx_result",
        _ => return None,
    })
}

/// Which product id (and therefore which key) each call needs.
fn product(call: &str) -> Option<&'static str> {
    Some(match call {
        "assets" => "quotex-assets",
        "candles" => "quotex-quotes",
        "history" => "quotex-realtime",
        "saved" => "quotex-saved",
        "screenshot" => "quotex-screenshots",
        "result" => "quotex-results",
        _ => return None,
    })
}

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
    pub api_key: Option<String>,
}

/// Options for [`Client::result`] (`time` and `direction` are required).
#[derive(Clone, Debug, Default)]
pub struct ResultOptions {
    pub time: String,
    pub direction: String,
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

/// Options for [`Client::scan`].
#[derive(Clone, Debug, Default)]
pub struct ScanOptions {
    pub concurrency: Option<usize>,
    pub candles: CandleOptions,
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
    /// Read timeout in seconds.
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
            read_timeout: self.read_timeout.unwrap_or(config::DEFAULT_TIMEOUT),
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

/// Typed access to the six v1 endpoints of the All Trading API.
pub struct Client {
    keys: HashMap<String, String>,
    auth_mode: AuthMode,
    read_timeout: f64,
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

    // ------------------------------------------------------------------
    // Key resolution
    // ------------------------------------------------------------------
    fn resolve_key(&self, call: &str, api_key: Option<&str>) -> Result<String, Error> {
        if let Some(key) = api_key {
            if !key.is_empty() {
                return Ok(key.to_string());
            }
        }
        let prod = product(call);
        if let Some(p) = prod {
            if let Some(key) = self.keys.get(p) {
                return Ok(key.clone());
            }
        }
        if let Some(key) = self.keys.get("default") {
            return Ok(key.clone());
        }
        if let Some(key) = self.keys.get(CONSTRUCTOR_KEY) {
            return Ok(key.clone());
        }
        if let Ok(env_default) = std::env::var(config::ENV_API_KEY) {
            if !env_default.is_empty() {
                return Ok(env_default);
            }
        }
        if let Some(p) = prod {
            let env_name = format!(
                "{}{}",
                config::ENV_KEY_PREFIX,
                p.to_ascii_uppercase().replace('-', "_")
            );
            if let Ok(env_product) = std::env::var(&env_name) {
                if !env_product.is_empty() {
                    return Ok(env_product);
                }
            }
        }
        let prod_label = prod.unwrap_or("default");
        Err(Error::authentication(format!(
            "No API key available for '{call}'. Pass api_key=..., build the client with \
             .key(\"{prod_label}\", \"ap_...\"), or set the environment variable ATA_API_KEY \
             (or ATA_KEY_{}). Each product needs its own key from https://alltradingapi.com.",
            prod_label.to_ascii_uppercase().replace('-', "_")
        )))
    }

    fn request(
        &self,
        call: &str,
        params: Vec<QueryParam>,
        api_key: Option<&str>,
        timeout: Option<f64>,
    ) -> Result<Response, Error> {
        let key = self.resolve_key(call, api_key)?;
        let mut headers: Vec<(String, String)> = Vec::new();
        let mut query = params;
        match self.auth_mode {
            AuthMode::Bearer => {
                headers.push(("Authorization".to_string(), format!("Bearer {key}")))
            }
            AuthMode::Query => query.push(("key".to_string(), key)),
        }
        let path = route(call)
            .ok_or_else(|| Error::configuration(format!("Unknown endpoint '{call}'.")))?;
        let effective = timeout.or(Some(self.read_timeout));
        self.transport
            .request("GET", path, &query, &headers, effective)
    }

    // ------------------------------------------------------------------
    // Asset data
    // ------------------------------------------------------------------
    /// List every tradable asset with open/closed state and payouts.
    pub fn assets(&self, options: AssetsOptions) -> Result<Vec<Asset>, Error> {
        let params = validate_params("assets", &[("account", ParamValue::from(options.account))])?;
        let cache_key = format!(
            "assets\u{0}{:?}\u{0}{}\u{0}{:?}",
            params, options.refresh, self.auth_mode
        );
        let payload = self.cached_json(
            &cache_key,
            "assets",
            options.refresh,
            params,
            options.api_key.as_deref(),
        )?;
        let mut assets = Asset::from_rows(&payload);
        if options.only_open {
            assets.retain(|a| a.is_open());
        }
        Ok(assets)
    }

    fn cached_json(
        &self,
        cache_key: &str,
        call: &str,
        refresh: bool,
        params: Vec<QueryParam>,
        api_key: Option<&str>,
    ) -> Result<Value, Error> {
        if !refresh {
            if let Ok(mut cache) = self.cache.lock() {
                if let Some(hit) = cache.get(cache_key) {
                    return Ok(hit);
                }
            }
        }
        let response = self.request(call, params, api_key, None)?;
        let payload = response.json()?;
        if let Ok(mut cache) = self.cache.lock() {
            cache.put(cache_key.to_string(), payload.clone());
        }
        Ok(payload)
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
        let params = validate_params(
            call,
            &[
                ("asset", ParamValue::from(asset)),
                ("account", ParamValue::from(options.account)),
                ("hours", ParamValue::from(options.hours)),
                ("timeframe", ParamValue::from(options.timeframe.clone())),
                ("timezone", ParamValue::from(options.timezone.clone())),
                ("offset", ParamValue::from(options.offset)),
                ("timestamp", ParamValue::from(options.timestamp)),
                ("timeout", ParamValue::from(options.timeout)),
                ("verbose_logging", ParamValue::from(options.verbose_logging)),
                ("period", ParamValue::from(options.period)),
            ],
        )?;
        let timeout = effective_timeout(options.timeout);
        let response = self.request(call, params, options.api_key.as_deref(), timeout)?;
        let rows = response.json()?;
        Ok(Candle::from_rows(&rows))
    }

    // ------------------------------------------------------------------
    // Saved candles
    // ------------------------------------------------------------------
    /// Fetch server-side saved candles (scanned from the 5s archive).
    pub fn saved(&self, asset: &str, options: SavedOptions) -> Result<SavedCandles, Error> {
        let params = validate_params(
            "saved",
            &[
                ("asset", ParamValue::from(asset)),
                ("timeframe", ParamValue::from(options.timeframe.clone())),
                ("timezone", ParamValue::from(options.timezone.clone())),
                ("count", ParamValue::from(options.count)),
                ("raw", ParamValue::from(options.raw)),
                ("nocache", ParamValue::from(options.nocache)),
            ],
        )?;
        let response = self.request("saved", params, options.api_key.as_deref(), None)?;
        Ok(SavedCandles::from_payload(response.json()?))
    }

    // ------------------------------------------------------------------
    // Chart screenshots
    // ------------------------------------------------------------------
    /// Download a chart screenshot (PNG bytes) for `asset`.
    pub fn screenshot(&self, asset: &str, options: ScreenshotOptions) -> Result<Vec<u8>, Error> {
        let params = validate_params(
            "screenshot",
            &[
                ("asset", ParamValue::from(asset)),
                ("timeframe", ParamValue::from(options.timeframe.clone())),
                ("timezone", ParamValue::from(options.timezone.clone())),
                ("time", ParamValue::from(options.time.clone())),
                ("result", ParamValue::from(options.result.clone())),
                ("names", ParamValue::from(options.names.clone())),
            ],
        )?;
        let response = self.request("screenshot", params, options.api_key.as_deref(), None)?;
        if !response.content_type().starts_with("image/") {
            let url = redact_url(Some(&response.url)).unwrap_or_else(|| response.url.clone());
            return Err(Error::new(
                ErrorKind::All,
                format!(
                    "Expected an image from /qx_ss_pro_v2 but got Content-Type '{}' (status {}). \
                     The server may have returned an error; check the asset/time parameter values.",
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
        let params = validate_params(
            "result",
            &[
                ("asset", ParamValue::from(asset)),
                ("time", ParamValue::from(options.time.clone())),
                ("direction", ParamValue::from(options.direction.clone())),
                ("timeframe", ParamValue::from(options.timeframe.clone())),
                ("timezone", ParamValue::from(options.timezone.clone())),
                ("mtg", ParamValue::from(options.mtg)),
            ],
        )?;
        let response = self.request("result", params, options.api_key.as_deref(), None)?;
        Ok(TradeResult::new(response.json()?))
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
        let list: Vec<String> = symbols.iter().map(|s| s.to_string()).collect();
        let limit = options
            .concurrency
            .unwrap_or(self.max_concurrency)
            .clamp(1, self.max_concurrency)
            .min(list.len().max(1));
        let results: Mutex<HashMap<String, Result<Vec<Candle>, Error>>> =
            Mutex::new(HashMap::new());
        let index = AtomicUsize::new(0);
        let candle_options = &options.candles;

        std::thread::scope(|scope| {
            for _ in 0..limit {
                scope.spawn(|| loop {
                    let current = index.fetch_add(1, Ordering::SeqCst);
                    if current >= list.len() {
                        break;
                    }
                    let symbol = &list[current];
                    let outcome = self.candles(symbol, candle_options.clone());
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
