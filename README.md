<p align="center">
  <img src="https://cdn.jsdelivr.net/gh/alltradingapi/alltradingapi-rust@v1.0.1/assets/hero.svg" alt="All Trading API" width="100%">
</p>

# alltradingapi

Rust client for the [All Trading API](https://alltradingapi.com) — candles,
assets, saved candles, candle history, chart images, trade result checks,
signals and market analysis for Quotex, Pocket Option and Binolla. The Rust
sibling of
[`alltradingapi-js`](https://github.com/alltradingapi/alltradingapi-js) and
[`alltradingapi-python`](https://github.com/alltradingapi/alltradingapi-python).

- Strict client-side parameter validation (saves a round trip)
- Automatic retries on rate limits and server errors, honouring `Retry-After`
- Typed models with convenience helpers
- Synchronous `Client` plus a concurrent `scan()` fan-out
- Rust 1.74+

| | |
|---|---|
| [![Crates.io](https://img.shields.io/crates/v/alltradingapi.svg)](https://crates.io/crates/alltradingapi) | [![Docs.rs](https://img.shields.io/docsrs/alltradingapi)](https://docs.rs/alltradingapi) |
| [![License](https://img.shields.io/badge/license-MIT-green)](LICENSE) | |

## Install

```
cargo add alltradingapi
```

Get an API key from [alltradingapi.com](https://alltradingapi.com). Each
endpoint type has its own key. The simplest setup is one default key:

```
export ATA_API_KEY=ap_yourkey
```

You can also pass keys per product, or per call — see
[authentication](#authentication).

## Quickstart

```rust
use alltradingapi::{AssetsOptions, CandleOptions, Client};

fn main() -> Result<(), alltradingapi::Error> {
    let ata = Client::new()?; // uses ATA_API_KEY

    let assets = ata.assets(AssetsOptions { only_open: true, ..Default::default() })?;
    println!("open assets: {}", assets.len());

    let candles = ata.candles("EURUSD_otc", CandleOptions {
        hours: Some(2),
        timeframe: Some("1m".into()),
        ..Default::default()
    })?;
    if let Some(last) = candles.last() {
        println!("last close: {}", last.close());
    }
    Ok(())
}
```

## Endpoints

| method | endpoint | returns |
|---|---|---|
| `ata.assets()` | `/qx_assets` | list of assets with open state and payouts |
| `ata.candles(asset)` | `/qx_candles` | current candles (OHLC) |
| `ata.history(asset)` | `/qx_history` | candle history |
| `ata.saved(asset)` | `/qx_saved` | saved candles from the archive |
| `ata.screenshot(asset)` | `/qx_ss_pro_v2` | chart image as PNG bytes |
| `ata.result(asset, opts)` | `/qx_result` | trade result check |
| `ata.timeframes()` | `/qx_timeframes` | timeframes the saved candles come in |
| `ata.signal(asset)` | `/qx_signal` | next-candle direction |
| `ata.analyzer(asset, version, opts)` | `/qx_analyzer_v4` | market read; `AnalyzerVersion::V3`, `V5` or `V6` for the others |
| `ata.market_trend(asset)` | `/qx_market_trend` | trend, support/resistance, safety |
| `ata.future(opts)` | `/qx_future` | upcoming entries in a time window |
| `ata.check(image)` | `/qx_check` | the asset shown in a chart image |

Common options: `timeframe` (`5s`…`4h`), `timezone` (`"-3"`, `"UTC"`,
`"Asia/Dhaka"`, …), `hours` (1–24), `count` (1–1000 for saved candles).
Invalid values return a `ValidationError` before any request is sent.

## Pocket Option and Binolla

The same calls work for two more brokers, through `ata.pocket()` (`/po_*`) and
`ata.binolla()` (`/bi_*`):

```rust
# use alltradingapi::{AnalysisOptions, BrokerCandleOptions, Client, SavedOptions};
# fn run(ata: &Client) -> Result<(), alltradingapi::Error> {
// Pocket Option stocks start with #
let bars = ata.pocket().candles("#AAPL", BrokerCandleOptions::default())?;
let saved = ata.binolla().saved("EURUSD_otc", SavedOptions::default())?;
let read = ata.pocket().analyzer("EURUSD_otc", AnalysisOptions::default())?;
println!("{} {} {:?}", bars.len(), saved.len(), read.side()); // Some("call"), Some("put") or None
# Ok(())
# }
```

They have `assets`, `candles`, `history`, `saved`, `timeframes`, `screenshot`,
`result`, `analyzer` (v4), `market_trend` and `scan`. `signal`, `future`,
`check` and the other analyzer versions are for Quotex only.

## Signals and analysis

```rust
# use alltradingapi::{Client, FutureOptions, SignalOptions};
# fn run(ata: &Client) -> Result<(), alltradingapi::Error> {
let signal = ata.signal("EURUSD_otc", SignalOptions::default())?;
if signal.success() {
    println!("{} {} {}", signal.direction(), signal.confidence(), signal.reason());
    println!("{}", signal.object().to_json()); // the full analysis is all there
} else {
    println!("{}", signal.message()); // e.g. the asset is closed
}

let window = ata.future(FutureOptions {
    assets: vec!["EURUSD_otc".into(), "USDBDT_otc".into()],
    ..FutureOptions::new("06:00", "08:00")
})?;
for entry in window.signals() {
    println!("{} {} {}", entry.asset(), entry.entry_time(), entry.main_direction());
}

let image = std::fs::read("screenshot.png").expect("read image");
println!("{}", ata.check(&image, None)?.asset()); // the asset shown in the image
# Ok(())
# }
```

A signal is a reading of past prices, not a promise about the next candle.

## Saving a chart image

```rust
# use alltradingapi::{Client, ScreenshotOptions};
# fn run(ata: &Client) -> Result<(), alltradingapi::Error> {
let png = ata.screenshot("EURUSD_otc", ScreenshotOptions {
    timeframe: Some("1m".into()),
    ..Default::default()
})?;
std::fs::write("chart.png", &png).unwrap(); // real PNG, 1200x680, from the API
# Ok(())
# }
```

Drawing options: `theme` (`"1"`–`"6"`), `ema`, `ema_period`, `channel`, `snr`,
`patterns`, `pattern`, `ptarget`, `zigzag` and its `zz_*` settings.

## Result check

```rust
# use alltradingapi::{Client, ResultOptions};
# fn run(ata: &Client) -> Result<(), alltradingapi::Error> {
let outcome = ata.result("EURUSD_otc", ResultOptions {
    mtg: Some(1),
    ..ResultOptions::new("20:00", "call")
})?;
println!("{:?}", outcome.result()); // TradeOutcome::Win / Lose / Refund / Pending / ...
println!("{}", outcome.won());      // true for win / win1 / win2

// an older day, looked up in the saved candles
let older = ata.result("EURUSD_otc", ResultOptions {
    date: Some("2026-12-01".into()),
    ..ResultOptions::new("20:00", "call")
})?;
# let _ = older;
# Ok(())
# }
```

## Fan-out scan

```rust
# use alltradingapi::{Client, ScanOptions};
# fn run(ata: &Client) {
// candles for many assets at once; failures stay per-asset
let results = ata.scan(&["EURUSD_otc", "GBPUSD_otc", "BRLUSD_otc"], ScanOptions {
    concurrency: Some(3),
    ..Default::default()
});
for (symbol, value) in &results {
    match value {
        Ok(candles) => println!("{symbol}: {} candles", candles.len()),
        Err(_) => println!("{symbol}: failed"),
    }
}
# }
```

## Authentication

Keys are sent as a bearer header by default. Resolution order:

1. per-call `api_key` option
2. `Client::builder().key("quotex-quotes", "ap_...")`
3. `Client::builder().key("default", "ap_...")`
4. `Client::builder().api_key("ap_...")`
5. `ATA_API_KEY` environment variable
6. per-product `ATA_KEY_QUOTEX_QUOTES`, `ATA_KEY_POCKET_SAVED`, etc.

Product ids are the broker name plus the API: `quotex-`, `pocket-` or
`binolla-` followed by `assets`, `quotes` (candles), `realtime` (history),
`saved`, `timeframes`, `screenshots`, `results`, `analyzer-v4` or
`market-trend`. Quotex also has `signals`, `future`, `check`, `analyzer` (v3),
`analyzer-v5` and `analyzer-v6`. The timeframe list also works with the
saved-candles key.

Use `.auth_mode(AuthMode::Query)` if you prefer `?key=` in the URL instead.

## User-Agent

Every request sends a `User-Agent` header. By default it is a real browser
string, picked at random for each request. To send your own fixed one:

```rust
# use alltradingapi::Client;
let ata = Client::builder().user_agent("my-app/1.0").build();
```

## Errors and retries

429 and 5xx responses are retried automatically with full-jitter backoff,
honouring `Retry-After`. After the retries are exhausted you get a typed error
(`ErrorKind`):

```rust
# use alltradingapi::{Client, CandleOptions, ErrorKind};
# fn run(ata: &Client) {
match ata.candles("EURUSD_otc", CandleOptions::default()) {
    Ok(candles) => println!("{} candles", candles.len()),
    Err(err) => match err.kind {
        ErrorKind::RateLimit => println!("slow down, retry after {:?}s", err.retry_after),
        ErrorKind::Validation => println!("bad parameter: {err}"),
        ErrorKind::Upstream => println!("feed is down, try again later"),
        _ => println!("{}: {err}", err.code()),
    },
}
# }
```

Every error carries `.status()`, `.message`, `.payload()` and a redacted
`.url()`. API keys never appear in error text or URLs.

While the API is switched off for maintenance (503) the error comes back at
once, without retries: `err.is_maintenance()` is true and `err.retry_after`
says how many seconds to wait.

Requests time out after 30 seconds; analyzers get 60 and the image check 190.
`Client::builder().timeout(..)` sets one limit for everything.

## Running locally

```
cargo test            # fully offline (loopback fake server)
cargo run --example quickstart
```

The test suite needs no API key and no network: the client tests run against an
in-process loopback HTTP server in [`tests/common`](tests/common/mod.rs).

## More examples

See the [examples/](examples/) folder: quickstart, candle history with a
sparkline, chart images with a concurrent scan, and signals for three brokers.

## License & disclaimer

MIT — see [LICENSE](LICENSE). © 2026 All Trading API.

Independent, unofficial API. Not affiliated with, endorsed by, or connected
to Quotex, Pocket Option or Binolla. Trading involves substantial risk. This
SDK provides market data and analysis only — it cannot place trades and is not
financial advice.
