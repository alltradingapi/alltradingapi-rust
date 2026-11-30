# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.1] - 2026-11-30

### Changed

- Docs: added the animated hero banner to the README (shown on GitHub and on
  the crates.io page), matching the sibling SDKs. No code changes.

## [1.0.0] - 2026-11-30

Initial release — the Rust sibling of
[`alltradingapi-js`](https://github.com/alltradingapi/alltradingapi-js) and
[`alltradingapi-python`](https://github.com/alltradingapi/alltradingapi-python).

### Added

- `Client` (with a fluent `ClientBuilder`) covering all six v1 endpoints:
  `assets`, `candles`, `history`, `saved`, `screenshot`, `result`
- Concurrent `scan()` fan-out over many assets using a bounded thread pool;
  per-asset failures never abort the batch
- HTTP transport on `ureq`: keep-alive pool, transparent gzip, connect + read
  timeouts, a 32 MiB response-size cap, and credential-redacted URLs
- Bounded retries with exponential full-jitter backoff on 429/5xx and transient
  socket errors, honouring `Retry-After`
- Strict client-side parameter validation per endpoint (unknown names, ranges,
  enums and required fields) before any request is made
- Typed models — `Asset`, `Candle`, `SavedCandles`, `TradeResult`,
  `TradeOutcome` — over a dict-backed `ApiObject`
- Structured `Error` hierarchy (`ErrorKind`) with status, payload and redacted
  URL, plus `to_dict()`
- Bearer (default) and query-string auth modes, with a six-level key resolution
  order and `ATA_*` environment variables
- In-memory TTL cache for `assets()`
- Semantic-version helpers (`parse_version`, `compare_versions`, `is_outdated`)
  and a non-blocking update policy
- Examples: quickstart, candle history with a sparkline, and charts + results
  with a concurrent scan
- A loopback fake-server test harness; 38 tests covering params, models,
  errors, redaction and the full client request path

[1.0.1]: https://github.com/alltradingapi/alltradingapi-rust/releases/tag/v1.0.1
[1.0.0]: https://github.com/alltradingapi/alltradingapi-rust/releases/tag/v1.0.0
