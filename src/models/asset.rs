//! Asset model — one entry of the bare-array response from `/qx_assets`.

use serde_json::Value;

use super::base::{from_rows, ApiObject};

fn int_or_none(value: Option<&Value>) -> Option<i64> {
    match value {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f.trunc() as i64)),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok().map(|f| f.trunc() as i64),
        _ => None,
    }
}

/// A tradable Quotex asset with live open/closed state and payout.
#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    obj: ApiObject,
}

impl Asset {
    pub fn new(obj: ApiObject) -> Self {
        Asset { obj }
    }

    /// Access to the dict-backed base object.
    pub fn object(&self) -> &ApiObject {
        &self.obj
    }

    /// Numeric asset id (e.g. `368`).
    pub fn id(&self) -> i64 {
        self.obj.get_i64("asset_id")
    }

    /// Trading symbol, e.g. `EURUSD_otc`.
    pub fn symbol(&self) -> String {
        self.obj.get_str("asset")
    }

    /// Display name, e.g. `Euro / US Dollar (OTC)`.
    pub fn name(&self) -> String {
        self.obj.get_str("asset_name")
    }

    /// True when the asset is open for trading right now.
    pub fn is_open(&self) -> bool {
        self.obj.get_bool("is_open")
    }

    /// Asset class: currency, cryptocurrency, commodity, ...
    pub fn asset_type(&self) -> String {
        self.obj.get_str("type")
    }

    /// Base payout percentage (e.g. `77`).
    pub fn payout(&self) -> i64 {
        self.obj.get_i64("payout")
    }

    /// 24h change, when the market reports it.
    pub fn change_24h(&self) -> Option<f64> {
        self.obj.get_opt_f64("change_24h")
    }

    /// Payout for 1-minute expiry.
    pub fn profit_1m(&self) -> Option<i64> {
        self.obj
            .get("profit")
            .and_then(|p| p.as_object())
            .and_then(|m| int_or_none(m.get("1M")))
    }

    /// Payout for 5-minute expiry.
    pub fn profit_5m(&self) -> Option<i64> {
        self.obj
            .get("profit")
            .and_then(|p| p.as_object())
            .and_then(|m| int_or_none(m.get("5M")))
    }

    /// True when the symbol carries the `_otc` suffix.
    pub fn is_otc(&self) -> bool {
        self.symbol().to_ascii_lowercase().ends_with("_otc")
    }

    /// Build a list of assets from a bare-array payload.
    pub fn from_rows(rows: &Value) -> Vec<Asset> {
        from_rows(rows, Asset::new)
    }
}

impl std::fmt::Display for Asset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.symbol())
    }
}
