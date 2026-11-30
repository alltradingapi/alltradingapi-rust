//! Error mapping, URL redaction and version helper tests (no network).

use std::collections::HashMap;

use alltradingapi::{
    compare_versions, error_from_response, is_outdated, is_valid_asset, is_valid_time,
    parse_version, redact_url, ErrorKind,
};

#[test]
fn error_from_response_maps_statuses() {
    let empty = HashMap::new();
    assert_eq!(
        error_from_response(400, b"{}", "http://x/y", &empty).kind,
        ErrorKind::Validation
    );
    assert_eq!(
        error_from_response(401, b"{}", "http://x/y", &empty).kind,
        ErrorKind::Authentication
    );
    assert_eq!(
        error_from_response(403, b"{}", "http://x/y", &empty).kind,
        ErrorKind::PermissionDenied
    );
    assert_eq!(
        error_from_response(404, b"{}", "http://x/y", &empty).kind,
        ErrorKind::NotFound
    );
    assert_eq!(
        error_from_response(502, b"{}", "http://x/y", &empty).kind,
        ErrorKind::Upstream
    );
    assert_eq!(
        error_from_response(500, b"{}", "http://x/y", &empty).kind,
        ErrorKind::Server
    );
}

#[test]
fn rate_limit_error_parses_retry_after() {
    let mut headers = HashMap::new();
    headers.insert("Retry-After".to_string(), "7".to_string());
    let err = error_from_response(429, b"{}", "http://x/y", &headers);
    assert_eq!(err.kind, ErrorKind::RateLimit);
    assert_eq!(err.retry_after, Some(7.0));
}

#[test]
fn server_text_is_appended_to_the_hint() {
    let empty = HashMap::new();
    let err = error_from_response(
        400,
        br#"{"error":"That parameter is not available on this API."}"#,
        "http://x/y",
        &empty,
    );
    assert!(err
        .message
        .contains("server: That parameter is not available"));
    assert_eq!(
        err.payload().get("error").and_then(|v| v.as_str()),
        Some("That parameter is not available on this API.")
    );
}

#[test]
fn redact_url_hides_secrets() {
    assert_eq!(
        redact_url(Some("https://x/qx_candles?key=ap_secret&asset=EURUSD")).as_deref(),
        Some("https://x/qx_candles?key=***&asset=EURUSD")
    );
    assert_eq!(
        redact_url(Some("https://x/y?token=abc123&a=1")).as_deref(),
        Some("https://x/y?token=***&a=1")
    );
    assert_eq!(
        redact_url(Some("Authorization: Bearer ap_abc123")).as_deref(),
        Some("Authorization: Bearer ***")
    );
    assert_eq!(redact_url(None), None);
}

#[test]
fn error_to_dict_is_json_serialisable() {
    let empty = HashMap::new();
    let err = error_from_response(429, b"{}", "https://x/qx_candles?key=ap_secret", &empty);
    let dict = err.to_dict();
    assert_eq!(
        dict.get("error").and_then(|v| v.as_str()),
        Some("rate_limited")
    );
    // The URL stored in the error must be redacted.
    assert_eq!(
        dict.get("url").and_then(|v| v.as_str()),
        Some("https://x/qx_candles?key=***")
    );
}

#[test]
fn version_parsing_and_comparison() {
    assert_eq!(parse_version("1.2.3").unwrap(), (1, 2, 3));
    assert_eq!(parse_version("v2.0.0-rc1").unwrap(), (2, 0, 0));
    assert_eq!(compare_versions("1.0.0", "1.0.1"), -1);
    assert_eq!(compare_versions("1.2.0", "1.2.0"), 0);
    assert_eq!(compare_versions("2.0.0", "1.9.9"), 1);
    assert!(is_outdated("1.0.0", "1.0.1"));
    assert!(!is_outdated("1.0.1", "1.0.0"));
}

#[test]
fn asset_and_time_validators() {
    assert!(is_valid_asset("EURUSD_otc"));
    assert!(is_valid_asset("AUDCAD"));
    assert!(!is_valid_asset("A"));
    assert!(!is_valid_asset("EUR/USD"));
    assert!(is_valid_time("20:00"));
    assert!(is_valid_time("9:30:15"));
    assert!(!is_valid_time("2000"));
}
