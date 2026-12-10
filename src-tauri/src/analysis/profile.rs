//! 단계별 평가 프로필 (Starter / Mid / End) — `rules/profiles/<season>/{starter,mid,end}.yaml` (§5)

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::rules::Rule;
use crate::config::season::{is_tbd, StageCfg};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "../../src/bindings/")]
pub enum Stage {
    Starter,
    Mid,
    End,
}

impl Stage {
    pub fn key(&self) -> &'static str {
        match self {
            Stage::Starter => "starter",
            Stage::Mid => "mid",
            Stage::End => "end",
        }
    }
    pub fn parse(s: &str) -> Option<Stage> {
        match s.trim().to_ascii_lowercase().as_str() {
            "starter" | "1" => Some(Stage::Starter),
            "mid" | "2" => Some(Stage::Mid),
            "end" | "3" => Some(Stage::End),
            _ => None,
        }
    }
    pub fn all() -> [Stage; 3] {
        [Stage::Starter, Stage::Mid, Stage::End]
    }
    pub fn label_ko(&self) -> &'static str {
        match self {
            Stage::Starter => "리그 초반",
            Stage::Mid => "미드 게임",
            Stage::End => "엔드 게임",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct StageRecommendation {
    pub stage: Stage,
    /// 리그 시작 후 경과일 (시작 시각을 모르면 None)
    #[ts(type = "number | null")]
    pub days_since_start: Option<i64>,
    pub reason: String,
}

/// 리그 시작 후 경과일로 단계 추천 (§F6): 0~starter_until_day → Starter, ~mid_until_day → Mid, 이후 End
pub fn recommend_stage(cfg: &StageCfg, start_at: &str, now: DateTime<Utc>) -> StageRecommendation {
    if let Some(s) = Stage::parse(&cfg.default) {
        return StageRecommendation { stage: s, days_since_start: None, reason: format!("stage.default = {}", cfg.default) };
    }
    if is_tbd(start_at) {
        return StageRecommendation { stage: Stage::Starter, days_since_start: None, reason: "리그 시작 시각 미확정 → Starter".into() };
    }
    let Ok(start) = DateTime::parse_from_rfc3339(start_at) else {
        return StageRecommendation { stage: Stage::Starter, days_since_start: None, reason: "league.start_at 형식 오류 → Starter".into() };
    };
    let days = (now - start.with_timezone(&Utc)).num_days();
    let stage = if days <= cfg.starter_until_day as i64 {
        Stage::Starter
    } else if days <= cfg.mid_until_day as i64 {
        Stage::Mid
    } else {
        Stage::End
    };
    let reason = if days < 0 { format!("리그 시작 {}일 전 → Starter", -days) } else { format!("리그 {}일차", days) };
    StageRecommendation { stage, days_since_start: Some(days), reason }
}

/// 강화 가이드 성향
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct CraftPrefs {
    /// 쓸 수 있는 강화 방법 ID (methods.json)
    pub methods: Vec<String>,
    /// 목표로 삼을 최소 티어 (1 = 최상위). 이보다 좋은 티어만 "성공"으로 센다
    pub target_max_tier: u32,
    /// 즉시 판매 성향 (0~1). 높을수록 강화 기대 이익이 커야 강화를 추천
    pub sell_bias: f64,
    /// 손실 확률 상한. 넘으면 "위험 높음"
    pub max_loss_probability: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Profile {
    pub profile: String,
    pub label_ko: String,
    pub description_ko: String,
    /// 남은 접두/접미 칸 하나당 점수 (corrupted 면 0)
    pub open_affix_coef: f64,
    /// 가중치가 없는 옵션의 기본 가치
    pub default_stat_weight: f64,
    /// 옵션 가치 가중치: EE2 stat ID 또는 trade2 ID → 가중치 (티어 점수, 시세 검색 필터 선택에 사용)
    pub stat_weights: BTreeMap<String, f64>,
    /// 아이템 분류별 가중치 덮어쓰기
    pub class_stat_weights: BTreeMap<String, BTreeMap<String, f64>>,
    pub item_class_rules: BTreeMap<String, Vec<Rule>>,
    pub global_rules: Vec<Rule>,
    pub synergies: Vec<Rule>,
    pub penalties: Vec<Rule>,
    /// 0~100 정규화 기준 (원점수 / score_scale × 100)
    pub score_scale: f64,
    /// 베이스 메타 등급 점수
    pub base_grade_points: BTreeMap<String, f64>,
    pub top_tier_ilvl_points: f64,
    pub craft: CraftPrefs,
}

impl Profile {
    /// 옵션 가치 (분류별 → 전체 → 기본값)
    pub fn weight_for(&self, category: Option<&str>, stat_id: Option<&str>, trade_id: Option<&str>) -> f64 {
        let keys: Vec<&str> = [stat_id, trade_id].into_iter().flatten().collect();
        if let Some(c) = category {
            if let Some(m) = self.class_stat_weights.get(c) {
                for k in &keys {
                    if let Some(w) = m.get(*k) {
                        return *w;
                    }
                }
            }
        }
        for k in &keys {
            if let Some(w) = self.stat_weights.get(*k) {
                return *w;
            }
        }
        self.default_stat_weight
    }

    pub fn all_rules_for(&self, category: Option<&str>) -> Vec<&Rule> {
        let mut v: Vec<&Rule> = self.global_rules.iter().collect();
        if let Some(c) = category {
            if let Some(r) = self.item_class_rules.get(c) {
                v.extend(r.iter());
            }
        }
        v
    }

    /// 검증: 규칙 ID 중복, 빈 조건
    pub fn validate(&self) -> Vec<String> {
        let mut errs = vec![];
        let mut ids = std::collections::HashSet::new();
        let all = self.global_rules.iter().chain(self.synergies.iter()).chain(self.penalties.iter()).chain(self.item_class_rules.values().flatten());
        for r in all {
            if !ids.insert(r.id.clone()) {
                errs.push(format!("[{}] 규칙 ID 중복: {}", self.profile, r.id));
            }
            if r.when.is_empty() {
                errs.push(format!("[{}] 규칙 {} 조건 없음", self.profile, r.id));
            }
        }
        if self.score_scale <= 0.0 {
            errs.push(format!("[{}] score_scale 은 0보다 커야 함", self.profile));
        }
        errs
    }
}

#[derive(Debug, Clone, Default)]
pub struct ProfileSet {
    pub profiles: BTreeMap<Stage, Profile>,
    pub errors: Vec<String>,
}

impl ProfileSet {
    pub fn load(dir: &Path) -> ProfileSet {
        let mut set = ProfileSet::default();
        for st in Stage::all() {
            let p = dir.join(format!("{}.yaml", st.key()));
            match load_one(&p) {
                Ok(prof) => {
                    set.errors.extend(prof.validate());
                    set.profiles.insert(st, prof);
                }
                Err(e) => set.errors.push(format!("{}: {e:#}", p.display())),
            }
        }
        set
    }

    pub fn get(&self, st: Stage) -> Option<&Profile> {
        self.profiles.get(&st)
    }
}

fn load_one(p: &Path) -> Result<Profile> {
    let t = std::fs::read_to_string(p).context("파일 없음")?;
    serde_yaml::from_str(&t).context("YAML 형식 오류")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_by_days() {
        let cfg = StageCfg::default();
        let now = DateTime::parse_from_rfc3339("2026-12-15T00:00:00Z").unwrap().with_timezone(&Utc);
        assert_eq!(recommend_stage(&cfg, "2026-12-11T21:00:00Z", now).stage, Stage::Starter);
        let now = DateTime::parse_from_rfc3339("2026-12-25T00:00:00Z").unwrap().with_timezone(&Utc);
        assert_eq!(recommend_stage(&cfg, "2026-12-11T21:00:00Z", now).stage, Stage::Mid);
        let now = DateTime::parse_from_rfc3339("2027-02-01T00:00:00Z").unwrap().with_timezone(&Utc);
        assert_eq!(recommend_stage(&cfg, "2026-12-11T21:00:00Z", now).stage, Stage::End);
        assert_eq!(recommend_stage(&cfg, "TBD", now).stage, Stage::Starter);
        let fixed = StageCfg { default: "end".into(), ..StageCfg::default() };
        assert_eq!(recommend_stage(&fixed, "TBD", now).stage, Stage::End);
    }

    #[test]
    fn repo_profiles_load_and_validate() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../rules/profiles/poe2-1.0");
        let set = ProfileSet::load(&dir);
        assert!(set.errors.is_empty(), "{:?}", set.errors);
        assert_eq!(set.profiles.len(), 3);
        let s = set.get(Stage::Starter).unwrap();
        assert!(s.weight_for(Some("Boots"), Some("base_movement_velocity_+%"), None) > s.default_stat_weight);
    }
}
