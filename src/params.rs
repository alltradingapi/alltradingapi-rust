//! Declarative endpoint parameter validation.
//!
//! The live server rejects ANY undocumented query parameter with HTTP 400
//! ("That parameter is not available on this API."). To save a round trip and
//! give better errors, this module declares, per endpoint, exactly which params
//! are allowed, their types, ranges, enums and defaults — and validates /
//! serialises them *before* the request is made.

use crate::brokers::BrokerName;
use crate::config::{ASSET_PATTERN, BINOLLA_ASSET_PATTERN, POCKET_ASSET_PATTERN, TIMEFRAME_LABELS};
use crate::errors::Error;
use crate::utils::{coerce_bool_str, is_valid_asset_for, is_valid_date, is_valid_time};

/// A caller-supplied parameter value, before validation and serialisation.
#[derive(Clone, Debug, PartialEq)]
pub enum ParamValue {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    /// Omitted entirely from the query string.
    Null,
}

impl From<&str> for ParamValue {
    fn from(v: &str) -> Self {
        ParamValue::Str(v.to_string())
    }
}
impl From<String> for ParamValue {
    fn from(v: String) -> Self {
        ParamValue::Str(v)
    }
}
impl From<i64> for ParamValue {
    fn from(v: i64) -> Self {
        ParamValue::Int(v)
    }
}
impl From<f64> for ParamValue {
    fn from(v: f64) -> Self {
        ParamValue::Float(v)
    }
}
impl From<bool> for ParamValue {
    fn from(v: bool) -> Self {
        ParamValue::Bool(v)
    }
}
impl<T: Into<ParamValue>> From<Option<T>> for ParamValue {
    fn from(v: Option<T>) -> Self {
        match v {
            Some(inner) => inner.into(),
            None => ParamValue::Null,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ParamKind {
    Str,
    Int,
    Float,
    Bool,
    /// May be on by default at the server, so `false` is sent too.
    Switch,
    /// Sent as `on` / `off`.
    OnOff,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Transform {
    None,
    Asset,
    /// One asset or a comma-separated list of up to 20.
    AssetList,
    Time,
    Date,
    /// Comma-separated timeframes.
    Timeframes,
    Theme,
}

struct Rule {
    name: &'static str,
    kind: ParamKind,
    required: bool,
    choices: Option<&'static [&'static str]>,
    min_value: Option<f64>,
    max_value: Option<f64>,
    transform: Transform,
}

const fn rule(name: &'static str, kind: ParamKind) -> Rule {
    Rule {
        name,
        kind,
        required: false,
        choices: None,
        min_value: None,
        max_value: None,
        transform: Transform::None,
    }
}

// ---------------------------------------------------------------------------
// Per-endpoint parameter tables (exactly the documented sets — nothing more)
// ---------------------------------------------------------------------------
fn candle_params() -> Vec<Rule> {
    vec![
        Rule {
            required: true,
            transform: Transform::Asset,
            ..rule("asset", ParamKind::Str)
        },
        Rule {
            min_value: Some(0.0),
            max_value: Some(99.0),
            ..rule("account", ParamKind::Int)
        },
        Rule {
            min_value: Some(1.0),
            max_value: Some(24.0),
            ..rule("hours", ParamKind::Int)
        },
        Rule {
            choices: Some(TIMEFRAME_LABELS),
            ..rule("timeframe", ParamKind::Str)
        },
        rule("timezone", ParamKind::Str),
        Rule {
            min_value: Some(0.0),
            max_value: Some(604800.0),
            ..rule("offset", ParamKind::Int)
        },
        Rule {
            min_value: Some(1.0),
            max_value: Some(4102444800.0),
            ..rule("timestamp", ParamKind::Int)
        },
        Rule {
            min_value: Some(1.0),
            max_value: Some(30.0),
            ..rule("timeout", ParamKind::Int)
        },
        rule("verbose_logging", ParamKind::Bool),
        Rule {
            min_value: Some(1.0),
            max_value: Some(86400.0),
            ..rule("period", ParamKind::Int)
        },
    ]
}

const fn choice(name: &'static str, kind: ParamKind, choices: &'static [&'static str]) -> Rule {
    Rule {
        choices: Some(choices),
        ..rule(name, kind)
    }
}

const fn ranged(name: &'static str, kind: ParamKind, min: f64, max: f64) -> Rule {
    Rule {
        min_value: Some(min),
        max_value: Some(max),
        ..rule(name, kind)
    }
}

/// Next-candle signal and analyzer v3: the three basic parameters.
fn basic_params() -> Vec<Rule> {
    vec![
        Rule {
            required: true,
            transform: Transform::Asset,
            ..rule("asset", ParamKind::Str)
        },
        choice("timeframe", ParamKind::Str, TIMEFRAME_LABELS),
        rule("timezone", ParamKind::Str),
    ]
}

/// Parameters shared by analyzer v4/v5/v6 and market trend.
fn deep_params(low_count: f64, high_count: f64) -> Vec<Rule> {
    let mut rules = basic_params();
    rules.extend([
        Rule {
            transform: Transform::Timeframes,
            ..rule("timeframes", ParamKind::Str)
        },
        choice("market_type", ParamKind::Str, &["auto", "otc", "real"]),
        ranged("hours", ParamKind::Int, 1.0, 24.0),
        ranged("count", ParamKind::Int, low_count, high_count),
        rule("backtest", ParamKind::Switch),
        ranged("backtest_bars", ParamKind::Int, 20.0, 500.0),
        rule("all_strategies", ParamKind::Switch),
        rule("check_open", ParamKind::Switch),
    ]);
    rules
}

/// The table of `endpoint` for `broker`; Pocket Option and Binolla take fewer
/// parameters on some calls and do not have the Quotex-only ones.
fn broker_params(broker: BrokerName, endpoint: &str) -> Option<Vec<Rule>> {
    let mut rules = endpoint_params(endpoint)?;
    if broker == BrokerName::Quotex {
        return Some(rules);
    }
    match endpoint {
        "signal" | "future" | "check" | "analyzer_v3" | "analyzer_v5" | "analyzer_v6" => {
            return None
        }
        "assets" => rules.clear(),
        "candles" | "history" => {
            rules.retain(|r| matches!(r.name, "asset" | "hours" | "timeframe" | "timezone"))
        }
        _ => {}
    }
    Some(rules)
}

fn endpoint_params(endpoint: &str) -> Option<Vec<Rule>> {
    Some(match endpoint {
        "assets" => vec![Rule {
            min_value: Some(0.0),
            max_value: Some(99.0),
            ..rule("account", ParamKind::Int)
        }],
        "candles" | "history" => candle_params(),
        "saved" => vec![
            Rule {
                required: true,
                transform: Transform::Asset,
                ..rule("asset", ParamKind::Str)
            },
            Rule {
                choices: Some(TIMEFRAME_LABELS),
                ..rule("timeframe", ParamKind::Str)
            },
            rule("timezone", ParamKind::Str),
            Rule {
                min_value: Some(1.0),
                max_value: Some(1000.0),
                ..rule("count", ParamKind::Int)
            },
            rule("raw", ParamKind::Bool),
            rule("nocache", ParamKind::Bool),
        ],
        "screenshot" => vec![
            Rule {
                required: true,
                transform: Transform::Asset,
                ..rule("asset", ParamKind::Str)
            },
            Rule {
                choices: Some(TIMEFRAME_LABELS),
                ..rule("timeframe", ParamKind::Str)
            },
            rule("timezone", ParamKind::Str),
            Rule {
                transform: Transform::Time,
                ..rule("time", ParamKind::Str)
            },
            rule("result", ParamKind::Str),
            rule("names", ParamKind::Str),
            Rule {
                transform: Transform::Theme,
                ..rule("theme", ParamKind::Str)
            },
            rule("ema", ParamKind::Switch),
            ranged("ema_period", ParamKind::Int, 2.0, 200.0),
            choice("channel", ParamKind::Switch, &["mid"]),
            choice("snr", ParamKind::Str, &["old", "all"]),
            choice("patterns", ParamKind::Switch, &["all"]),
            rule("pattern", ParamKind::Str),
            rule("ptarget", ParamKind::Switch),
            rule("zigzag", ParamKind::Switch),
            ranged("zz_depth", ParamKind::Int, 1.0, 100.0),
            ranged("zz_deviation", ParamKind::Float, 0.0, 100.0),
            ranged("zz_backstep", ParamKind::Int, 0.0, 50.0),
            ranged("zzf", ParamKind::Float, 0.01, 0.2),
        ],
        "timeframes" | "check" => Vec::new(),
        "signal" | "analyzer_v3" => basic_params(),
        "analyzer_v4" | "analyzer_v5" | "analyzer_v6" => deep_params(50.0, 2000.0),
        "market_trend" => deep_params(60.0, 1500.0),
        "future" => vec![
            Rule {
                required: true,
                transform: Transform::Time,
                ..rule("start_time", ParamKind::Str)
            },
            Rule {
                required: true,
                transform: Transform::Time,
                ..rule("end_time", ParamKind::Str)
            },
            Rule {
                transform: Transform::AssetList,
                ..rule("asset", ParamKind::Str)
            },
            rule("timezone", ParamKind::Str),
            choice("timeframe", ParamKind::Str, TIMEFRAME_LABELS),
            ranged("days", ParamKind::Int, 1.0, 30.0),
            choice("mode", ParamKind::Str, &["blackout", "flow", "normal"]),
            ranged("min_percentage", ParamKind::Float, 0.0, 100.0),
            ranged("filter", ParamKind::Int, 1.0, 2.0),
            ranged("separate", ParamKind::Int, 0.0, 1.0),
            choice("data_type", ParamKind::Str, &["today", "preday", "preday2"]),
            Rule {
                transform: Transform::Date,
                ..rule("start_date", ParamKind::Str)
            },
            Rule {
                transform: Transform::Date,
                ..rule("end_date", ParamKind::Str)
            },
            ranged("adb_percentage", ParamKind::Float, 0.0, 100.0),
            rule("advancebacktest", ParamKind::OnOff),
            rule("removeduplicate", ParamKind::OnOff),
        ],
        "result" => vec![
            Rule {
                required: true,
                transform: Transform::Asset,
                ..rule("asset", ParamKind::Str)
            },
            Rule {
                transform: Transform::Date,
                ..rule("date", ParamKind::Str)
            },
            Rule {
                required: true,
                transform: Transform::Time,
                ..rule("time", ParamKind::Str)
            },
            Rule {
                choices: Some(TIMEFRAME_LABELS),
                ..rule("timeframe", ParamKind::Str)
            },
            rule("timezone", ParamKind::Str),
            Rule {
                required: true,
                choices: Some(&["call", "put"]),
                ..rule("direction", ParamKind::Str)
            },
            Rule {
                min_value: Some(0.0),
                max_value: Some(2.0),
                ..rule("mtg", ParamKind::Int)
            },
        ],
        _ => return None,
    })
}

/// Return the documented parameter names for a Quotex `endpoint`.
pub fn allowed_params(endpoint: &str) -> Vec<String> {
    allowed_params_for(BrokerName::Quotex, endpoint)
}

/// Return the documented parameter names for `endpoint` of `broker`.
pub fn allowed_params_for(broker: BrokerName, endpoint: &str) -> Vec<String> {
    broker_params(broker, endpoint)
        .map(|rules| rules.iter().map(|r| r.name.to_string()).collect())
        .unwrap_or_default()
}

/// Validate and serialise `params` for a Quotex `endpoint`; see
/// [`validate_params_for`].
pub fn validate_params(
    endpoint: &str,
    params: &[(&str, ParamValue)],
) -> Result<Vec<(String, String)>, Error> {
    validate_params_for(BrokerName::Quotex, endpoint, params)
}

/// Validate and serialise `params` for `endpoint` of `broker`.
///
/// Returns an ordered `[(name, value), ...]` list ready for urlencoding.
/// Returns a [`Error`] of kind `Validation` before any network I/O when a
/// parameter is unknown, out of range, an invalid enum, or of the wrong type.
pub fn validate_params_for(
    broker: BrokerName,
    endpoint: &str,
    params: &[(&str, ParamValue)],
) -> Result<Vec<(String, String)>, Error> {
    let table = broker_params(broker, endpoint)
        .ok_or_else(|| Error::validation(format!("Unknown endpoint '{endpoint}'.")))?;
    let names: Vec<&str> = table.iter().map(|r| r.name).collect();

    // Unknown parameters (non-null values only).
    let mut unknown: Vec<&str> = params
        .iter()
        .filter(|(k, v)| !names.contains(k) && *v != ParamValue::Null)
        .map(|(k, _)| *k)
        .collect();
    unknown.sort_unstable();
    unknown.dedup();
    if !unknown.is_empty() {
        let quoted: Vec<String> = unknown.iter().map(|u| format!("'{u}'")).collect();
        let allowed = if names.is_empty() {
            "(none)".to_string()
        } else {
            names.join(", ")
        };
        return Err(Error::validation(format!(
            "Unknown parameter(s) {} for '{endpoint}'. This API validates the exact set of \
             documented parameters; allowed names: {allowed}.",
            quoted.join(", ")
        )));
    }

    let mut out: Vec<(String, String)> = Vec::new();
    for r in &table {
        let value = params
            .iter()
            .find(|(k, _)| *k == r.name)
            .map(|(_, v)| v)
            .unwrap_or(&ParamValue::Null);

        if matches!(value, ParamValue::Null) {
            if r.required {
                return Err(Error::validation(format!(
                    "Missing required parameter '{}' for '{endpoint}'.",
                    r.name
                )));
            }
            continue;
        }

        // The server rejects `param=false` with a 400; false is its default.
        if r.kind == ParamKind::Bool {
            if let ParamValue::Bool(false) = value {
                continue;
            }
        }

        out.push((r.name.to_string(), serialize(r, value, broker)?));
    }
    Ok(out)
}

fn serialize(r: &Rule, value: &ParamValue, broker: BrokerName) -> Result<String, Error> {
    match r.kind {
        ParamKind::Bool => match value {
            ParamValue::Bool(b) => Ok(coerce_bool_str(*b).to_string()),
            other => Err(Error::validation(format!(
                "Parameter '{}' expects a boolean (true/false); got {}.",
                r.name,
                debug_value(other)
            ))),
        },
        ParamKind::Int => match value {
            ParamValue::Int(n) => {
                check_range(r, *n as f64)?;
                Ok(n.to_string())
            }
            other => Err(Error::validation(format!(
                "Parameter '{}' expects an integer; got {}.",
                r.name,
                debug_value(other)
            ))),
        },
        ParamKind::Float => {
            let number = match value {
                ParamValue::Float(f) => *f,
                ParamValue::Int(n) => *n as f64,
                _ => f64::NAN,
            };
            if !number.is_finite() {
                return Err(Error::validation(format!(
                    "Parameter '{}' expects a number; got {}.",
                    r.name,
                    debug_value(value)
                )));
            }
            check_range(r, number)?;
            Ok(number.to_string())
        }
        ParamKind::Switch | ParamKind::OnOff => match value {
            ParamValue::Bool(b) if r.kind == ParamKind::OnOff => {
                Ok(if *b { "on" } else { "off" }.to_string())
            }
            ParamValue::Bool(b) => Ok(coerce_bool_str(*b).to_string()),
            ParamValue::Str(s) if r.choices.is_some_and(|c| c.contains(&s.as_str())) => {
                Ok(s.clone())
            }
            other => {
                let mut words = vec!["true".to_string(), "false".to_string()];
                words.extend(r.choices.unwrap_or(&[]).iter().map(|c| format!("\"{c}\"")));
                Err(Error::validation(format!(
                    "Parameter '{}' expects {}; got {}.",
                    r.name,
                    words.join(" or "),
                    debug_value(other)
                )))
            }
        },
        ParamKind::Str => {
            let text = match value {
                ParamValue::Str(s) => s.clone(),
                other => {
                    return Err(Error::validation(format!(
                        "Parameter '{}' expects a string; got {}.",
                        r.name,
                        debug_value(other)
                    )))
                }
            };
            let transformed = apply_transform(r.transform, &text, broker)?;
            if let Some(choices) = r.choices {
                if !choices.contains(&transformed.as_str()) {
                    return Err(Error::validation(format!(
                        "Invalid {} '{}'. Valid values: {}.",
                        r.name,
                        transformed,
                        choices.join(", ")
                    )));
                }
            }
            Ok(transformed)
        }
    }
}

fn valid_asset(value: &str, broker: BrokerName) -> Result<String, Error> {
    let trimmed = value.trim();
    if !is_valid_asset_for(broker, trimmed) {
        let pattern = match broker {
            BrokerName::Quotex => ASSET_PATTERN,
            BrokerName::Pocket => POCKET_ASSET_PATTERN,
            BrokerName::Binolla => BINOLLA_ASSET_PATTERN,
        };
        return Err(Error::validation(format!(
            "Invalid asset '{value}'. Asset symbols look like 'EURUSD_otc' or 'AUDCAD' \
             and must match {pattern}."
        )));
    }
    Ok(trimmed.to_string())
}

fn valid_timeframe(value: &str) -> Result<String, Error> {
    let lowered = value.trim().to_ascii_lowercase();
    if !TIMEFRAME_LABELS.contains(&lowered.as_str()) {
        return Err(Error::validation(format!(
            "Invalid timeframe '{value}'. Valid timeframes: {}.",
            TIMEFRAME_LABELS.join(", ")
        )));
    }
    Ok(lowered)
}

/// The non-empty, trimmed parts of a comma-separated value.
fn split_list(value: &str) -> Vec<&str> {
    value
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect()
}

fn apply_transform(transform: Transform, value: &str, broker: BrokerName) -> Result<String, Error> {
    match transform {
        Transform::None => Ok(value.to_string()),
        Transform::Asset => valid_asset(value, broker),
        Transform::AssetList => {
            let parts = split_list(value);
            if !(1..=20).contains(&parts.len()) {
                return Err(Error::validation(format!(
                    "Parameter 'asset' takes 1 to 20 assets; got {}.",
                    parts.len()
                )));
            }
            let assets: Result<Vec<_>, _> = parts.iter().map(|p| valid_asset(p, broker)).collect();
            Ok(assets?.join(","))
        }
        Transform::Time => {
            if !is_valid_time(value) {
                return Err(Error::validation(format!(
                    "Invalid time '{value}'. Expected 'HH:MM' or 'HH:MM:SS'."
                )));
            }
            Ok(value.trim().to_string())
        }
        Transform::Date => {
            if !is_valid_date(value) {
                return Err(Error::validation(format!(
                    "Invalid date '{value}'. Expected 'YYYY-MM-DD'."
                )));
            }
            Ok(value.trim().to_string())
        }
        Transform::Timeframes => {
            let labels: Result<Vec<_>, _> =
                split_list(value).into_iter().map(valid_timeframe).collect();
            let labels = labels?;
            if labels.is_empty() {
                return Err(Error::validation(
                    "timeframes must be a non-empty comma-separated list.",
                ));
            }
            Ok(labels.join(","))
        }
        Transform::Theme => {
            let name = value.trim().to_ascii_lowercase();
            let valid = (1..=20).contains(&name.len())
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !valid {
                return Err(Error::validation(format!(
                    "Invalid theme '{value}'. Themes look like '1' or '6'."
                )));
            }
            Ok(name)
        }
    }
}

fn check_range(r: &Rule, num: f64) -> Result<(), Error> {
    if let Some(min) = r.min_value {
        if num < min {
            return Err(Error::validation(format!(
                "Parameter '{}' must be >= {min}; got {num}.",
                r.name
            )));
        }
    }
    if let Some(max) = r.max_value {
        if num > max {
            return Err(Error::validation(format!(
                "Parameter '{}' must be <= {max}; got {num}.",
                r.name
            )));
        }
    }
    Ok(())
}

fn debug_value(value: &ParamValue) -> String {
    match value {
        ParamValue::Str(s) => format!("\"{s}\""),
        ParamValue::Int(n) => n.to_string(),
        ParamValue::Float(f) => f.to_string(),
        ParamValue::Bool(b) => b.to_string(),
        ParamValue::Null => "null".to_string(),
    }
}
