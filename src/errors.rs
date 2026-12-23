//! Error hierarchy for the All Trading API SDK.
//!
//! Every error carries structured context (status, payload, redacted URL) and a
//! message that tells the user what to do next. API keys never appear in error
//! text, `Display` output or URLs.

use std::collections::HashMap;
use std::fmt;

use serde_json::{Map, Value};

use crate::utils::redact_url;

/// Structured context attached to every [`Error`].
#[derive(Clone, Debug, Default)]
pub struct ErrorContext {
    /// HTTP status code when the error came from a response.
    pub status: Option<u16>,
    /// Parsed JSON body of the failing response, when present.
    pub payload: Map<String, Value>,
    /// Request URL with any credentials redacted.
    pub url: Option<String>,
    /// Server-provided request id when available.
    pub request_id: Option<String>,
}

impl ErrorContext {
    pub fn with_url(mut self, url: Option<&str>) -> Self {
        self.url = redact_url(url);
        self
    }
}

/// The error kind, mirroring the SDK's class hierarchy in the sibling clients.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// Generic base error.
    All,
    /// The SDK was constructed or called with impossible configuration.
    Configuration,
    /// HTTP 401 — missing or invalid API key.
    Authentication,
    /// HTTP 403 — the key does not include this product, or is paused.
    PermissionDenied,
    /// HTTP 404 — unknown route.
    NotFound,
    /// HTTP 400 or 422 — bad/missing/unknown parameter.
    Validation,
    /// HTTP 429 — rate limit reached.
    RateLimit,
    /// HTTP 5xx — server error on the API side.
    Server,
    /// HTTP 502 — market-feed failure or insufficient candles upstream.
    Upstream,
    /// Network-level failure: DNS, TCP, TLS.
    Transport,
    /// A request exceeded its timeout.
    Timeout,
    /// The installed SDK is outdated and the strict update gate blocked it.
    UpdateRequired,
    /// Raised only by `check_updates` when local version config is invalid.
    UpdateCheck,
}

impl ErrorKind {
    /// Short machine-readable code (e.g. `rate_limited`).
    pub fn code(self) -> &'static str {
        match self {
            ErrorKind::All => "all_error",
            ErrorKind::Configuration => "configuration_error",
            ErrorKind::Authentication => "authentication_error",
            ErrorKind::PermissionDenied => "permission_denied",
            ErrorKind::NotFound => "not_found",
            ErrorKind::Validation => "validation_error",
            ErrorKind::RateLimit => "rate_limited",
            ErrorKind::Server => "server_error",
            ErrorKind::Upstream => "upstream_error",
            ErrorKind::Transport => "transport_error",
            ErrorKind::Timeout => "timeout",
            ErrorKind::UpdateRequired => "update_required",
            ErrorKind::UpdateCheck => "update_check_error",
        }
    }
}

/// The single error type returned across the SDK.
#[derive(Clone, Debug)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
    pub context: ErrorContext,
    /// Seconds to wait before trying again, on [`ErrorKind::RateLimit`] and
    /// during maintenance.
    pub retry_after: Option<f64>,
    /// Extra fields used by update errors.
    pub installed: Option<String>,
    pub latest: Option<String>,
    pub installed_now: bool,
}

impl Error {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Error {
            kind,
            message: message.into(),
            context: ErrorContext::default(),
            retry_after: None,
            installed: None,
            latest: None,
            installed_now: false,
        }
    }

    pub fn with_context(mut self, context: ErrorContext) -> Self {
        self.context = context;
        self
    }

    pub fn with_retry_after(mut self, retry_after: Option<f64>) -> Self {
        self.retry_after = retry_after;
        self
    }

    // Convenience constructors mirroring the sibling SDKs.
    pub fn configuration(message: impl Into<String>) -> Self {
        Error::new(ErrorKind::Configuration, message)
    }
    pub fn authentication(message: impl Into<String>) -> Self {
        Error::new(ErrorKind::Authentication, message)
    }
    pub fn validation(message: impl Into<String>) -> Self {
        Error::new(ErrorKind::Validation, message)
    }
    pub fn transport(message: impl Into<String>) -> Self {
        Error::new(ErrorKind::Transport, message)
    }
    pub fn timeout(message: impl Into<String>) -> Self {
        Error::new(ErrorKind::Timeout, message)
    }
    pub fn server(message: impl Into<String>) -> Self {
        Error::new(ErrorKind::Server, message)
    }

    /// Short machine-readable code (e.g. `rate_limited`).
    pub fn code(&self) -> &'static str {
        self.kind.code()
    }

    pub fn status(&self) -> Option<u16> {
        self.context.status
    }

    /// True while the API is switched off for maintenance (HTTP 503). Not
    /// retried automatically; `retry_after` says when to try again.
    pub fn is_maintenance(&self) -> bool {
        self.context.status == Some(503)
            && self.context.payload.get("maintenance") == Some(&Value::Bool(true))
    }

    pub fn url(&self) -> Option<&str> {
        self.context.url.as_deref()
    }

    pub fn payload(&self) -> &Map<String, Value> {
        &self.context.payload
    }

    /// Return a JSON-serialisable view (URL already key-redacted).
    pub fn to_dict(&self) -> Value {
        let mut map = Map::new();
        map.insert("error".into(), Value::from(self.code()));
        map.insert("message".into(), Value::from(self.message.clone()));
        map.insert(
            "status".into(),
            self.context.status.map(Value::from).unwrap_or(Value::Null),
        );
        map.insert(
            "request_id".into(),
            self.context
                .request_id
                .clone()
                .map(Value::from)
                .unwrap_or(Value::Null),
        );
        map.insert(
            "url".into(),
            self.context
                .url
                .clone()
                .map(Value::from)
                .unwrap_or(Value::Null),
        );
        map.insert(
            "payload".into(),
            Value::Object(self.context.payload.clone()),
        );
        Value::Object(map)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for Error {}

/// A consistent, actionable hint used across update-related errors.
pub fn update_hint(command: &str) -> String {
    format!("Run: {command}")
}

/// Map an HTTP response to the matching SDK error.
pub fn error_from_response(
    status: u16,
    body: &[u8],
    url: &str,
    headers: &HashMap<String, String>,
) -> Error {
    let mut raw_headers: HashMap<String, String> = HashMap::new();
    for (k, v) in headers {
        raw_headers.insert(k.to_ascii_lowercase(), v.clone());
    }

    let mut server_text: Option<String> = None;
    let mut payload: Map<String, Value> = Map::new();
    if let Ok(text) = std::str::from_utf8(body) {
        if let Ok(Value::Object(decoded)) = serde_json::from_str::<Value>(text) {
            if let Some(Value::String(err)) = decoded.get("error") {
                server_text = Some(err.clone());
            } else if let Some(Value::String(msg)) = decoded.get("message") {
                server_text = Some(msg.clone());
            }
            payload = decoded;
        }
    }

    let msg = |hint: &str| -> String {
        match &server_text {
            Some(text) if text != hint => format!("{hint} (server: {text})"),
            _ => hint.to_string(),
        }
    };

    let mut retry_after: Option<f64> = None;
    if let Some(raw) = raw_headers.get("retry-after") {
        if let Ok(parsed) = raw.trim().parse::<f64>() {
            retry_after = Some(parsed);
        }
    }

    let safe_url = redact_url(Some(url));
    let make = |kind: ErrorKind, hint: &str| -> Error {
        let ctx = ErrorContext {
            status: Some(status),
            payload: payload.clone(),
            url: safe_url.clone(),
            request_id: None,
        };
        Error::new(kind, msg(hint)).with_context(ctx)
    };

    match status {
        400 => make(
            ErrorKind::Validation,
            "The request was rejected (400). Check parameter names, values and ranges — \
             this SDK validates documented parameters client-side, so a 400 usually means \
             the server-side set changed.",
        ),
        401 => make(
            ErrorKind::Authentication,
            "A valid API key is required (401). Pass api_key=..., build the client with a \
             keys mapping, or set the ATA_API_KEY environment variable for the product you \
             are calling.",
        ),
        403 => make(
            ErrorKind::PermissionDenied,
            "This API key does not include this product, or the subscription is paused (403). \
             Check your product subscription — each product needs its own key.",
        ),
        404 => make(
            ErrorKind::NotFound,
            "Unknown route (404). The server exposes pretty routes only (e.g. /qx_candles); \
             direct /api/*.php URLs are blocked by design.",
        ),
        422 => make(
            ErrorKind::Validation,
            "The API could not use this request (422). Check the asset symbol and values.",
        ),
        429 => make(
            ErrorKind::RateLimit,
            "Rate limit reached (429). The SDK already honours Retry-After and retries \
             automatically; slow down your polling rate or upgrade your plan.",
        )
        .with_retry_after(retry_after),
        502 => make(
            ErrorKind::Upstream,
            "The market feed is unavailable upstream (502) or did not return enough candles. \
             The SDK retries automatically; if it persists, the feed itself is down — try \
             again shortly.",
        ),
        503 if payload.get("maintenance") == Some(&Value::Bool(true)) => make(
            ErrorKind::Server,
            "The API is under maintenance (503). Try again later.",
        )
        .with_retry_after(retry_after),
        s if (500..=599).contains(&s) => make(
            ErrorKind::Server,
            &format!("Server error {s} from the API. The SDK retries transient 5xx automatically."),
        ),
        s => make(
            ErrorKind::All,
            &format!("Unexpected HTTP status {s} from the API."),
        ),
    }
}
