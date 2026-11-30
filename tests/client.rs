//! End-to-end client tests against a loopback fake server (no real network).

mod common;

use alltradingapi::{
    AuthMode, CandleOptions, Client, ErrorKind, ResultOptions, SavedOptions, ScreenshotOptions,
};
use common::{FakeServer, Reply};

fn client_for(server: &FakeServer) -> Client {
    Client::builder()
        .api_key("ap_test")
        .base_url(&server.base_url)
        .backoff_factor(0.0) // keep retries instant in tests
        .build()
        .expect("client builds")
}

#[test]
fn candles_round_trip_and_bearer_auth() {
    let server = FakeServer::start(|_req, _hit| {
        Reply::json(
            r#"[
                {"time": 1700000000, "open": 1.0, "high": 1.2, "low": 0.9, "close": 1.1, "asset": "EURUSD_otc"},
                {"time": 1700000060, "open": 1.1, "high": 1.3, "low": 1.0, "close": 1.25, "asset": "EURUSD_otc"}
            ]"#,
        )
    });
    let ata = client_for(&server);

    let candles = ata
        .candles(
            "EURUSD_otc",
            CandleOptions {
                hours: Some(2),
                timeframe: Some("1m".into()),
                ..Default::default()
            },
        )
        .expect("candles ok");

    assert_eq!(candles.len(), 2);
    assert_eq!(candles[1].close(), 1.25);

    let req = server.last_request().unwrap();
    assert_eq!(req.method, "GET");
    assert_eq!(req.path, "/qx_candles");
    assert_eq!(
        req.query.get("asset").map(|s| s.as_str()),
        Some("EURUSD_otc")
    );
    assert_eq!(req.query.get("hours").map(|s| s.as_str()), Some("2"));
    assert_eq!(req.query.get("timeframe").map(|s| s.as_str()), Some("1m"));
    // Bearer auth by default; no key leaks into the query string.
    assert_eq!(req.header("authorization"), Some("Bearer ap_test"));
    assert!(!req.query.contains_key("key"));
}

#[test]
fn query_auth_mode_puts_key_in_url() {
    let server = FakeServer::start(|_req, _hit| Reply::json("[]"));
    let ata = Client::builder()
        .api_key("ap_test")
        .base_url(&server.base_url)
        .auth_mode(AuthMode::Query)
        .build()
        .unwrap();

    ata.candles("EURUSD_otc", CandleOptions::default()).unwrap();
    let req = server.last_request().unwrap();
    assert_eq!(req.query.get("key").map(|s| s.as_str()), Some("ap_test"));
    assert!(req.header("authorization").is_none());
}

#[test]
fn assets_only_open_filters_and_caches() {
    let server = FakeServer::start(|_req, _hit| {
        Reply::json(
            r#"[
                {"asset_id": 1, "asset": "EURUSD_otc", "is_open": true, "payout": 80},
                {"asset_id": 2, "asset": "GBPUSD", "is_open": false, "payout": 70}
            ]"#,
        )
    });
    let ata = client_for(&server);

    let open = ata
        .assets(alltradingapi::AssetsOptions {
            only_open: true,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].symbol(), "EURUSD_otc");

    // A second call is served from cache: still one server hit.
    let all = ata.assets(alltradingapi::AssetsOptions::default()).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(server.request_count(), 1);

    // refresh=true forces a new request.
    let _ = ata
        .assets(alltradingapi::AssetsOptions {
            refresh: true,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(server.request_count(), 2);
}

#[test]
fn screenshot_returns_png_bytes() {
    let png_magic = vec![0x89u8, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3];
    let bytes_for_reply = png_magic.clone();
    let server = FakeServer::start(move |_req, _hit| {
        Reply::bytes(200, "image/png", bytes_for_reply.clone())
    });
    let ata = client_for(&server);

    let png = ata
        .screenshot("EURUSD_otc", ScreenshotOptions::default())
        .unwrap();
    assert_eq!(png, png_magic);
}

#[test]
fn screenshot_rejects_non_image() {
    let server = FakeServer::start(|_req, _hit| Reply::status(200, r#"{"error":"bad asset"}"#));
    let ata = client_for(&server);
    let err = ata
        .screenshot("EURUSD_otc", ScreenshotOptions::default())
        .unwrap_err();
    assert!(err.message.contains("Expected an image"));
}

#[test]
fn result_parses_outcome() {
    let server = FakeServer::start(|_req, _hit| {
        Reply::json(
            r#"{"success": true, "asset": "EURUSD_otc", "direction": "call", "result": "win", "mtg": 1}"#,
        )
    });
    let ata = client_for(&server);
    let outcome = ata
        .result("EURUSD_otc", ResultOptions::new("20:00", "call"))
        .unwrap();
    assert!(outcome.won());
    assert_eq!(outcome.result().map(|o| o.as_str()), Some("win"));
}

#[test]
fn saved_round_trip() {
    let server = FakeServer::start(|_req, _hit| {
        Reply::json(
            r#"{"asset": "EURUSD_otc", "timeframe": "1m", "returned_count": 1, "candles": [{"time": 1, "open": 1.0, "high": 1.0, "low": 1.0, "close": 1.0}]}"#,
        )
    });
    let ata = client_for(&server);
    let saved = ata
        .saved(
            "EURUSD_otc",
            SavedOptions {
                count: Some(1),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(saved.returned_count(), 1);
    assert_eq!(saved.len(), 1);
}

#[test]
fn rate_limit_is_retried_then_succeeds() {
    let server = FakeServer::start(|_req, hit| {
        if hit == 0 {
            Reply::status(429, r#"{"error":"slow down"}"#).with_header("Retry-After", "0")
        } else {
            Reply::json("[]")
        }
    });
    let ata = client_for(&server);
    let candles = ata.candles("EURUSD_otc", CandleOptions::default()).unwrap();
    assert_eq!(candles.len(), 0);
    assert_eq!(server.request_count(), 2); // one 429, one success
}

#[test]
fn error_statuses_map_to_typed_errors() {
    let cases = [
        (401u16, ErrorKind::Authentication),
        (403, ErrorKind::PermissionDenied),
        (404, ErrorKind::NotFound),
    ];
    for (status, kind) in cases {
        let server =
            FakeServer::start(move |_req, _hit| Reply::status(status, r#"{"error":"nope"}"#));
        let ata = client_for(&server);
        let err = ata
            .candles("EURUSD_otc", CandleOptions::default())
            .unwrap_err();
        assert_eq!(err.kind, kind, "status {status} should map to {kind:?}");
        assert_eq!(err.status(), Some(status));
    }
}

#[test]
fn missing_key_fails_before_any_request() {
    // No api_key and the env var is not relied upon here; point at a dead URL.
    let ata = Client::builder()
        .base_url("http://127.0.0.1:0")
        .build()
        .unwrap();
    // Remove any ambient env key for the duration of this check.
    let saved = std::env::var("ATA_API_KEY").ok();
    std::env::remove_var("ATA_API_KEY");
    let err = ata
        .candles("EURUSD_otc", CandleOptions::default())
        .unwrap_err();
    if let Some(v) = saved {
        std::env::set_var("ATA_API_KEY", v);
    }
    assert_eq!(err.kind, ErrorKind::Authentication);
    assert!(err.message.contains("No API key available"));
}

#[test]
fn scan_fans_out_over_symbols() {
    let server = FakeServer::start(|req, _hit| {
        let asset = req.query.get("asset").cloned().unwrap_or_default();
        Reply::json(&format!(
            r#"[{{"time": 1, "open": 1.0, "high": 1.0, "low": 1.0, "close": 1.0, "asset": "{asset}"}}]"#
        ))
    });
    let ata = client_for(&server);

    let results = ata.scan(
        &["EURUSD_otc", "GBPUSD_otc", "AUDCAD_otc"],
        alltradingapi::ScanOptions {
            concurrency: Some(3),
            ..Default::default()
        },
    );
    assert_eq!(results.len(), 3);
    for symbol in ["EURUSD_otc", "GBPUSD_otc", "AUDCAD_otc"] {
        let candles = results.get(symbol).unwrap().as_ref().unwrap();
        assert_eq!(candles.len(), 1);
    }
}

#[test]
fn client_side_validation_runs_before_network() {
    let server = FakeServer::start(|_req, _hit| Reply::json("[]"));
    let ata = client_for(&server);
    // Invalid timeframe is rejected without any request going out.
    let err = ata
        .candles(
            "EURUSD_otc",
            CandleOptions {
                timeframe: Some("7m".into()),
                ..Default::default()
            },
        )
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert_eq!(server.request_count(), 0);
}
