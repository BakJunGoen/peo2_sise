//! 거래소 결과 통계: 재화 환산, 계정 중복 제거, IQR 이상치 제거, 분위수, 신뢰도

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct Listing {
    pub amount: f64,
    pub currency: String,
    /// 기준 재화(ex) 환산 가격. 환율을 모르면 None
    pub price_ex: Option<f64>,
    pub account: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct PriceStats {
    pub min: f64,
    pub p25: f64,
    pub median: f64,
    pub max: f64,
    /// 통계에 쓴 매물 수 (중복/이상치 제거 후)
    pub count: u32,
    pub removed_duplicates: u32,
    pub removed_outliers: u32,
}

pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = p.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    let lo = idx.floor() as usize;
    let hi = idx.ceil() as usize;
    sorted[lo] + (sorted[hi] - sorted[lo]) * (idx - lo as f64)
}

pub fn compute(listings: &[Listing], dedupe_by_account: bool, outlier_iqr: bool, low_percentile: f64) -> Option<PriceStats> {
    let mut seen = std::collections::HashSet::new();
    let mut prices = vec![];
    let mut dup = 0;
    for l in listings {
        let Some(p) = l.price_ex else { continue };
        if p <= 0.0 {
            continue;
        }
        if dedupe_by_account && !l.account.is_empty() && !seen.insert(l.account.clone()) {
            dup += 1;
            continue;
        }
        prices.push(p);
    }
    if prices.is_empty() {
        return None;
    }
    prices.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut removed = 0;
    if outlier_iqr && prices.len() >= 4 {
        let q1 = percentile(&prices, 0.25);
        let q3 = percentile(&prices, 0.75);
        let iqr = q3 - q1;
        let lo = q1 - 1.5 * iqr;
        let hi = q3 + 1.5 * iqr;
        let before = prices.len();
        prices.retain(|p| *p >= lo && *p <= hi);
        removed = before - prices.len();
    }
    Some(PriceStats {
        min: prices[0],
        p25: percentile(&prices, low_percentile),
        median: percentile(&prices, 0.5),
        max: *prices.last().unwrap(),
        count: prices.len() as u32,
        removed_duplicates: dup,
        removed_outliers: removed as u32,
    })
}

/// 신뢰도: 매물 수와 완화 단계로 판단 (high | mid | low)
pub fn confidence(count: u32, relax_step: usize, total: u32) -> &'static str {
    if count >= 10 && relax_step == 0 {
        "high"
    } else if count >= 5 && relax_step <= 1 || total >= 30 {
        "mid"
    } else {
        "low"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(p: f64, acc: &str) -> Listing {
        Listing { amount: p, currency: "exalted".into(), price_ex: Some(p), account: acc.into() }
    }

    #[test]
    fn dedupe_and_outliers() {
        let ls = vec![l(1.0, "fixer"), l(10.0, "a"), l(11.0, "b"), l(12.0, "a"), l(12.0, "c"), l(13.0, "d"), l(14.0, "e"), l(500.0, "f")];
        let s = compute(&ls, true, true, 0.25).unwrap();
        assert_eq!(s.removed_duplicates, 1);
        assert!(s.removed_outliers >= 1);
        assert!(s.max < 500.0);
        assert!(s.min >= 1.0);
        assert!(s.median > 10.0 && s.median < 14.0);
    }

    #[test]
    fn percentiles() {
        let v = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(percentile(&v, 0.5), 3.0);
        assert_eq!(percentile(&v, 0.25), 2.0);
        assert_eq!(confidence(12, 0, 50), "high");
        assert_eq!(confidence(3, 2, 3), "low");
    }
}
