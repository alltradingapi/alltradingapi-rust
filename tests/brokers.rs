//! New APIs, Pocket Option / Binolla access, User-Agent and maintenance.

#![allow(clippy::result_large_err)]

mod common;

use std::collections::HashSet;

use alltradingapi::{
    allowed_params_for, is_valid_asset_for, validate_params, validate_params_for, AnalysisOptions,
    AnalyzerVersion, AssetsOptions, BrokerAssetsOptions, BrokerCandleOptions, BrokerName,
    BrokerScanOptions, CandleOptions, Client, ErrorKind, FutureOptions, ParamValue, ResultOptions,
    SavedOptions, ScreenshotOptions, SignalOptions,
};
use common::{FakeServer, RecordedRequest, Reply};

const SIGNAL: &str = r#"{"success": true, "analysis": {"asset": "EURUSD_otc", "trend": {
    "trend": "up",
    "next_candle_prediction": {"direction": "UP", "confidence": 71.5, "reason": "momentum"}}}}"#;
const ANALYZER: &str = r#"{"success": true, "analysis": {"asset_info": {"asset": "EURUSD_otc"},
    "next_candle_prediction": {"direction": "DOWN", "confidence": 64, "reason": "rejection"}}}"#;
const TREND: &str = r#"{"success": true, "asset_info": {"asset": "EURUSD_otc"},
    "executive_summary": {"recommended_trade_direction": "NEUTRAL",
    "directional_conviction_score": 40.2, "headline_note": "range"}}"#;
const BAR: &str = r#"{"time": 1, "open": 1, "high": 1, "low": 1, "close": 1}"#;

fn answer(req: &RecordedRequest) -> Reply {
    match &req.path[4..] {
        "assets" => Reply::json(r#"[{"asset": "EURUSD_otc", "is_open": true}]"#),
        "candles" | "history" => Reply::json(&format!("[{BAR}]")),
        "saved" => Reply::json(&format!(r#"{{"returned_count": 1, "candles": [{BAR}]}}"#)),
        "timeframes" => {
            Reply::json(r#"{"base_period": 5, "timeframes": [{"label": "5s", "seconds": 5}]}"#)
        }
        "ss_pro_v2" => Reply::bytes(200, "image/png", b"\x89PNG".to_vec()),
        "result" => Reply::json(r#"{"success": true, "result": "win"}"#),
        "signal" => Reply::json(SIGNAL),
        "market_trend" => Reply::json(TREND),
        "analyzer" | "analyzer_v4" | "analyzer_v5" | "analyzer_v6" => Reply::json(ANALYZER),
        "future" => Reply::json(
            r#"{"signals": [{"asset": "EURUSD_otc", "entry_time": "06:01", "main_direction": ""}]}"#,
        ),
        "check" => Reply::json(&format!(r#"{{"asset": "EURUSD_otc", "signal": {SIGNAL}}}"#)),
        _ => Reply::status(404, "{}"),
    }
}

fn setup() -> (FakeServer, Client) {
    let server = FakeServer::start(|req, _hit| answer(req));
    let ata = Client::builder()
        .api_key("ap_test")
        .base_url(&server.base_url)
        .build()
        .unwrap();
    (server, ata)
}

fn last(server: &FakeServer) -> RecordedRequest {
    server.last_request().unwrap()
}

fn query(req: &RecordedRequest, name: &str) -> String {
    req.query.get(name).cloned().unwrap_or_default()
}

#[test]
fn both_brokers_offer_the_shared_calls() {
    let (server, ata) = setup();
    for (broker, prefix) in [(ata.pocket(), "po"), (ata.binolla(), "bi")] {
        let at = |call: &str| assert_eq!(last(&server).path, format!("/{prefix}_{call}"));
        let asset = "EURUSD_otc";

        let assets = broker.assets(BrokerAssetsOptions::default()).unwrap();
        assert_eq!(assets[0].symbol(), asset);
        at("assets");
        let options = BrokerCandleOptions {
            hours: Some(2),
            ..Default::default()
        };
        assert_eq!(broker.candles(asset, options.clone()).unwrap().len(), 1);
        at("candles");
        assert_eq!(broker.history(asset, options).unwrap().len(), 1);
        at("history");
        let saved = broker.saved(asset, SavedOptions::default()).unwrap();
        assert_eq!(saved.len(), 1);
        at("saved");
        assert_eq!(broker.timeframes(None).unwrap()[0].seconds(), 5);
        at("timeframes");
        let chart = ScreenshotOptions {
            ema: Some(false),
            channel: Some("mid".into()),
            patterns: Some(true.into()),
            ..Default::default()
        };
        assert_eq!(broker.screenshot(asset, chart).unwrap(), b"\x89PNG");
        at("ss_pro_v2");
        assert_eq!(query(&last(&server), "ema"), "false");
        assert_eq!(query(&last(&server), "channel"), "mid");
        assert_eq!(query(&last(&server), "patterns"), "true");
        let entry = ResultOptions {
            date: Some("2026-12-01".into()),
            ..ResultOptions::new("20:00", "call")
        };
        assert!(broker.result(asset, entry).unwrap().won());
        at("result");
        assert_eq!(query(&last(&server), "date"), "2026-12-01");
        let read = broker.analyzer(asset, AnalysisOptions::default()).unwrap();
        assert_eq!(read.side(), Some("put"));
        at("analyzer_v4");
        let trend = broker.market_trend(asset, AnalysisOptions::default());
        assert_eq!(trend.unwrap().side(), None);
        at("market_trend");
    }
}

#[test]
fn each_broker_uses_its_own_key() {
    let server = FakeServer::start(|req, _hit| answer(req));
    let ata = Client::builder()
        .key("default", "ap_default")
        .key("pocket-quotes", "ap_po")
        .key("binolla-saved", "ap_bi")
        .base_url(&server.base_url)
        .build()
        .unwrap();
    let auth = || last(&server).header("authorization").unwrap().to_string();
    let plain = BrokerCandleOptions::default;
    ata.pocket().candles("EURUSD_otc", plain()).unwrap();
    assert_eq!(auth(), "Bearer ap_po");
    ata.binolla().timeframes(None).unwrap(); // included with the saved-candles key
    assert_eq!(auth(), "Bearer ap_bi");
    ata.binolla().candles("EURUSD_otc", plain()).unwrap();
    assert_eq!(auth(), "Bearer ap_default");
    ata.binolla().timeframes(Some("ap_call")).unwrap();
    assert_eq!(auth(), "Bearer ap_call");
}

#[test]
fn asset_cache_is_kept_per_broker_and_refreshed() {
    let (server, ata) = setup();
    ata.assets(AssetsOptions::default()).unwrap();
    ata.pocket().assets(BrokerAssetsOptions::default()).unwrap();
    ata.pocket().assets(BrokerAssetsOptions::default()).unwrap();
    assert_eq!(server.request_count(), 2);
    let refresh = BrokerAssetsOptions {
        refresh: true,
        ..Default::default()
    };
    ata.pocket().assets(refresh).unwrap();
    ata.pocket().assets(BrokerAssetsOptions::default()).unwrap();
    assert_eq!(server.request_count(), 3);
}

#[test]
fn symbol_and_parameter_rules_differ_per_broker() {
    use BrokerName::{Binolla, Pocket, Quotex};
    assert!(is_valid_asset_for(Pocket, "#AAPL"));
    assert!(is_valid_asset_for(Binolla, "0700.HK_otc"));
    for (broker, asset) in [
        (Quotex, "#AAPL"),
        (Binolla, "#AAPL"),
        (Pocket, "0700.HK_otc"),
        (Pocket, "##AAPL"),
        (Binolla, ".HK"),
    ] {
        let err = validate_params_for(broker, "candles", &[("asset", asset.into())]).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Validation, "{broker:?} {asset}");
    }
    assert_eq!(
        allowed_params_for(Pocket, "candles"),
        ["asset", "hours", "timeframe", "timezone"]
    );
    assert!(allowed_params_for(Binolla, "assets").is_empty());
    for call in ["signal", "future", "check", "analyzer_v6"] {
        assert!(validate_params_for(Pocket, call, &[]).is_err());
    }
}

#[test]
fn broker_scan_keeps_failures_per_asset() {
    let (server, ata) = setup();
    let found = ata
        .pocket()
        .scan(&["#AAPL", "bad symbol"], BrokerScanOptions::default());
    assert_eq!(found["#AAPL"].as_ref().unwrap().len(), 1);
    assert!(found["bad symbol"].is_err());
    assert_eq!(query(&last(&server), "asset"), "#AAPL"); // '#' survives URL encoding
    assert!(last(&server).raw_query.contains("%23AAPL"));
}

#[test]
fn signal_and_analyzers() {
    let (server, ata) = setup();
    let signal = ata.signal("EURUSD_otc", SignalOptions::default()).unwrap();
    assert!(signal.success());
    assert_eq!(signal.asset(), "EURUSD_otc");
    assert_eq!(signal.direction(), "UP");
    assert_eq!(signal.side(), Some("call"));
    assert_eq!(signal.confidence(), 71.5);
    assert_eq!(signal.reason(), "momentum");
    assert_eq!(signal.message(), "");

    for (version, path) in [
        (AnalyzerVersion::V3, "/qx_analyzer"),
        (AnalyzerVersion::default(), "/qx_analyzer_v4"),
        (AnalyzerVersion::V5, "/qx_analyzer_v5"),
        (AnalyzerVersion::V6, "/qx_analyzer_v6"),
    ] {
        let read = ata.analyzer("EURUSD_otc", version, AnalysisOptions::default());
        assert_eq!(read.unwrap().asset(), "EURUSD_otc");
        assert_eq!(last(&server).path, path);
    }
    let hours = AnalysisOptions {
        hours: Some(2),
        ..Default::default()
    };
    let err = ata.analyzer("EURUSD_otc", AnalyzerVersion::V3, hours);
    assert_eq!(err.unwrap_err().kind, ErrorKind::Validation);

    let options = AnalysisOptions {
        backtest: Some(false),
        check_open: Some(true),
        timeframes: Some("1m, 5m".into()),
        ..Default::default()
    };
    let trend = ata.market_trend("EURUSD_otc", options).unwrap();
    assert_eq!(trend.direction(), "NEUTRAL");
    assert_eq!(trend.confidence(), 40.2);
    assert_eq!(trend.reason(), "range");
    let sent = last(&server);
    assert_eq!(query(&sent, "backtest"), "false"); // on by default, so false is sent
    assert_eq!(query(&sent, "check_open"), "true");
    assert_eq!(query(&sent, "timeframes"), "1m,5m");
}

#[test]
fn closed_asset_is_not_an_error() {
    let server = FakeServer::start(|_req, _hit| {
        Reply::json(r#"{"success": false, "message": "Asset is currently closed"}"#)
    });
    let ata = Client::builder()
        .api_key("ap_test")
        .base_url(&server.base_url)
        .build()
        .unwrap();
    let read = ata.signal("EURUSD_otc", SignalOptions::default()).unwrap();
    assert!(!read.success());
    assert_eq!(read.message(), "Asset is currently closed");
    assert_eq!((read.side(), read.confidence()), (None, 0.0));
}

#[test]
fn future_signals() {
    let (server, ata) = setup();
    let window = FutureOptions {
        assets: vec!["EURUSD_otc".into(), "USDBDT_otc".into()],
        min_percentage: Some(62.5),
        remove_duplicate: Some(false),
        ..FutureOptions::new("06:00", "08:00")
    };
    let found = ata.future(window.clone()).unwrap();
    assert!(found.success());
    assert_eq!(found.signals()[0].entry_time(), "06:01");
    let sent = last(&server);
    assert_eq!(query(&sent, "asset"), "EURUSD_otc,USDBDT_otc");
    assert_eq!(query(&sent, "min_percentage"), "62.5");
    assert_eq!(query(&sent, "removeduplicate"), "off");

    let too_many = FutureOptions {
        assets: vec!["EURUSD_otc".into(); 21],
        ..window
    };
    assert_eq!(
        ata.future(too_many).unwrap_err().kind,
        ErrorKind::Validation
    );

    let payload = r#"[{"error": "Start time cannot be after end time"}]"#;
    let failed = alltradingapi::FutureSignals::from_payload(serde_json::from_str(payload).unwrap());
    assert!(!failed.success());
    assert!(failed.error().starts_with("Start time"));
    assert!(failed.signals().is_empty());
}

#[test]
fn image_check_posts_the_bytes() {
    let (server, ata) = setup();
    let image = [0x89u8, b'P', 0, 255];
    let found = ata.check(&image, None).unwrap();
    assert_eq!(found.asset(), "EURUSD_otc");
    assert_eq!(found.signal().unwrap().side(), Some("call"));
    let sent = last(&server);
    assert_eq!(
        (sent.method.as_str(), sent.path.as_str()),
        ("POST", "/qx_check")
    );
    assert_eq!(sent.body, image);
    assert_eq!(sent.header("authorization"), Some("Bearer ap_test"));

    assert_eq!(
        ata.check(&[], None).unwrap_err().kind,
        ErrorKind::Validation
    );
    let huge = vec![0u8; 20 * 1024 * 1024 + 1];
    assert_eq!(
        ata.check(&huge, None).unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(server.request_count(), 1);
}

#[test]
fn screenshot_options_are_validated() {
    let check = |name: &str, value: ParamValue| {
        validate_params(
            "screenshot",
            &[("asset", "EURUSD_otc".into()), (name, value)],
        )
    };
    assert_eq!(check("zzf", 0.05.into()).unwrap()[1].1, "0.05");
    assert_eq!(check("zz_deviation", 3.into()).unwrap()[1].1, "3");
    for (name, value) in [
        ("channel", ParamValue::from("low")),
        ("snr", "new".into()),
        ("zzf", 0.5.into()),
        ("zzf", f64::NAN.into()),
        ("theme", "a b".into()),
        ("ema", "no".into()),
    ] {
        assert_eq!(
            check(name, value).unwrap_err().kind,
            ErrorKind::Validation,
            "{name}"
        );
    }
}

#[test]
fn every_request_sends_a_browser_user_agent() {
    let (server, ata) = setup();
    for _ in 0..15 {
        ata.candles("EURUSD_otc", CandleOptions::default()).unwrap();
    }
    ata.check(b"png", None).unwrap();
    let mut seen = HashSet::new();
    for req in server.requests() {
        let agent = req.header("user-agent").unwrap().to_string();
        assert!(agent.starts_with("Mozilla/5.0 ("), "{agent}");
        assert!(!agent.contains("alltradingapi") && !agent.contains("ureq"));
        seen.insert(agent);
    }
    assert!(seen.len() > 1, "the User-Agent never changed");
}

#[test]
fn a_fixed_user_agent_can_be_set() {
    let server = FakeServer::start(|req, _hit| answer(req));
    let ata = Client::builder()
        .api_key("ap_test")
        .base_url(&server.base_url)
        .user_agent("my-app/1.0")
        .build()
        .unwrap();
    ata.candles("EURUSD_otc", CandleOptions::default()).unwrap();
    assert_eq!(last(&server).header("user-agent"), Some("my-app/1.0"));
}

#[test]
fn maintenance_is_reported_without_retrying() {
    let server = FakeServer::start(|_req, _hit| {
        Reply::status(
            503,
            r#"{"error": "Under maintenance.", "maintenance": true}"#,
        )
        .with_header("Retry-After", "600")
    });
    let ata = Client::builder()
        .api_key("ap_test")
        .base_url(&server.base_url)
        .max_retries(3)
        .build()
        .unwrap();
    let err = ata
        .candles("EURUSD_otc", CandleOptions::default())
        .unwrap_err();
    assert!(err.is_maintenance());
    assert_eq!(err.kind, ErrorKind::Server);
    assert_eq!(err.retry_after, Some(600.0));
    assert_eq!(server.request_count(), 1);
}

#[test]
fn unusable_request_maps_to_validation() {
    let server =
        FakeServer::start(|_req, _hit| Reply::status(422, r#"{"error": "no such asset"}"#));
    let ata = Client::builder()
        .api_key("ap_test")
        .base_url(&server.base_url)
        .build()
        .unwrap();
    let err = ata
        .signal("EURUSD_otc", SignalOptions::default())
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(!err.is_maintenance());
}
