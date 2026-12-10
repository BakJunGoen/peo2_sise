//! 룰 조건 평가 (프로필 YAML 의 `when:`)
//!
//! 한 조건 객체 안의 키는 모두 만족해야 한다 (AND). `all` / `any` / `not` 으로 조합한다.
//! 예) `when: { stat: "base_movement_velocity_+%", min: 25 }`
//!     `when: { all: [ {stat: …, min: 20}, {pseudo: pseudo_total_elemental_resistance, min: 60} ] }`
//!     `when: { open_prefix_or_suffix: ">=1" }`, `when: { tier: 1, count: ">=1" }`

use serde::{Deserialize, Serialize};

use crate::parser::types::{ModKind, ParsedItem, Rarity};
use crate::trade::query::Pseudo;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct RuleCond {
    /// EE2 stat ID / trade2 ID / "stat_123" — 아이템 전체 합계로 비교
    pub stat: Option<String>,
    /// pseudo_total_elemental_resistance | pseudo_total_resistance | pseudo_total_life | pseudo_total_energy_shield
    pub pseudo: Option<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub all: Option<Vec<RuleCond>>,
    pub any: Option<Vec<RuleCond>>,
    pub not: Option<Box<RuleCond>>,
    pub open_prefix_or_suffix: Option<String>,
    pub open_prefix: Option<String>,
    pub open_suffix: Option<String>,
    pub open_affixes: Option<String>,
    /// tier N 이하(=더 좋은) 옵션 수를 count 로 비교
    pub tier: Option<u32>,
    pub count: Option<String>,
    pub rarity: Option<Vec<String>>,
    pub ilvl: Option<String>,
    pub corrupted: Option<bool>,
    pub fractured: Option<bool>,
    pub unidentified: Option<bool>,
    /// 메타 베이스 등급 (S/A/B) 중 하나
    pub base_grade: Option<Vec<String>>,
    /// 최상위 티어가 나올 수 있는 ilvl 인가
    pub top_tier_ilvl: Option<bool>,
    /// 옵션 태그 (고급 설명의 태그, 예: "Speed") 를 가진 옵션 수를 count 로 비교
    pub mod_tag: Option<String>,
    /// 사전에서 못 찾은 옵션 수
    pub unknown_mods: Option<String>,
    /// 레어/매직의 옵션 줄 수 (접두+접미)
    pub affix_count: Option<String>,
}

impl RuleCond {
    pub fn is_empty(&self) -> bool {
        self == &RuleCond::default()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Rule {
    pub id: String,
    pub when: RuleCond,
    #[serde(default)]
    pub score: f64,
    #[serde(default)]
    pub reason_ko: String,
}

pub struct EvalCtx<'a> {
    pub item: &'a ParsedItem,
    pub pseudo: &'a Pseudo,
    pub base_grade: Option<&'a str>,
    pub top_tier_ilvl_ok: bool,
}

/// ">=1", "<2", "==0", "3" (= >=3)
pub fn cmp_expr(expr: &str, v: f64) -> bool {
    let e = expr.trim();
    let (op, num) = if let Some(r) = e.strip_prefix(">=") {
        (">=", r)
    } else if let Some(r) = e.strip_prefix("<=") {
        ("<=", r)
    } else if let Some(r) = e.strip_prefix("==") {
        ("==", r)
    } else if let Some(r) = e.strip_prefix('>') {
        (">", r)
    } else if let Some(r) = e.strip_prefix('<') {
        ("<", r)
    } else {
        (">=", e)
    };
    let Ok(n) = num.trim().parse::<f64>() else { return false };
    match op {
        ">=" => v >= n,
        "<=" => v <= n,
        "==" => (v - n).abs() < 1e-9,
        ">" => v > n,
        "<" => v < n,
        _ => false,
    }
}

fn stat_matches(key: &str, stat_id: Option<&str>, trade_id: Option<&str>) -> bool {
    if stat_id == Some(key) || trade_id == Some(key) {
        return true;
    }
    if let Some(t) = trade_id {
        // "stat_123" 만 적은 경우
        if t.split('.').nth(1) == Some(key) {
            return true;
        }
    }
    false
}

/// 아이템 전체에서 stat 합계 (없으면 None)
pub fn stat_sum(item: &ParsedItem, key: &str) -> Option<f64> {
    let mut sum = None;
    for m in &item.mods {
        if matches!(m.kind, ModKind::Enchant) {
            continue;
        }
        for s in &m.stats {
            if stat_matches(key, s.stat_id.as_deref(), s.trade_id.as_deref()) {
                if let Some(v) = s.value {
                    sum = Some(sum.unwrap_or(0.0) + v);
                }
            }
        }
    }
    sum
}

fn pseudo_value(p: &Pseudo, key: &str) -> f64 {
    match key.trim_start_matches("pseudo.") {
        "pseudo_total_elemental_resistance" => p.total_elemental_resistance,
        "pseudo_total_resistance" => p.total_resistance,
        "pseudo_total_life" => p.total_life,
        "pseudo_total_energy_shield" => p.total_energy_shield,
        _ => 0.0,
    }
}

fn range_ok(v: Option<f64>, min: Option<f64>, max: Option<f64>) -> bool {
    match v {
        Some(x) => min.map(|m| x >= m).unwrap_or(true) && max.map(|m| x <= m).unwrap_or(true),
        None => min.is_none() && max.is_some(),
    }
}

pub fn eval(c: &RuleCond, ctx: &EvalCtx) -> bool {
    let item = ctx.item;
    let slot_mods = || item.mods.iter().filter(|m| m.kind.takes_affix_slot());
    if let Some(k) = &c.stat {
        if !range_ok(stat_sum(item, k), c.min, c.max) {
            return false;
        }
    }
    if let Some(k) = &c.pseudo {
        if !range_ok(Some(pseudo_value(ctx.pseudo, k)), c.min, c.max) {
            return false;
        }
    }
    if let Some(all) = &c.all {
        if !all.iter().all(|x| eval(x, ctx)) {
            return false;
        }
    }
    if let Some(any) = &c.any {
        if !any.iter().any(|x| eval(x, ctx)) {
            return false;
        }
    }
    if let Some(n) = &c.not {
        if eval(n, ctx) {
            return false;
        }
    }
    let usable_open = |n: Option<u8>| if item.flags.corrupted { 0.0 } else { n.unwrap_or(0) as f64 };
    if let Some(e) = &c.open_prefix_or_suffix {
        let v = if item.flags.has_advanced {
            usable_open(item.open_prefixes).max(usable_open(item.open_suffixes))
        } else if item.flags.corrupted {
            0.0
        } else {
            item.open_affixes.min(1) as f64
        };
        if !cmp_expr(e, v) {
            return false;
        }
    }
    if let Some(e) = &c.open_prefix {
        if !cmp_expr(e, usable_open(item.open_prefixes)) {
            return false;
        }
    }
    if let Some(e) = &c.open_suffix {
        if !cmp_expr(e, usable_open(item.open_suffixes)) {
            return false;
        }
    }
    if let Some(e) = &c.open_affixes {
        let v = if item.flags.corrupted { 0.0 } else { item.open_affixes as f64 };
        if !cmp_expr(e, v) {
            return false;
        }
    }
    if let Some(t) = c.tier {
        let n = slot_mods().filter(|m| m.tier.map(|x| x <= t).unwrap_or(false)).count() as f64;
        if !cmp_expr(c.count.as_deref().unwrap_or(">=1"), n) {
            return false;
        }
    }
    if let Some(tag) = &c.mod_tag {
        let n = slot_mods().filter(|m| m.tags.iter().any(|x| x.eq_ignore_ascii_case(tag))).count() as f64;
        if !cmp_expr(c.count.as_deref().unwrap_or(">=1"), n) {
            return false;
        }
    }
    if let Some(rs) = &c.rarity {
        let r = format!("{:?}", item.rarity).to_lowercase();
        if !rs.iter().any(|x| x.to_lowercase() == r) {
            return false;
        }
    }
    if let Some(e) = &c.ilvl {
        if !cmp_expr(e, item.item_level.unwrap_or(0) as f64) {
            return false;
        }
    }
    if let Some(b) = c.corrupted {
        if item.flags.corrupted != b {
            return false;
        }
    }
    if let Some(b) = c.fractured {
        if item.flags.fractured != b {
            return false;
        }
    }
    if let Some(b) = c.unidentified {
        if item.flags.unidentified != b {
            return false;
        }
    }
    if let Some(gs) = &c.base_grade {
        if !ctx.base_grade.map(|g| gs.iter().any(|x| x == g)).unwrap_or(false) {
            return false;
        }
    }
    if let Some(b) = c.top_tier_ilvl {
        if ctx.top_tier_ilvl_ok != b {
            return false;
        }
    }
    if let Some(e) = &c.unknown_mods {
        let n = item.mods.iter().filter(|m| m.unmatched).count() as f64;
        if !cmp_expr(e, n) {
            return false;
        }
    }
    if let Some(e) = &c.affix_count {
        let n = if matches!(item.rarity, Rarity::Rare | Rarity::Magic) { slot_mods().count() as f64 } else { 0.0 };
        if !cmp_expr(e, n) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparisons() {
        assert!(cmp_expr(">=1", 1.0));
        assert!(!cmp_expr(">1", 1.0));
        assert!(cmp_expr("2", 3.0));
        assert!(cmp_expr("==0", 0.0));
        assert!(cmp_expr("<3", 2.0));
    }

    #[test]
    fn yaml_parses() {
        let r: Rule = serde_yaml::from_str(
            r#"
id: ms_plus_res
when:
  all:
    - { stat: "base_movement_velocity_+%", min: 20 }
    - { pseudo: "pseudo_total_elemental_resistance", min: 60 }
score: 20
reason_ko: "이속 + 저항"
"#,
        )
        .unwrap();
        assert_eq!(r.when.all.as_ref().unwrap().len(), 2);
        assert_eq!(r.score, 20.0);
    }
}
