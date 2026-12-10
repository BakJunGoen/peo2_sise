//! 시즌 설정 검사 (§17.3).
//! - 값이 "TBD" 인 키를 찾아 자동 탐지/대체값으로 동작함을 알린다.
//! - `[meta].tbd` / `[meta].provisional` 목록을 상태 화면에 보여준다.
//! - 필수 값이 TBD 인데 대체 방법도 없으면 그 기능만 끈다.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use super::constants::TBD;
use super::season::{is_tbd, RuntimeConfig};

#[derive(Debug, Clone, Serialize, Deserialize, Default, TS)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct TbdEntry {
    pub key: String,
    /// 이 키가 TBD 일 때 앱이 쓰는 대체 동작
    pub fallback: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, TS)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct DisabledFeature {
    pub feature: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct ConfigStatus {
    pub season: String,
    pub config_file: String,
    pub loaded_at: String,
    /// 실제로 값이 "TBD" 인 키
    pub tbd: Vec<TbdEntry>,
    /// `[meta].tbd` 에 적혀 있지만 이미 값이 채워진 키 (목록에서 지워야 함)
    pub tbd_declared_but_filled: Vec<String>,
    /// 값이 TBD 인데 `[meta].tbd` 에 적혀 있지 않은 키
    pub tbd_undeclared: Vec<String>,
    pub provisional: Vec<String>,
    pub env_overrides: Vec<String>,
    pub user_overrides: Vec<String>,
    pub disabled_features: Vec<DisabledFeature>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

impl ConfigStatus {
    pub fn warning_count(&self) -> usize {
        self.tbd.len() + self.provisional.len() + self.warnings.len()
    }
}

/// 각 TBD 키에 대한 대체 동작 설명
fn fallback_for(key: &str) -> String {
    match key {
        "league.trade_id" => "거래소 /api/trade2/data/leagues 목록에서 자동 선택".into(),
        "league.hardcore_trade_id" => "하드코어 리그는 자동 선택 목록에서 'Hardcore' 포함 리그 사용".into(),
        "league.ninja_id" => "poe.ninja /poe2/api/economy/leagues 목록에서 자동 선택".into(),
        "league.display_name" => "리그 이름 일치 검사 없이 제외 패턴만으로 자동 선택".into(),
        "league.start_at" => "단계 자동 추천 불가 → 기본 Starter".into(),
        "economy.types" => "economy.types_fallback 사용".into(),
        "gamedata.ee2_ref" => "data-builder 가 EE2 기본 브랜치 최신 커밋 사용 (재현성 낮음)".into(),
        "craftofexile.expected_league" => "1.0 반영 여부 검사 생략 (\"데이터 이전 시즌\" 경고 없음)".into(),
        "ninja_builds.league_url" => "index-state 의 buildLeagues 에서 league.display_name 으로 자동 선택".into(),
        "meta.game_version" => "표시만 생략".into(),
        _ => "자동 탐지/기본값 사용".into(),
    }
}

/// JSON 트리에서 문자열 "TBD" 값을 가진 키(점 표기)를 모두 찾는다.
pub fn find_tbd_keys(v: &Value) -> Vec<String> {
    fn walk(v: &Value, prefix: &str, out: &mut Vec<String>) {
        match v {
            Value::String(s) if s == TBD => out.push(prefix.to_string()),
            Value::Object(m) => {
                for (k, child) in m {
                    let p = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                    walk(child, &p, out);
                }
            }
            _ => {}
        }
    }
    let mut out = vec![];
    walk(v, "", &mut out);
    out.retain(|k| !k.starts_with("meta.tbd") && !k.starts_with("meta.provisional"));
    out.sort();
    out
}

pub fn validate(cfg: &RuntimeConfig, merged: &Value) -> ConfigStatus {
    let mut st = ConfigStatus { season: cfg.meta.season_id.clone(), ..Default::default() };

    let actual = find_tbd_keys(merged);
    st.tbd = actual.iter().map(|k| TbdEntry { key: k.clone(), fallback: fallback_for(k) }).collect();
    st.tbd_declared_but_filled = cfg.meta.tbd.iter().filter(|k| !actual.contains(k)).cloned().collect();
    st.tbd_undeclared = actual.iter().filter(|k| !cfg.meta.tbd.contains(k)).cloned().collect();
    st.provisional = cfg.meta.provisional.clone();

    // 형식 검사
    if !is_tbd(&cfg.league.start_at) && chrono::DateTime::parse_from_rfc3339(&cfg.league.start_at).is_err() {
        st.errors.push(format!("league.start_at 형식 오류 (RFC3339 필요): {}", cfg.league.start_at));
    }
    if cfg.league.resolve != "auto" && cfg.league.resolve != "fixed" {
        st.errors.push(format!("league.resolve 는 auto | fixed 중 하나여야 함: {}", cfg.league.resolve));
    }
    if cfg.league.resolve == "fixed" && is_tbd(&cfg.league.trade_id) {
        st.disabled_features.push(DisabledFeature {
            feature: "price_check".into(),
            reason: "league.resolve = fixed 인데 league.trade_id 가 TBD".into(),
        });
    }
    for p in &cfg.league.exclude_patterns {
        if regex::Regex::new(p).is_err() {
            st.errors.push(format!("league.exclude_patterns 정규식 오류: {p}"));
        }
    }
    if cfg.stage.starter_until_day >= cfg.stage.mid_until_day {
        st.errors.push("stage.starter_until_day 는 stage.mid_until_day 보다 작아야 함".into());
    }
    if !(0.0..=1.0).contains(&cfg.price_check.stat_min_ratio) || !(0.0..=1.0).contains(&cfg.price_check.relax_min_ratio) {
        st.errors.push("price_check.*_ratio 는 0~1 사이여야 함".into());
    }
    if cfg.trade.limits.max_requests_per_check == 0 {
        st.disabled_features.push(DisabledFeature {
            feature: "price_check".into(),
            reason: "trade.limits.max_requests_per_check = 0".into(),
        });
    }
    if crate::trade::ratelimit::parse_rule_triplet(&cfg.trade.limits.fallback_rate_limit).is_none() {
        st.errors.push(format!(
            "trade.limits.fallback_rate_limit 형식 오류 (\"요청수:초:페널티초\"): {}",
            cfg.trade.limits.fallback_rate_limit
        ));
    }
    if cfg.economy.types.is_tbd() && cfg.economy.types_fallback.is_empty() {
        st.disabled_features.push(DisabledFeature {
            feature: "economy".into(),
            reason: "economy.types 가 TBD 이고 types_fallback 도 비어 있음".into(),
        });
    }
    if !cfg.trade.hosts.contains_key("default") {
        st.errors.push("trade.hosts.default 가 없음".into());
    }
    if cfg.llm.enabled && !cfg.llm.allowed_models.is_empty() && !cfg.llm.allowed_models.contains(&cfg.llm.model) {
        st.warnings.push(format!("llm.model ({}) 이 llm.allowed_models 에 없음", cfg.llm.model));
    }
    if cfg.craftofexile.enabled && !cfg.craftofexile.files.contains_key("data") {
        st.disabled_features.push(DisabledFeature {
            feature: "craft".into(),
            reason: "craftofexile.files.data 가 없음 → 모드 가중치 데이터 없음".into(),
        });
    }
    st
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn finds_nested_tbd() {
        let v = json!({"league": {"trade_id": "TBD", "x": "a"}, "economy": {"types": "TBD"}, "meta": {"tbd": ["TBD"]}});
        assert_eq!(find_tbd_keys(&v), vec!["economy.types", "league.trade_id"]);
    }
}
