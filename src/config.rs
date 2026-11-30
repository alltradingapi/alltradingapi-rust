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
pub const DEFAULT_MAX_RETRIES: u32 = 2; // extra attempts after the first
pub const DEFAULT_BACKOFF_FACTOR: f64 = 0.5; // seconds, exponential with full jitter
pub const DEFAULT_RETRY_STATUSES: &[u16] = &[429, 500, 502, 503, 504];
pub const MAX_RESPONSE_BYTES: usize = 32 * 1024 * 1024; // 32 MiB safety cap per response
pub const DEFAULT_CACHE_TTL: f64 = 60.0; // seconds; assets() only
pub const CONNECTION_POOL_SIZE: usize = 8; // idle keep-alive connections per host
pub const DEFAULT_MAX_CONCURRENCY: usize = 8;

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
    "quotex-screenshots",
    "quotex-results",
];

/// Asset symbols are validated before any request is made.
pub const ASSET_PATTERN: &str = "^[A-Za-z0-9_]{2,40}$";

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
