//! 시즌 설정 구조체 — `config/seasons/<season>.toml` 과 1:1로 대응한다 (§17).
//! 모든 필드는 `#[serde(default)]` 이므로 파일에 없는 키는 `defaults.rs` 의 코드 기본값을 쓴다.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

use super::constants::TBD;

/// 문자열 "TBD" 또는 문자열 목록. (예: `economy.types = "TBD"` → 나중에 배열로 교체)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(untagged)]
#[ts(export, export_to = "../../src/bindings/")]
pub enum StringOrList {
    One(String),
    Many(Vec<String>),
}

impl StringOrList {
    pub fn is_tbd(&self) -> bool {
        matches!(self, StringOrList::One(s) if s == TBD)
    }
    /// TBD가 아니면 목록을 돌려준다.
    pub fn values(&self) -> Option<Vec<String>> {
        match self {
            StringOrList::One(s) if s == TBD => None,
            StringOrList::One(s) => Some(vec![s.clone()]),
            StringOrList::Many(v) => Some(v.clone()),
        }
    }
}

pub fn is_tbd(s: &str) -> bool {
    s.trim() == TBD || s.trim().is_empty()
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct RuntimeConfig {
    pub meta: MetaCfg,
    pub league: LeagueCfg,
    pub stage: StageCfg,
    pub http: HttpCfg,
    pub trade: TradeCfg,
    pub price_check: PriceCheckCfg,
    pub economy: EconomyCfg,
    pub currency_ids: BTreeMap<String, CurrencyIdCfg>,
    pub gamedata: GamedataCfg,
    pub analysis: AnalysisCfg,
    pub craft: CraftCfg,
    pub features: FeaturesCfg,
    pub craftofexile: CraftOfExileCfg,
    pub ninja_builds: NinjaBuildsCfg,
    pub llm: LlmCfg,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct MetaCfg {
    pub schema: u32,
    pub season_id: String,
    pub game: String,
    pub game_version: String,
    pub updated_at: String,
    pub usage: String,
    pub tbd: Vec<String>,
    pub provisional: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct LeagueCfg {
    pub display_name: String,
    pub trade_id: String,
    pub hardcore_trade_id: String,
    pub ninja_id: String,
    /// auto | fixed
    pub resolve: String,
    pub exclude_patterns: Vec<String>,
    pub fallback_id: String,
    /// 리그 시작 시각 (UTC, RFC3339)
    pub start_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct StageCfg {
    pub starter_until_day: u32,
    pub mid_until_day: u32,
    /// auto | starter | mid | end
    pub default: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct HttpCfg {
    pub app_name: String,
    pub user_agent_template: String,
    pub user_agent_contact: String,
    #[ts(type = "number")]
    pub timeout_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct TradeCfg {
    pub realm: String,
    /// 클라이언트 언어별 호스트: default / ko / en
    pub hosts: BTreeMap<String, String>,
    pub paths: TradePathsCfg,
    pub limits: TradeLimitsCfg,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct TradePathsCfg {
    pub search: String,
    pub fetch: String,
    pub exchange: String,
    pub data_leagues: String,
    pub data_stats: String,
    pub data_items: String,
    pub data_static: String,
    pub data_filters: String,
    pub web_search: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct TradeLimitsCfg {
    pub max_requests_per_check: u32,
    pub fetch_batch_size: u32,
    pub max_listings: u32,
    #[ts(type = "number")]
    pub cache_ttl_secs: u64,
    #[ts(type = "number")]
    pub data_cache_ttl_secs: u64,
    /// "요청수:초:페널티초"
    pub fallback_rate_limit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct PriceCheckCfg {
    pub stat_min_ratio: f64,
    pub relax_min_ratio: f64,
    pub max_stat_filters: u32,
    pub min_results_before_relax: u32,
    pub low_percentile: f64,
    pub outlier_method: String,
    pub dedupe_by_account: bool,
    pub online_only: bool,
    pub divine_display_threshold: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct EconomyCfg {
    pub provider: String,
    pub base_url: String,
    pub leagues_path: String,
    pub overview_path: String,
    pub types: StringOrList,
    pub types_fallback: Vec<String>,
    #[ts(type = "number")]
    pub poll_interval_min: u64,
    #[ts(type = "number")]
    pub manual_refresh_cooldown_min: u64,
    #[ts(type = "number")]
    pub stale_after_min: u64,
    #[ts(type = "number")]
    pub history_retention_days: u64,
    pub base_currency: String,
    pub fallback_provider: String,
}

impl EconomyCfg {
    /// TBD면 types_fallback 을 쓴다 (§17.3).
    pub fn effective_types(&self) -> Vec<String> {
        self.types.values().unwrap_or_else(|| self.types_fallback.clone())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct CurrencyIdCfg {
    pub trade: String,
    pub ninja: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct GamedataCfg {
    pub data_dir: String,
    pub languages: Vec<String>,
    pub ee2_repo: String,
    pub ee2_ref: String,
    pub ee2_data_path: String,
    pub mod_weights_source: String,
    pub max_tier_ilvl_fallback: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct AnalysisCfg {
    pub profiles_dir: String,
    pub meta_bases_file: String,
    pub meta_bases_override_file: String,
    pub grade_thresholds: GradeThresholds,
    pub tier1_is_best: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct GradeThresholds {
    #[serde(rename = "S")]
    pub s: f64,
    #[serde(rename = "A")]
    pub a: f64,
    #[serde(rename = "B")]
    pub b: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct CraftCfg {
    pub methods_file: String,
    pub sim_iterations: u32,
    pub target_price_percentile: f64,
    pub budget_cap_div: BudgetCap,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct BudgetCap {
    pub starter: f64,
    pub mid: f64,
    pub end: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct FeaturesCfg {
    pub craft_essence: bool,
    pub craft_omen: bool,
    pub craft_greater_perfect_orbs: bool,
    pub craft_fracture: bool,
    pub craft_desecration: bool,
    pub craft_vaal: bool,
}

impl FeaturesCfg {
    pub fn is_enabled(&self, key: &str) -> bool {
        match key {
            "" => true,
            "craft_essence" => self.craft_essence,
            "craft_omen" => self.craft_omen,
            "craft_greater_perfect_orbs" => self.craft_greater_perfect_orbs,
            "craft_fracture" => self.craft_fracture,
            "craft_desecration" => self.craft_desecration,
            "craft_vaal" => self.craft_vaal,
            _ => true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct CraftOfExileCfg {
    pub enabled: bool,
    pub base_url: String,
    pub page_path: String,
    #[ts(type = "number")]
    pub check_interval_hours: u64,
    pub cache_dir: String,
    pub expected_league: String,
    pub files: BTreeMap<String, CoeFileCfg>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct CoeFileCfg {
    pub path: String,
    pub var: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct NinjaBuildsCfg {
    pub enabled: bool,
    pub base_url: String,
    pub league_url: String,
    pub collector: String,
    pub ego_browser_command: String,
    pub collector_script: String,
    #[ts(type = "number")]
    pub refresh_hours: u64,
    pub max_characters: u32,
    pub min_level: u32,
    #[ts(type = "number")]
    pub request_delay_ms: u64,
    pub min_sample_for_confidence: u32,
    pub cache_dir: String,
    pub grade_rule: GradeRule,
    pub paths: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct GradeRule {
    pub s_top_n: u32,
    pub s_min_pct: f64,
    pub a_min_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct LlmCfg {
    pub enabled: bool,
    pub provider: String,
    pub command: String,
    pub args: Vec<String>,
    pub sandbox_dir: String,
    pub model: String,
    pub model_deep: String,
    pub allowed_models: Vec<String>,
    pub session_strategy: String,
    pub permission_policy: String,
    #[ts(type = "number")]
    pub timeout_ms: u64,
    pub json_retry: u32,
    pub daily_call_limit: u32,
    #[ts(type = "number")]
    pub cache_ttl_hours: u64,
    pub login_hint: String,
}
