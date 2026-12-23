//! Package-wide constants and environment helpers.
//!
//! Everything user-tunable lives here so tests and docs can point at one place.
#![allow(dead_code)]

use std::env;

/// Single source of truth for the installed SDK version (mirrors `Cargo.toml`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

// ---------------------------------------------------------------------------
// Service coordinates
// ---------------------------------------------------------------------------
pub const BASE_URL: &str = "https://alltradingapi.com";
pub const CRATES_IO_URL: &str = "https://crates.io/api/v1/crates/alltradingapi";
pub const CRATE_NAME: &str = "alltradingapi";

// ---------------------------------------------------------------------------
// Request behaviour
// ---------------------------------------------------------------------------
pub const DEFAULT_TIMEOUT: f64 = 30.0; // read timeout, seconds
pub const DEFAULT_CONNECT_TIMEOUT: f64 = 10.0; // connect timeout, seconds
pub const ANALYSIS_TIMEOUT: f64 = 60.0; // analyzers, market trend and future signals work longer
pub const CHECK_TIMEOUT: f64 = 190.0; // reading a chart image can take minutes
pub const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024; // upload limit of the image check
pub const DEFAULT_MAX_RETRIES: u32 = 2; // extra attempts after the first
pub const DEFAULT_BACKOFF_FACTOR: f64 = 0.5; // seconds, exponential with full jitter
pub const DEFAULT_RETRY_STATUSES: &[u16] = &[429, 500, 502, 503, 504];
pub const MAX_RESPONSE_BYTES: usize = 32 * 1024 * 1024; // 32 MiB safety cap per response
pub const DEFAULT_CACHE_TTL: f64 = 60.0; // seconds; assets() only
pub const CONNECTION_POOL_SIZE: usize = 8; // idle keep-alive connections per host
pub const DEFAULT_MAX_CONCURRENCY: usize = 8;

/// Real browser User-Agent strings; one is picked at random for each request.
/// Set `Client::builder().user_agent(..)` to send a fixed one instead.
pub const BROWSER_USER_AGENTS: &[&str] = &[
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36",
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/129.0.0.0 Safari/537.36",
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36",
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0",
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0",
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:133.0) Gecko/20100101 Firefox/133.0",
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:132.0) Gecko/20100101 Firefox/132.0",
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:133.0) Gecko/20100101 Firefox/133.0",
    "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0",
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.6 Safari/605.1.15",
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15",
    "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1",
    "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36",
];

/// Auth mode: keys are sent as a bearer header by default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthMode {
    Bearer,
    Query,
}

impl AuthMode {
    pub fn parse(value: &str) -> Option<AuthMode> {
        match value.trim().to_ascii_lowercase().as_str() {
            "bearer" => Some(AuthMode::Bearer),
            "query" => Some(AuthMode::Query),
            _ => None,
        }
    }
}

pub const DEFAULT_AUTH_MODE: AuthMode = AuthMode::Bearer;

// ---------------------------------------------------------------------------
// Update gate
// ---------------------------------------------------------------------------
pub const UPDATE_CHECK_TIMEOUT: f64 = 2.0; // hard cap so the gate can never hang

// ---------------------------------------------------------------------------
// Environment variables
// ---------------------------------------------------------------------------
pub const ENV_API_KEY: &str = "ATA_API_KEY";
pub const ENV_KEY_PREFIX: &str = "ATA_KEY_"; // + PRODUCT.upper().replace("-", "_")
pub const ENV_UPDATE_POLICY: &str = "ATA_UPDATE_POLICY";
pub const ENV_SKIP_UPDATE: &str = "ATA_SKIP_UPDATE";
pub const ENV_NO_PROMPT: &str = "ATA_NO_PROMPT";
pub const ENV_CI: &str = "ATA_CI";
pub const ENV_HTTP_PROXY: &str = "ATA_HTTP_PROXY";
pub const ENV_HTTPS_PROXY: &str = "ATA_HTTPS_PROXY";

pub const CI_ENV_VARS: &[&str] = &["CI", "GITHUB_ACTIONS"];

// ---------------------------------------------------------------------------
// Products
// ---------------------------------------------------------------------------
pub const PRODUCTS: &[&str] = &[
    "quotex-assets",
    "quotex-quotes",
    "quotex-realtime",
    "quotex-saved",
    "quotex-timeframes",
    "quotex-screenshots",
    "quotex-results",
    "quotex-signals",
    "quotex-future",
    "quotex-check",
    "quotex-analyzer",
    "quotex-analyzer-v4",
    "quotex-analyzer-v5",
    "quotex-analyzer-v6",
    "quotex-market-trend",
    "pocket-assets",
    "pocket-quotes",
    "pocket-realtime",
    "pocket-saved",
    "pocket-timeframes",
    "pocket-screenshots",
    "pocket-results",
    "pocket-analyzer-v4",
    "pocket-market-trend",
    "binolla-assets",
    "binolla-quotes",
    "binolla-realtime",
    "binolla-saved",
    "binolla-timeframes",
    "binolla-screenshots",
    "binolla-results",
    "binolla-analyzer-v4",
    "binolla-market-trend",
];

/// Asset symbols are validated before any request is made.
pub const ASSET_PATTERN: &str = "^[A-Za-z0-9_]{2,40}$";
pub const POCKET_ASSET_PATTERN: &str = "^#?[A-Za-z0-9_]{2,40}$"; // stocks look like #AAPL
pub const BINOLLA_ASSET_PATTERN: &str = "^[A-Za-z0-9_][A-Za-z0-9_.]{1,39}$"; // e.g. 0700.HK_otc

pub const TIMEFRAME_LABELS: &[&str] = &[
    "5s", "10s", "15s", "30s", "1m", "2m", "3m", "5m", "10m", "15m", "30m", "1h", "2h", "4h",
];

/// Seconds per timeframe label.
pub fn timeframe_seconds(label: &str) -> Option<u32> {
    Some(match label {
        "5s" => 5,
        "10s" => 10,
        "15s" => 15,
        "30s" => 30,
        "1m" => 60,
        "2m" => 120,
        "3m" => 180,
        "5m" => 300,
        "10m" => 600,
        "15m" => 900,
        "30m" => 1800,
        "1h" => 3600,
        "2h" => 7200,
        "4h" => 14400,
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// Environment helpers
// ---------------------------------------------------------------------------
pub fn env_str(name: &str, fallback: &str) -> String {
    match env::var(name) {
        Ok(value) if !value.is_empty() => value,
        _ => fallback.to_string(),
    }
}

pub fn env_bool(name: &str, fallback: bool) -> bool {
    match env::var(name) {
        Ok(raw) if !raw.is_empty() => {
            matches!(
                raw.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        }
        _ => fallback,
    }
}

pub fn env_float(name: &str, fallback: f64) -> f64 {
    match env::var(name) {
        Ok(raw) if !raw.is_empty() => raw.trim().parse::<f64>().unwrap_or(fallback),
        _ => fallback,
    }
}

pub fn is_ci() -> bool {
    if env_bool(ENV_CI, false) {
        return true;
    }
    for name in CI_ENV_VARS {
        if let Ok(value) = env::var(name) {
            let lowered = value.to_ascii_lowercase();
            if !value.is_empty() && lowered != "0" && lowered != "false" {
                return true;
            }
        }
    }
    false
}
