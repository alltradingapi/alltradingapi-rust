# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.1.0] - 2026-12-23

### Added

- Pocket Option and Binolla: `ata.pocket()` and `ata.binolla()` with assets, candles,
  history, saved candles, timeframes, chart images, result checks, analyzer
  (v4) and market trend. Each broker has its own keys.
- New Quotex calls: `timeframes`, `signal`, `analyzer` (v3 to v6),
  `market_trend`, `future` and `check` (find the asset in a chart image).
- `result` takes a `date`, to check an entry on an older day.
- Chart images: theme, EMA, trend channel, support/resistance, chart patterns
  and zigzag options.
- `Error::is_maintenance()` for the planned-maintenance answer.

### Changed

- Every request now sends a real browser User-Agent, picked at random, like the
  other SDKs. `.user_agent(..)` still sets a fixed one.
- Maintenance (503) is reported at once instead of being retried, and 422 is a
  validation error.
- Analyzer calls wait up to 60 seconds and the image check up to 190, unless
  `.timeout(..)` is set.

### Fixed

- `assets` with `refresh` now also updates the cached list.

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

[1.1.0]: https://github.com/alltradingapi/alltradingapi-rust/releases/tag/v1.1.0
[1.0.1]: https://github.com/alltradingapi/alltradingapi-rust/releases/tag/v1.0.1
[1.0.0]: https://github.com/alltradingapi/alltradingapi-rust/releases/tag/v1.0.0
