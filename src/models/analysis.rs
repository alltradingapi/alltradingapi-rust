//! Models for signals, analyzers, market trend, future signals and image checks.

use serde_json::{Map, Value};

use super::base::{from_rows, ApiObject};

/// A market read from the signal, analyzer and market-trend APIs.
///
/// The common answers are methods; everything else the API returned is still
/// there through [`Analysis::object`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analysis {
    obj: ApiObject,
}

impl Analysis {
    pub fn new(value: Value) -> Self {
        Analysis {
            obj: ApiObject::new(value),
        }
    }

    /// The full answer of the API.
    pub fn object(&self) -> &ApiObject {
        &self.obj
    }

    /// False when the API could not read the market (e.g. asset closed).
    pub fn success(&self) -> bool {
        self.obj.get_bool("success")
    }

    /// Why there is no read; empty on success.
    pub fn message(&self) -> String {
        let message = self.obj.get_str("message");
        if message.is_empty() {
            self.obj.get_str("error")
        } else {
            message
        }
    }

    fn analysis(&self) -> Option<&Map<String, Value>> {
        self.obj.raw().get("analysis")?.as_object()
    }

    fn prediction(&self, key: &str) -> Option<&Value> {
        let analysis = self.analysis()?;
        let found = match analysis.get("next_candle_prediction") {
            Some(Value::Object(direct)) => direct,
            _ => analysis
                .get("trend")?
                .get("next_candle_prediction")?
                .as_object()?,
        };
        found.get(key).filter(|v| !v.is_null())
    }

    fn summary(&self, key: &str) -> Option<&Value> {
        self.obj.raw().get("executive_summary")?.get(key)
    }

    pub fn asset(&self) -> String {
        let raw = self.obj.raw();
        let analysis = self.analysis();
        [
            raw.get("asset_info").and_then(|v| v.get("asset")),
            analysis
                .and_then(|a| a.get("asset_info"))
                .and_then(|v| v.get("asset")),
            analysis.and_then(|a| a.get("asset")),
            raw.get("asset"),
        ]
        .into_iter()
        .flatten()
        .find_map(Value::as_str)
        .unwrap_or("")
        .to_string()
    }

    /// `UP`, `DOWN`, `NEUTRAL`, `UNKNOWN` or empty.
    pub fn direction(&self) -> String {
        self.prediction("direction")
            .or_else(|| self.summary("recommended_trade_direction"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    }

    /// `"call"`, `"put"`, or `None` when there is no clear side.
    pub fn side(&self) -> Option<&'static str> {
        match self.direction().to_ascii_uppercase().as_str() {
            "UP" => Some("call"),
            "DOWN" => Some("put"),
            _ => None,
        }
    }

    /// Confidence of the read, 0..100.
    pub fn confidence(&self) -> f64 {
        match self
            .prediction("confidence")
            .or_else(|| self.summary("directional_conviction_score"))
        {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
            Some(Value::String(s)) => s.trim().parse().unwrap_or(0.0),
            _ => 0.0,
        }
    }

    /// Short explanation of the read.
    pub fn reason(&self) -> String {
        self.prediction("reason")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| self.summary("headline_note").and_then(Value::as_str))
            .unwrap_or("")
            .to_string()
    }
}

/// One upcoming entry from `/qx_future`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FutureSignal {
    obj: ApiObject,
}

impl FutureSignal {
    pub fn object(&self) -> &ApiObject {
        &self.obj
    }

    pub fn asset(&self) -> String {
        self.obj.get_str("asset")
    }

    pub fn entry_time(&self) -> String {
        self.obj.get_str("entry_time")
    }

    /// Direction as the API sent it; empty when the mode gives none.
    pub fn main_direction(&self) -> String {
        self.obj.get_str("main_direction")
    }
}

/// The answer of `/qx_future`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FutureSignals {
    obj: ApiObject,
}

impl FutureSignals {
    /// Accept the object envelope or the API's `[{"error": ...}]` list.
    pub fn from_payload(payload: Value) -> Self {
        let value = match payload {
            Value::Array(rows) => rows
                .into_iter()
                .find(Value::is_object)
                .unwrap_or(Value::Null),
            other => other,
        };
        FutureSignals {
            obj: ApiObject::new(value),
        }
    }

    /// The full answer of the API.
    pub fn object(&self) -> &ApiObject {
        &self.obj
    }

    pub fn success(&self) -> bool {
        self.error().is_empty()
    }

    /// Why no signals were made; empty on success.
    pub fn error(&self) -> String {
        self.obj.get_str("error")
    }

    pub fn signals(&self) -> Vec<FutureSignal> {
        from_rows(
            self.obj.raw().get("signals").unwrap_or(&Value::Null),
            |obj| FutureSignal { obj },
        )
    }
}

/// The answer of `/qx_check`: the asset seen in a chart image.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImageCheck {
    obj: ApiObject,
}

impl ImageCheck {
    pub fn new(value: Value) -> Self {
        ImageCheck {
            obj: ApiObject::new(value),
        }
    }

    /// The full answer of the API.
    pub fn object(&self) -> &ApiObject {
        &self.obj
    }

    /// Symbol found in the image; empty when none was recognised.
    pub fn asset(&self) -> String {
        self.obj.get_str("asset")
    }

    /// Signal for that asset, when the API attached one.
    pub fn signal(&self) -> Option<Analysis> {
        let value = self.obj.raw().get("signal")?;
        value.is_object().then(|| Analysis::new(value.clone()))
    }
}

/// One timeframe the saved-candles API can build.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimeframeInfo {
    obj: ApiObject,
}

impl TimeframeInfo {
    pub(crate) fn from_payload(payload: &Value) -> Vec<TimeframeInfo> {
        from_rows(payload.get("timeframes").unwrap_or(&Value::Null), |obj| {
            TimeframeInfo { obj }
        })
    }

    pub fn label(&self) -> String {
        self.obj.get_str("label")
    }

    pub fn seconds(&self) -> i64 {
        self.obj.get_i64("seconds")
    }
}
