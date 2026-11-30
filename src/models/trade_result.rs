//! Trade-result models from `/qx_result`.

use serde_json::Value;

use super::base::{coerce_outcome, ApiObject, TradeOutcome};
use super::candle::Candle;

/// Outcome of a checked trade entry from `/qx_result`.
#[derive(Clone, Debug, PartialEq)]
pub struct TradeResult {
    obj: ApiObject,
}

impl TradeResult {
    pub fn new(value: Value) -> Self {
        TradeResult {
            obj: ApiObject::new(value),
        }
    }

    pub fn from_object(obj: ApiObject) -> Self {
        TradeResult { obj }
    }

    pub fn object(&self) -> &ApiObject {
        &self.obj
    }

    pub fn success(&self) -> bool {
        self.obj.get_bool("success")
    }

    pub fn asset(&self) -> String {
        self.obj.get_str("asset")
    }

    pub fn timeframe(&self) -> String {
        self.obj.get_str("timeframe")
    }

    pub fn direction(&self) -> String {
        self.obj.get_str("direction")
    }

    pub fn mtg(&self) -> i64 {
        self.obj.get_i64("mtg")
    }

    pub fn entry_time(&self) -> String {
        self.obj.get_str("entry_time")
    }

    /// Coerced per-candle outcome values (candles that carry a status).
    pub fn outcomes(&self) -> Vec<TradeOutcome> {
        let mut values: Vec<TradeOutcome> = Vec::new();
        if let Some(Value::Array(candles)) = self.obj.get("candles") {
            for entry in candles {
                if let Some(obj) = entry.as_object() {
                    if let Some(status) = obj.get("status") {
                        if let Some(coerced) = coerce_outcome(status) {
                            values.push(coerced);
                        }
                    }
                }
            }
        }
        if let Some(result) = self.result() {
            if values.is_empty() || self.mtg() > 1 {
                values.push(result);
            }
        }
        values
    }

    /// Raw per-check status strings from the payload.
    pub fn checks(&self) -> Vec<String> {
        match self.obj.get("checks") {
            Some(Value::Array(items)) => items.iter().map(value_to_string).collect(),
            _ => Vec::new(),
        }
    }

    pub fn candle_directions(&self) -> Vec<String> {
        match self.obj.get("candle_directions") {
            Some(Value::Array(items)) => items.iter().map(value_to_string).collect(),
            _ => Vec::new(),
        }
    }

    /// Final result coerced to a [`TradeOutcome`].
    pub fn result(&self) -> Option<TradeOutcome> {
        self.obj.get("result").and_then(coerce_outcome)
    }

    /// Candles attached to the result (pending markers are skipped).
    pub fn candles(&self) -> Vec<Candle> {
        let mut out: Vec<Candle> = Vec::new();
        if let Some(Value::Array(entries)) = self.obj.get("candles") {
            for entry in entries {
                if let Some(obj) = entry.as_object() {
                    if obj.contains_key("time") {
                        out.push(Candle::new(ApiObject::new(entry.clone())));
                    }
                }
            }
        }
        out
    }

    /// Convenience: true when any reported outcome is a win.
    pub fn won(&self) -> bool {
        self.outcomes().iter().any(|o| o.won())
    }
}

fn value_to_string(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}
