//! Declarative endpoint parameter validation.
//!
//! The live server rejects ANY undocumented query parameter with HTTP 400
//! ("That parameter is not available on this API."). To save a round trip and
//! give better errors, this module declares, per endpoint, exactly which params
//! are allowed, their types, ranges, enums and defaults — and validates /
//! serialises them *before* the request is made.

use crate::config::TIMEFRAME_LABELS;
use crate::errors::Error;
use crate::utils::{coerce_bool_str, is_valid_asset, is_valid_time};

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
    Bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
enum Transform {
    None,
    Asset,
    Time,
    Timeframe,
}

struct Rule {
    name: &'static str,
    kind: ParamKind,
    required: bool,
    choices: Option<&'static [&'static str]>,
    min_value: Option<i64>,
    max_value: Option<i64>,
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
            min_value: Some(0),
            max_value: Some(99),
            ..rule("account", ParamKind::Int)
        },
        Rule {
            min_value: Some(1),
            max_value: Some(24),
            ..rule("hours", ParamKind::Int)
        },
        Rule {
            choices: Some(TIMEFRAME_LABELS),
            ..rule("timeframe", ParamKind::Str)
        },
        rule("timezone", ParamKind::Str),
        Rule {
            min_value: Some(0),
            max_value: Some(604800),
            ..rule("offset", ParamKind::Int)
        },
        Rule {
            min_value: Some(1),
            max_value: Some(4102444800),
            ..rule("timestamp", ParamKind::Int)
        },
        Rule {
            min_value: Some(1),
            max_value: Some(30),
            ..rule("timeout", ParamKind::Int)
        },
        rule("verbose_logging", ParamKind::Bool),
        Rule {
            min_value: Some(1),
            max_value: Some(86400),
            ..rule("period", ParamKind::Int)
        },
    ]
}

fn endpoint_params(endpoint: &str) -> Option<Vec<Rule>> {
    Some(match endpoint {
        "assets" => vec![Rule {
            min_value: Some(0),
            max_value: Some(99),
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
                min_value: Some(1),
                max_value: Some(1000),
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
        ],
        "result" => vec![
            Rule {
                required: true,
                transform: Transform::Asset,
                ..rule("asset", ParamKind::Str)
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
                min_value: Some(0),
                max_value: Some(2),
                ..rule("mtg", ParamKind::Int)
            },
        ],
        _ => return None,
    })
}

/// Return the documented parameter names for `endpoint`.
pub fn allowed_params(endpoint: &str) -> Vec<String> {
    endpoint_params(endpoint)
        .map(|rules| rules.iter().map(|r| r.name.to_string()).collect())
        .unwrap_or_default()
}

/// Validate and serialise `params` for `endpoint`.
///
/// Returns an ordered `[(name, value), ...]` list ready for urlencoding.
/// Returns a [`Error`] of kind `Validation` before any network I/O when a
/// parameter is unknown, out of range, an invalid enum, or of the wrong type.
pub fn validate_params(
    endpoint: &str,
    params: &[(&str, ParamValue)],
) -> Result<Vec<(String, String)>, Error> {
    let table = endpoint_params(endpoint)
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

        out.push((r.name.to_string(), serialize(r, value)?));
    }
    Ok(out)
}

fn serialize(r: &Rule, value: &ParamValue) -> Result<String, Error> {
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
                check_range(r, *n)?;
                Ok(n.to_string())
            }
            other => Err(Error::validation(format!(
                "Parameter '{}' expects an integer; got {}.",
                r.name,
                debug_value(other)
            ))),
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
            let transformed = apply_transform(r.transform, &text)?;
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

fn apply_transform(transform: Transform, value: &str) -> Result<String, Error> {
    match transform {
        Transform::None => Ok(value.to_string()),
        Transform::Asset => {
            let trimmed = value.trim();
            if !is_valid_asset(trimmed) {
                return Err(Error::validation(format!(
                    "Invalid asset '{value}'. Asset symbols look like 'EURUSD_otc' or 'AUDCAD' \
                     and must match ^[A-Za-z0-9_]{{2,40}}$."
                )));
            }
            Ok(trimmed.to_string())
        }
        Transform::Time => {
            if !is_valid_time(value) {
                return Err(Error::validation(format!(
                    "Invalid time '{value}'. Expected 'HH:MM' or 'HH:MM:SS'."
                )));
            }
            Ok(value.trim().to_string())
        }
        Transform::Timeframe => {
            let lowered = value.trim().to_ascii_lowercase();
            if !TIMEFRAME_LABELS.contains(&lowered.as_str()) {
                return Err(Error::validation(format!(
                    "Invalid timeframe '{value}'. Valid timeframes: {}.",
                    TIMEFRAME_LABELS.join(", ")
                )));
            }
            Ok(lowered)
        }
    }
}

fn check_range(r: &Rule, num: i64) -> Result<(), Error> {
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
