//! Candle models — OHLC bars from `/qx_candles`, `/qx_history`, `/qx_saved`.

use serde_json::Value;

use super::base::{from_rows, ApiObject};

const DOJI_BODY_RATIO: f64 = 0.1; // body < 10% of full range counts as a doji

/// Candle direction relative to the open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Call,
    Put,
    Neutral,
}

impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Direction::Call => "call",
            Direction::Put => "put",
            Direction::Neutral => "neutral",
        }
    }
}

/// One OHLC bar with tick metadata and typed convenience helpers.
#[derive(Clone, Debug, PartialEq)]
pub struct Candle {
    obj: ApiObject,
}

impl Candle {
    pub fn new(obj: ApiObject) -> Self {
        Candle { obj }
    }

    pub fn object(&self) -> &ApiObject {
        &self.obj
    }

    /// Bar open time as unix seconds.
    pub fn time(&self) -> i64 {
        self.obj.get_i64("time")
    }

    pub fn open(&self) -> f64 {
        self.obj.get_f64("open")
    }

    pub fn high(&self) -> f64 {
        self.obj.get_f64("high")
    }

    pub fn low(&self) -> f64 {
        self.obj.get_f64("low")
    }

    pub fn close(&self) -> f64 {
        self.obj.get_f64("close")
    }

    pub fn ticks(&self) -> i64 {
        self.obj.get_i64("ticks")
    }

    /// Unix timestamp (with fraction) of the last tick in the bar.
    pub fn last_tick(&self) -> f64 {
        self.obj.get_f64("last_tick")
    }

    pub fn asset(&self) -> String {
        self.obj.get_str("asset")
    }

    pub fn asset_name(&self) -> String {
        self.obj.get_str("asset_name")
    }

    /// Formatted bar time as the server rendered it.
    pub fn time_read(&self) -> String {
        self.obj.get_str("time_read")
    }

    // -- derived helpers ---------------------------------------------------
    /// `Call` when bullish, `Put` when bearish, else `Neutral`.
    pub fn direction(&self) -> Direction {
        let (open, close) = (self.open(), self.close());
        if close > open {
            Direction::Call
        } else if close < open {
            Direction::Put
        } else {
            Direction::Neutral
        }
    }

    pub fn is_bullish(&self) -> bool {
        self.close() > self.open()
    }

    /// Absolute open-to-close distance.
    pub fn body(&self) -> f64 {
        (self.close() - self.open()).abs()
    }

    /// High-to-low distance.
    pub fn range(&self) -> f64 {
        (self.high() - self.low()).abs()
    }

    /// True when the body is smaller than `threshold` of the full range.
    pub fn is_doji(&self, threshold: f64) -> bool {
        let full = self.range();
        if full <= 0.0 {
            return true;
        }
        self.body() / full < threshold
    }

    /// True when the body is smaller than the default 10% doji ratio.
    pub fn is_doji_default(&self) -> bool {
        self.is_doji(DOJI_BODY_RATIO)
    }

    /// Compact `(time, open, high, low, close)` row for tabular output.
    pub fn to_row(&self) -> (i64, f64, f64, f64, f64) {
        (
            self.time(),
            self.open(),
            self.high(),
            self.low(),
            self.close(),
        )
    }

    /// Build a list of candles from a bare-array payload.
    pub fn from_rows(rows: &Value) -> Vec<Candle> {
        from_rows(rows, Candle::new)
    }
}

/// Envelope returned by `/qx_saved` (with `raw=true` the body may be a bare list).
#[derive(Clone, Debug, PartialEq)]
pub struct SavedCandles {
    obj: ApiObject,
}

impl SavedCandles {
    pub fn new(obj: ApiObject) -> Self {
        SavedCandles { obj }
    }

    pub fn object(&self) -> &ApiObject {
        &self.obj
    }

    pub fn asset(&self) -> String {
        self.obj.get_str("asset")
    }

    pub fn timeframe(&self) -> String {
        self.obj.get_str("timeframe")
    }

    pub fn period(&self) -> i64 {
        self.obj.get_i64("period")
    }

    pub fn requested_count(&self) -> i64 {
        self.obj.get_i64("requested_count")
    }

    pub fn returned_count(&self) -> i64 {
        self.obj.get_i64("returned_count")
    }

    pub fn base_period(&self) -> i64 {
        self.obj.get_i64("base_period")
    }

    pub fn days_scanned(&self) -> i64 {
        self.obj.get_i64("days_scanned")
    }

    pub fn raw_5s_candles(&self) -> i64 {
        self.obj.get_i64("raw_5s_candles")
    }

    pub fn from_cache(&self) -> bool {
        self.obj.get_bool("from_cache")
    }

    pub fn candles(&self) -> Vec<Candle> {
        match self.obj.get("candles") {
            Some(rows @ Value::Array(_)) => Candle::from_rows(rows),
            _ => Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.candles().len()
    }

    pub fn is_empty(&self) -> bool {
        self.candles().is_empty()
    }

    /// Accept either the object envelope or a bare candle list.
    pub fn from_payload(payload: Value) -> SavedCandles {
        match payload {
            Value::Array(_) => {
                let mut map = serde_json::Map::new();
                map.insert("candles".to_string(), payload);
                SavedCandles::new(ApiObject::from_map(map))
            }
            Value::Object(_) => SavedCandles::new(ApiObject::new(payload)),
            _ => SavedCandles::new(ApiObject::default()),
        }
    }
}
