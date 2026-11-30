//! Model parsing tests (no network).

use alltradingapi::{
    coerce_outcome, Asset, Candle, Direction, SavedCandles, TradeOutcome, TradeResult,
};
use serde_json::json;

#[test]
fn asset_exposes_typed_fields() {
    let rows = json!([
        {
            "asset_id": 368,
            "asset": "EURUSD_otc",
            "asset_name": "Euro / US Dollar (OTC)",
            "is_open": true,
            "type": "currency",
            "payout": 77,
            "change_24h": 0.12,
            "profit": {"1M": 85, "5M": 80}
        }
    ]);
    let assets = Asset::from_rows(&rows);
    assert_eq!(assets.len(), 1);
    let a = &assets[0];
    assert_eq!(a.id(), 368);
    assert_eq!(a.symbol(), "EURUSD_otc");
    assert_eq!(a.name(), "Euro / US Dollar (OTC)");
    assert!(a.is_open());
    assert_eq!(a.payout(), 77);
    assert_eq!(a.change_24h(), Some(0.12));
    assert_eq!(a.profit_1m(), Some(85));
    assert_eq!(a.profit_5m(), Some(80));
    assert!(a.is_otc());
    assert_eq!(a.to_string(), "EURUSD_otc");
}

#[test]
fn candle_derives_direction_body_and_doji() {
    let rows = json!([
        {"time": 1700000000, "open": 1.0, "high": 1.5, "low": 0.5, "close": 1.4, "ticks": 12},
        {"time": 1700000060, "open": 2.0, "high": 2.1, "low": 1.9, "close": 1.6}
    ]);
    let candles = Candle::from_rows(&rows);
    assert_eq!(candles.len(), 2);

    let first = &candles[0];
    assert_eq!(first.time(), 1700000000);
    assert_eq!(first.direction(), Direction::Call);
    assert!(first.is_bullish());
    assert!((first.body() - 0.4).abs() < 1e-9);
    assert!((first.range() - 1.0).abs() < 1e-9);
    assert_eq!(first.ticks(), 12);

    let second = &candles[1];
    assert_eq!(second.direction(), Direction::Put);
    assert!(!second.is_bullish());

    // A tiny body relative to range is a doji.
    let doji = Candle::from_rows(&json!([
        {"time": 1, "open": 1.0, "high": 2.0, "low": 0.0, "close": 1.01}
    ]));
    assert!(doji[0].is_doji_default());
}

#[test]
fn candle_to_row_is_compact() {
    let candles = Candle::from_rows(&json!([
        {"time": 5, "open": 1.0, "high": 2.0, "low": 0.5, "close": 1.5}
    ]));
    assert_eq!(candles[0].to_row(), (5, 1.0, 2.0, 0.5, 1.5));
}

#[test]
fn saved_candles_accepts_envelope() {
    let payload = json!({
        "asset": "EURUSD_otc",
        "timeframe": "1m",
        "requested_count": 100,
        "returned_count": 2,
        "from_cache": true,
        "candles": [
            {"time": 1, "open": 1.0, "high": 1.0, "low": 1.0, "close": 1.0},
            {"time": 2, "open": 1.0, "high": 1.0, "low": 1.0, "close": 1.0}
        ]
    });
    let saved = SavedCandles::from_payload(payload);
    assert_eq!(saved.asset(), "EURUSD_otc");
    assert_eq!(saved.timeframe(), "1m");
    assert_eq!(saved.requested_count(), 100);
    assert_eq!(saved.returned_count(), 2);
    assert!(saved.from_cache());
    assert_eq!(saved.len(), 2);
}

#[test]
fn saved_candles_accepts_bare_list() {
    let payload = json!([
        {"time": 1, "open": 1.0, "high": 1.0, "low": 1.0, "close": 1.0}
    ]);
    let saved = SavedCandles::from_payload(payload);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved.asset(), "");
}

#[test]
fn outcome_coercion_is_tolerant() {
    assert_eq!(coerce_outcome(&json!("win1")), Some(TradeOutcome::Win1));
    assert_eq!(coerce_outcome(&json!("WIN2")), Some(TradeOutcome::Win2)); // case-insensitive
    assert_eq!(coerce_outcome(&json!("refund")), Some(TradeOutcome::Refund));
    assert_eq!(coerce_outcome(&json!("nope")), None);
    assert!(TradeOutcome::Win.won());
    assert!(TradeOutcome::Lose.lost());
    assert!(TradeOutcome::Pending.pending());
}

#[test]
fn trade_result_reports_outcomes_and_won() {
    let payload = json!({
        "success": true,
        "asset": "EURUSD_otc",
        "direction": "call",
        "mtg": 1,
        "entry_time": "20:00",
        "result": "win",
        "candles": [
            {"time": 1, "open": 1.0, "high": 1.0, "low": 1.0, "close": 1.0, "status": "win"}
        ]
    });
    let result = TradeResult::new(payload);
    assert!(result.success());
    assert_eq!(result.asset(), "EURUSD_otc");
    assert_eq!(result.result(), Some(TradeOutcome::Win));
    assert!(result.won());
    assert_eq!(result.candles().len(), 1);
}
