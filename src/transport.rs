//! HTTP transport built on `ureq`.
//!
//! Design notes:
//!
//! - Keep-alive connection pool (bounded idle connections per host).
//! - Transparent gzip decompression.
//! - Explicit connect + read timeouts; no redirects are expected.
//! - Bounded retries with exponential backoff + **full jitter** on 429/5xx and
//!   transient socket errors; honours `Retry-After`.
//! - GET retries freely (idempotent); POST retries at most once and only on 5xx.
//! - Response size cap (32 MiB) so a hostile response cannot exhaust memory.
//! - Every request carries a User-Agent: a random real-browser one, or the
//!   fixed one set on the builder.
//! - API keys are redacted from URLs in errors, always.

use std::collections::HashMap;
use std::io::Read;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::config;
use crate::errors::{error_from_response, Error, ErrorContext, ErrorKind};
use crate::utils::redact_url;

/// Query-parameter pair, ready for urlencoding.
pub type QueryParam = (String, String);

/// A small HTTP response object.
#[derive(Clone, Debug)]
pub struct Response {
    pub status: u16,
    pub headers: HashMap<String, String>,
    body: Vec<u8>,
    pub url: String,
    pub elapsed_ms: f64,
}

impl Response {
    /// Body decoded as UTF-8 (lossy).
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// Parse the body as JSON.
    pub fn json(&self) -> Result<serde_json::Value, Error> {
        serde_json::from_slice(&self.body).map_err(|e| {
            Error::new(
                ErrorKind::All,
                format!("Failed to parse JSON response: {e}"),
            )
            .with_context(ErrorContext::default().with_url(Some(&self.url)))
        })
    }

    pub fn content_type(&self) -> &str {
        self.headers
            .get("content-type")
            .map(|s| s.as_str())
            .unwrap_or("")
    }

    /// Raw body bytes.
    pub fn content(&self) -> &[u8] {
        &self.body
    }

    /// Case-insensitive header lookup.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(|s| s.as_str())
    }
}

/// Options for constructing a [`Transport`].
#[derive(Clone, Debug)]
pub struct TransportOptions {
    pub base_url: String,
    pub connect_timeout: f64,
    pub max_retries: u32,
    pub backoff_factor: f64,
    pub retry_statuses: Vec<u16>,
    /// Fixed User-Agent; `None` sends a random real-browser one per request.
    pub user_agent: Option<String>,
}

impl Default for TransportOptions {
    fn default() -> Self {
        TransportOptions {
            base_url: config::BASE_URL.to_string(),
            connect_timeout: config::DEFAULT_CONNECT_TIMEOUT,
            max_retries: config::DEFAULT_MAX_RETRIES,
            backoff_factor: config::DEFAULT_BACKOFF_FACTOR,
            retry_statuses: config::DEFAULT_RETRY_STATUSES.to_vec(),
            user_agent: None,
        }
    }
}

/// Low-level HTTP client used by [`crate::Client`].
pub struct Transport {
    pub base_url: String,
    prefix: String,
    pub max_retries: u32,
    pub backoff_factor: f64,
    pub retry_statuses: Vec<u16>,
    /// The fixed User-Agent; empty when a browser one is picked per request.
    pub user_agent: String,
    agent: ureq::Agent,
}

impl Transport {
    pub fn new(opts: TransportOptions) -> Result<Self, Error> {
        if !opts.base_url.starts_with("http://") && !opts.base_url.starts_with("https://") {
            return Err(Error::configuration(
                "base_url must start with http:// or https://",
            ));
        }
        // Split the base URL into an origin + path prefix.
        let (origin, prefix) = split_base_url(&opts.base_url);

        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs_f64(opts.connect_timeout.max(0.0)))
            .max_idle_connections_per_host(config::CONNECTION_POOL_SIZE)
            .build();

        Ok(Transport {
            base_url: origin,
            prefix,
            max_retries: opts.max_retries,
            backoff_factor: opts.backoff_factor.max(0.0),
            retry_statuses: opts.retry_statuses,
            user_agent: opts.user_agent.unwrap_or_default(),
            agent,
        })
    }

    fn max_attempts(&self) -> u32 {
        self.max_retries + 1
    }

    /// Perform `method` against `path` and return a [`Response`].
    pub fn request(
        &self,
        method: &str,
        path: &str,
        params: &[QueryParam],
        headers: &[(String, String)],
        timeout: Option<f64>,
    ) -> Result<Response, Error> {
        self.send(method, path, params, headers, None, timeout)
    }

    /// Like [`Transport::request`], with an optional request body.
    pub fn send(
        &self,
        method: &str,
        path: &str,
        params: &[QueryParam],
        headers: &[(String, String)],
        body: Option<&[u8]>,
        timeout: Option<f64>,
    ) -> Result<Response, Error> {
        let verb = method.to_ascii_uppercase();
        let read_timeout =
            Duration::from_secs_f64(timeout.unwrap_or(config::DEFAULT_TIMEOUT).max(0.0));
        let url = format!("{}{}{}", self.base_url, self.prefix, path);
        let redacted = self.display_url(&url, params);

        let mut attempt: u32 = 0;
        let max_attempts = self.max_attempts();
        let mut post_retries_used: u32 = 0;
        let mut last_error: Option<Error> = None;

        while attempt < max_attempts {
            attempt += 1;
            let started = Instant::now();

            let mut req = self
                .agent
                .request(&verb, &url)
                .timeout(read_timeout)
                .set("User-Agent", self.pick_user_agent())
                .set("Accept", "application/json, image/png, */*")
                .set("Accept-Language", "en-US,en;q=0.9");
            for (k, v) in params {
                req = req.query(k, v);
            }
            for (k, v) in headers {
                req = req.set(k, v);
            }

            let sent = match body {
                Some(bytes) => {
                    if !req.has("content-type") {
                        req = req.set("Content-Type", "application/octet-stream");
                    }
                    req.send_bytes(bytes)
                }
                None => req.call(),
            };
            match sent {
                Ok(resp) => {
                    let response = read_response(resp, &redacted, started)?;
                    return Ok(response);
                }
                Err(ureq::Error::Status(status, resp)) => {
                    let response = read_response(resp, &redacted, started)?;
                    let error = error_from_response(
                        status,
                        response.content(),
                        &redacted,
                        &response.headers,
                    );
                    if !error.is_maintenance()
                        && self.should_retry_status(&verb, status, attempt, post_retries_used)
                    {
                        post_retries_used += 1;
                        last_error = None;
                        self.sleep_backoff(attempt, response.header("retry-after"));
                        continue;
                    }
                    return Err(error);
                }
                Err(ureq::Error::Transport(transport)) => {
                    let err = self.network_error(&transport, &redacted);
                    let retryable = is_retryable_transport(&transport);
                    last_error = Some(err);
                    if retryable && self.should_retry_socket(&verb, attempt, post_retries_used) {
                        post_retries_used += 1;
                        self.sleep_backoff(attempt, None);
                        continue;
                    }
                    return Err(last_error.unwrap());
                }
            }
        }

        Err(last_error.unwrap_or_else(|| {
            Error::server(format!("Request failed after {max_attempts} attempts."))
                .with_context(ErrorContext::default().with_url(Some(&redacted)))
        }))
    }

    fn pick_user_agent(&self) -> &str {
        if !self.user_agent.is_empty() {
            return &self.user_agent;
        }
        let pool = config::BROWSER_USER_AGENTS;
        pool[(rand01() * pool.len() as f64) as usize % pool.len()]
    }

    fn display_url(&self, url: &str, params: &[QueryParam]) -> String {
        let mut full = url.to_string();
        if !params.is_empty() {
            let query: Vec<String> = params
                .iter()
                .map(|(k, v)| format!("{}={}", urlencode(k), urlencode(v)))
                .collect();
            full.push('?');
            full.push_str(&query.join("&"));
        }
        redact_url(Some(&full)).unwrap_or(full)
    }

    fn should_retry_socket(&self, verb: &str, attempt: u32, post_retries_used: u32) -> bool {
        if verb == "POST" {
            return post_retries_used < 1;
        }
        attempt < self.max_attempts()
    }

    fn should_retry_status(
        &self,
        verb: &str,
        status: u16,
        attempt: u32,
        post_retries_used: u32,
    ) -> bool {
        if !self.retry_statuses.contains(&status) {
            return false;
        }
        if verb == "POST" {
            return status >= 500 && post_retries_used < 1;
        }
        attempt < self.max_attempts()
    }

    fn sleep_backoff(&self, attempt: u32, retry_after: Option<&str>) {
        let delay = self.backoff_delay(attempt, retry_after);
        if delay > 0.0 {
            std::thread::sleep(Duration::from_secs_f64(delay));
        }
    }

    fn backoff_delay(&self, attempt: u32, retry_after: Option<&str>) -> f64 {
        if let Some(raw) = retry_after {
            if let Ok(parsed) = raw.trim().parse::<f64>() {
                return parsed.clamp(0.0, 30.0);
            }
        }
        let base = self.backoff_factor * 2f64.powi((attempt - 1) as i32);
        rand01() * base // full jitter
    }

    fn network_error(&self, transport: &ureq::Transport, url: &str) -> Error {
        let message = transport.to_string().to_ascii_lowercase();
        if message.contains("timed out") || message.contains("timeout") {
            return Error::timeout(
                "Request timed out. Every request carries a timeout so nothing hangs; raise \
                 Client::builder().timeout(..) if the endpoint is slow.",
            )
            .with_context(ErrorContext::default().with_url(Some(url)));
        }
        Error::transport(format!(
            "Network error: {transport}. Check connectivity; the SDK retries transient socket \
             errors automatically."
        ))
        .with_context(ErrorContext::default().with_url(Some(url)))
    }
}

fn read_response(resp: ureq::Response, url: &str, started: Instant) -> Result<Response, Error> {
    let status = resp.status();
    let mut headers: HashMap<String, String> = HashMap::new();
    for name in resp.headers_names() {
        if let Some(value) = resp.header(&name) {
            headers.insert(name.to_ascii_lowercase(), value.to_string());
        }
    }

    let mut body: Vec<u8> = Vec::new();
    let mut reader = resp
        .into_reader()
        .take((config::MAX_RESPONSE_BYTES as u64) + 1);
    reader.read_to_end(&mut body).map_err(|e| {
        Error::transport(format!("Failed to read response body: {e}"))
            .with_context(ErrorContext::default().with_url(Some(url)))
    })?;
    if body.len() > config::MAX_RESPONSE_BYTES {
        return Err(Error::transport(format!(
            "Response exceeded the {} MiB safety cap; refusing to load it into memory.",
            config::MAX_RESPONSE_BYTES / (1024 * 1024)
        ))
        .with_context(ErrorContext::default().with_url(Some(url))));
    }

    // Expose the decoded length so callers can reason about size.
    headers.insert("content-length".to_string(), body.len().to_string());
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;

    Ok(Response {
        status,
        headers,
        body,
        url: url.to_string(),
        elapsed_ms,
    })
}

fn is_retryable_transport(transport: &ureq::Transport) -> bool {
    use ureq::ErrorKind;
    matches!(
        transport.kind(),
        ErrorKind::Io | ErrorKind::ConnectionFailed | ErrorKind::TooManyRedirects | ErrorKind::Dns
    )
}

/// Split `base_url` into `(origin, path_prefix)` with trailing slashes trimmed.
fn split_base_url(base_url: &str) -> (String, String) {
    let scheme_end = base_url.find("://").map(|i| i + 3).unwrap_or(0);
    let after_scheme = &base_url[scheme_end..];
    match after_scheme.find('/') {
        Some(slash) => {
            let origin = base_url[..scheme_end + slash].to_string();
            let prefix = base_url[scheme_end + slash..]
                .trim_end_matches('/')
                .to_string();
            (origin, prefix)
        }
        None => (base_url.trim_end_matches('/').to_string(), String::new()),
    }
}

/// Minimal percent-encoding for query components (used only for display URLs).
fn urlencode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Cheap full-jitter pseudo-random number in `[0, 1)` seeded from the clock.
fn rand01() -> f64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    // xorshift-ish scramble so successive calls differ.
    let mut x = nanos as u64 ^ 0x9E37_79B9_7F4A_7C15;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    (x % 1_000_000) as f64 / 1_000_000.0
}
