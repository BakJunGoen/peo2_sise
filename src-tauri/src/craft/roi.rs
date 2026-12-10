//! 투자 대비 회수 (ROI) — §6.2 ③
//!
//! 기대 회수금 = P(성공) × 목표 아이템 예상가 + P(실패) × 실패 상태 예상가 (중간에 멈추고 판매)
//! 기대 이익   = 기대 회수금 − 기대 비용 − 현재 아이템 판매가(기회비용)
//! 손실 확률   = 시행별 (회수금 − 비용 − 현재가) < 0 인 비율

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::sim::Trial;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct RoiResult {
    pub current_price_ex: f64,
    pub target_price_ex: f64,
    pub fail_price_ex: f64,
    pub expected_cost_ex: f64,
    pub expected_return_ex: f64,
    pub expected_profit_ex: f64,
    pub loss_probability: f64,
    /// 시행별 이익의 표준편차 (위험도)
    pub profit_stddev_ex: f64,
    /// low | mid | high
    pub risk: String,
    /// 목표가가 거래소 검색이 아니라 추정치인가
    pub target_price_estimated: bool,
}

pub fn compute(trials: &[Trial], current: f64, target_price: f64, fail_price: f64, target_estimated: bool, max_loss_prob: f64) -> RoiResult {
    let n = trials.len().max(1) as f64;
    let profits: Vec<f64> = trials.iter().map(|t| (if t.success { target_price } else { fail_price }) - t.cost - current).collect();
    let mean = profits.iter().sum::<f64>() / n;
    let var = profits.iter().map(|p| (p - mean).powi(2)).sum::<f64>() / n;
    let loss = profits.iter().filter(|p| **p < 0.0).count() as f64 / n;
    let succ = trials.iter().filter(|t| t.success).count() as f64 / n;
    let cost = trials.iter().map(|t| t.cost).sum::<f64>() / n;
    let ret = succ * target_price + (1.0 - succ) * fail_price;
    let risk = if loss > max_loss_prob {
        "high"
    } else if loss > max_loss_prob * 0.6 {
        "mid"
    } else {
        "low"
    };
    RoiResult {
        current_price_ex: current,
        target_price_ex: target_price,
        fail_price_ex: fail_price,
        expected_cost_ex: cost,
        expected_return_ex: ret,
        expected_profit_ex: mean,
        loss_probability: loss,
        profit_stddev_ex: var.sqrt(),
        risk: risk.into(),
        target_price_estimated: target_estimated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hand_calculated_roi() {
        // 성공 1회(비용 10), 실패 3회(비용 10) / 현재가 5, 목표가 100, 실패가 3
        let t = vec![
            Trial { success: true, cost: 10.0 },
            Trial { success: false, cost: 10.0 },
            Trial { success: false, cost: 10.0 },
            Trial { success: false, cost: 10.0 },
        ];
        let r = compute(&t, 5.0, 100.0, 3.0, false, 0.6);
        assert!((r.expected_return_ex - (0.25 * 100.0 + 0.75 * 3.0)).abs() < 1e-9);
        assert!((r.expected_profit_ex - (27.25 - 10.0 - 5.0)).abs() < 1e-9);
        assert!((r.loss_probability - 0.75).abs() < 1e-9);
        assert_eq!(r.risk, "high");
    }
}
