//! 거래소(trade2) 모듈 (§F2)

pub mod client;
pub mod league;
pub mod price;
pub mod query;
pub mod ratelimit;
pub mod relax;
pub mod stats;

pub use client::{TradeClient, TradeError};
pub use price::{price_check, PriceCheckResult, PriceContext};
