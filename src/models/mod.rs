//! Typed data models returned by the API.

mod asset;
mod base;
mod candle;
mod trade_result;

pub use asset::Asset;
pub use base::{coerce_outcome, ApiObject, TradeOutcome};
pub use candle::{Candle, Direction, SavedCandles};
pub use trade_result::TradeResult;
