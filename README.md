<p align="center">
  <img src="https://cdn.jsdelivr.net/gh/alltradingapi/alltradingapi-rust@v1.0.1/assets/hero.svg" alt="All Trading API" width="100%">
</p>

# alltradingapi

Rust client for the [All Trading API](https://alltradingapi.com) — candles,
assets, saved candles, candle history, chart images and trade result checks for
Quotex. The Rust sibling of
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

Common options: `timeframe` (`5s`…`4h`), `timezone` (`"-3"`, `"UTC"`,
`"Asia/Dhaka"`, …), `hours` (1–24), `count` (1–1000 for saved candles).
Invalid values return a `ValidationError` before any request is sent.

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
6. per-product `ATA_KEY_QUOTEX_QUOTES`, `ATA_KEY_QUOTEX_ASSETS`, etc.

Use `.auth_mode(AuthMode::Query)` if you prefer `?key=` in the URL instead.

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

## Running locally

```
cargo test            # 38 tests, fully offline (loopback fake server)
cargo run --example quickstart
```

The test suite needs no API key and no network: the client tests run against an
in-process loopback HTTP server in [`tests/common`](tests/common/mod.rs).

## More examples

See the [examples/](examples/) folder: quickstart, candle history with a
sparkline, and chart images with a concurrent scan.

## License & disclaimer

MIT — see [LICENSE](LICENSE). © 2026 All Trading API.

Independent, unofficial API. Not affiliated with, endorsed by, or connected to
Quotex. Trading involves substantial risk. This SDK provides market data only —
it cannot place trades and is not financial advice.
