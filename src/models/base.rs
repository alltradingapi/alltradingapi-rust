//! Shared model plumbing: the [`ApiObject`] base and the SDK's outcome enum.

use serde_json::{Map, Value};

/// Dict-backed base for every API model.
///
/// - [`ApiObject::get`] maps to payload keys; hyphens/spaces in keys are
///   normalised to underscores for lookup.
/// - [`ApiObject::to_json`] round-trips to the original payload.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ApiObject {
    data: Map<String, Value>,
}

impl ApiObject {
    pub fn new(value: Value) -> Self {
        let data = match value {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        ApiObject { data }
    }

    pub fn from_map(data: Map<String, Value>) -> Self {
        ApiObject { data }
    }

    /// The underlying payload map.
    pub fn raw(&self) -> &Map<String, Value> {
        &self.data
    }

    /// Return `payload[key]`, applying hyphen/space normalisation on a miss.
    pub fn get(&self, key: &str) -> Option<&Value> {
        if let Some(v) = self.data.get(key) {
            return Some(v);
        }
        for existing in self.data.keys() {
            let normalized = existing.replace(['-', ' '], "_");
            if normalized == key {
                return self.data.get(existing);
            }
        }
        None
    }

    pub fn has(&self, key: &str) -> bool {
        self.data.contains_key(key)
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn keys(&self) -> Vec<String> {
        self.data.keys().cloned().collect()
    }

    /// Return a plain [`Value`] copy that round-trips to the original payload.
    pub fn to_json(&self) -> Value {
        Value::Object(self.data.clone())
    }

    // -- typed value helpers used by the concrete models -------------------
    pub(crate) fn get_str(&self, key: &str) -> String {
        match self.data.get(key) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::Bool(b)) => b.to_string(),
            _ => String::new(),
        }
    }

    pub(crate) fn get_i64(&self, key: &str) -> i64 {
        match self.data.get(key) {
            Some(Value::Number(n)) => {
                if let Some(i) = n.as_i64() {
                    i
                } else {
                    n.as_f64().map(|f| f.trunc() as i64).unwrap_or(0)
                }
            }
            Some(Value::String(s)) => s
                .trim()
                .parse::<f64>()
                .map(|f| f.trunc() as i64)
                .unwrap_or(0),
            _ => 0,
        }
    }

    pub(crate) fn get_f64(&self, key: &str) -> f64 {
        match self.data.get(key) {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
            Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(0.0),
            _ => 0.0,
        }
    }

    pub(crate) fn get_opt_f64(&self, key: &str) -> Option<f64> {
        match self.data.get(key) {
            Some(Value::Number(n)) => n.as_f64(),
            Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
            _ => None,
        }
    }

    pub(crate) fn get_bool(&self, key: &str) -> bool {
        match self.data.get(key) {
            Some(Value::Bool(b)) => *b,
            Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
            Some(Value::String(s)) => !s.is_empty() && s != "0" && !s.eq_ignore_ascii_case("false"),
            _ => false,
        }
    }
}

/// Build a list of instances from a bare-array payload.
pub(crate) fn from_rows<T, F>(rows: &Value, make: F) -> Vec<T>
where
    F: Fn(ApiObject) -> T,
{
    match rows {
        Value::Array(items) => items
            .iter()
            .filter(|v| v.is_object())
            .map(|v| make(ApiObject::new(v.clone())))
            .collect(),
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Trade outcome enum
// ---------------------------------------------------------------------------

/// Outcome values returned by `/qx_result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TradeOutcome {
    Win,
    Win1,
    Win2,
    Refund,
    Lose,
    Pending,
}

impl TradeOutcome {
    pub const ALL: [TradeOutcome; 6] = [
        TradeOutcome::Win,
        TradeOutcome::Win1,
        TradeOutcome::Win2,
        TradeOutcome::Refund,
        TradeOutcome::Lose,
        TradeOutcome::Pending,
    ];

    /// The canonical string value (e.g. `win1`).
    pub fn as_str(self) -> &'static str {
        match self {
            TradeOutcome::Win => "win",
            TradeOutcome::Win1 => "win1",
            TradeOutcome::Win2 => "win2",
            TradeOutcome::Refund => "refund",
            TradeOutcome::Lose => "lose",
            TradeOutcome::Pending => "pending",
        }
    }

    /// True for win / win1 / win2.
    pub fn won(self) -> bool {
        matches!(
            self,
            TradeOutcome::Win | TradeOutcome::Win1 | TradeOutcome::Win2
        )
    }

    /// True for lose.
    pub fn lost(self) -> bool {
        matches!(self, TradeOutcome::Lose)
    }

    /// True for pending.
    pub fn pending(self) -> bool {
        matches!(self, TradeOutcome::Pending)
    }
}

/// Coerce `value` to a [`TradeOutcome`] with tolerant matching, else `None`.
pub fn coerce_outcome(value: &Value) -> Option<TradeOutcome> {
    let text = match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    let normalized = text.to_ascii_uppercase().replace(['-', ' '], "_");
    TradeOutcome::ALL.into_iter().find(|member| {
        text == member.as_str() || normalized == member.as_str().to_ascii_uppercase()
    })
}
