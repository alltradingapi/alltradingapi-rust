//! Parameter validation tests (no network).

use alltradingapi::{allowed_params, validate_params, ErrorKind, ParamValue};

#[test]
fn allowed_params_lists_documented_names() {
    let names = allowed_params("candles");
    assert!(names.contains(&"asset".to_string()));
    assert!(names.contains(&"timeframe".to_string()));
    assert!(names.contains(&"hours".to_string()));
    assert!(allowed_params("nope").is_empty());
}

#[test]
fn valid_candle_params_serialise_in_table_order() {
    let out = validate_params(
        "candles",
        &[
            ("asset", ParamValue::from("EURUSD_otc")),
            ("hours", ParamValue::from(2)),
            ("timeframe", ParamValue::from("1m")),
        ],
    )
    .expect("valid params");
    assert_eq!(out[0], ("asset".to_string(), "EURUSD_otc".to_string()));
    // hours comes before timeframe in the declared table order.
    let names: Vec<&str> = out.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(names, vec!["asset", "hours", "timeframe"]);
}

#[test]
fn unknown_parameter_is_rejected() {
    let err = validate_params(
        "candles",
        &[("asset", "EURUSD_otc".into()), ("bogus", 1.into())],
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(err.message.contains("Unknown parameter"));
    assert!(err.message.contains("'bogus'"));
}

#[test]
fn missing_required_parameter_is_rejected() {
    let err = validate_params("candles", &[("hours", 2.into())]).unwrap_err();
    assert!(err.message.contains("Missing required parameter 'asset'"));
}

#[test]
fn out_of_range_int_is_rejected() {
    let err = validate_params(
        "candles",
        &[("asset", "EURUSD_otc".into()), ("hours", 99.into())],
    )
    .unwrap_err();
    assert!(err.message.contains("must be <= 24"));
}

#[test]
fn invalid_timeframe_enum_is_rejected() {
    let err = validate_params(
        "candles",
        &[("asset", "EURUSD_otc".into()), ("timeframe", "7m".into())],
    )
    .unwrap_err();
    assert!(err.message.contains("Invalid timeframe"));
}

#[test]
fn invalid_asset_symbol_is_rejected() {
    let err = validate_params("candles", &[("asset", "EUR/USD".into())]).unwrap_err();
    assert!(err.message.contains("Invalid asset"));
}

#[test]
fn false_boolean_is_omitted_but_true_is_kept() {
    let out = validate_params(
        "saved",
        &[
            ("asset", "EURUSD_otc".into()),
            ("raw", ParamValue::Bool(false)),
            ("nocache", ParamValue::Bool(true)),
        ],
    )
    .unwrap();
    let names: Vec<&str> = out.iter().map(|(k, _)| k.as_str()).collect();
    assert!(!names.contains(&"raw"));
    assert_eq!(
        out.iter()
            .find(|(k, _)| k == "nocache")
            .map(|(_, v)| v.as_str()),
        Some("true")
    );
}

#[test]
fn null_values_are_omitted() {
    let out = validate_params(
        "candles",
        &[("asset", "EURUSD_otc".into()), ("hours", ParamValue::Null)],
    )
    .unwrap();
    assert_eq!(out.len(), 1);
}

#[test]
fn result_requires_time_and_direction() {
    let err = validate_params("result", &[("asset", "EURUSD_otc".into())]).unwrap_err();
    assert!(err.message.contains("Missing required parameter"));

    let ok = validate_params(
        "result",
        &[
            ("asset", "EURUSD_otc".into()),
            ("time", "20:00".into()),
            ("direction", "call".into()),
        ],
    )
    .unwrap();
    assert_eq!(ok.len(), 3);
}

#[test]
fn direction_enum_is_enforced() {
    let err = validate_params(
        "result",
        &[
            ("asset", "EURUSD_otc".into()),
            ("time", "20:00".into()),
            ("direction", "sideways".into()),
        ],
    )
    .unwrap_err();
    assert!(err.message.contains("Invalid direction"));
}
