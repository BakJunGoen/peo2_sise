//! 잠재력 점수 (§6.1)
//!
//! score = Σ(규칙 점수) + 베이스 점수 + 티어 점수 + 빈 칸 보너스 + 시너지 − 감점 → 0~100 정규화 → S/A/B/C
//! 결과에는 점수 근거(맞은 규칙 목록)를 항상 함께 담는다.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::meta_base::MetaLookup;
use super::profile::{Profile, Stage};
use super::rules::{eval, EvalCtx};
use crate::config::season::GradeThresholds;
use crate::parser::types::{ModLine, ParsedItem, Rarity};
use crate::trade::query::pseudo;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct ScoreReason {
    pub id: String,
    pub label: String,
    pub points: f64,
    /// rule | base | tier | open | synergy | penalty
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct BaseEvaluation {
    pub base: String,
    pub meta: MetaLookup,
    pub top_tier_ilvl: u32,
    pub top_tier_ilvl_ok: bool,
    /// 최상위 티어 ilvl 출처: craftofexile | fallback
    pub ilvl_source: String,
    pub quality: Option<u32>,
    pub sockets: Option<u32>,
    pub corrupted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct ModHighlight {
    pub text: String,
    pub tier: Option<u32>,
    pub max_tier: Option<u32>,
    pub affix: Option<String>,
    pub weight: f64,
    /// good | ok | weak
    pub quality: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct AnalysisResult {
    pub stage: Stage,
    pub score: f64,
    pub raw_score: f64,
    /// S | A | B | C
    pub grade: String,
    pub reasons: Vec<ScoreReason>,
    pub base: BaseEvaluation,
    pub mods: Vec<ModHighlight>,
    pub open_prefixes: Option<u8>,
    pub open_suffixes: Option<u8>,
    pub open_affixes: u8,
    /// sell_now | craft | hold | vendor
    pub recommendation: String,
    pub recommendation_ko: String,
    /// 화면 표시용 요약 (✔/✘ 줄)
    pub summary_lines: Vec<String>,
    pub tier_info_missing: bool,
    pub notes: Vec<String>,
}

pub struct ScoreInput<'a> {
    pub item: &'a ParsedItem,
    pub profile: &'a Profile,
    pub stage: Stage,
    pub meta: MetaLookup,
    pub thresholds: &'a GradeThresholds,
    /// 베이스·모드 데이터로 계산한 최상위 티어 ilvl (없으면 fallback)
    pub top_tier_ilvl: Option<u32>,
    pub top_tier_fallback: u32,
    /// 옵션별 최대 티어 수 (Craft of Exile 데이터)
    pub max_tier_of: &'a dyn Fn(&ModLine) -> Option<u32>,
}

pub fn grade_of(score: f64, t: &GradeThresholds) -> &'static str {
    if score >= t.s {
        "S"
    } else if score >= t.a {
        "A"
    } else if score >= t.b {
        "B"
    } else {
        "C"
    }
}

pub fn score(input: ScoreInput) -> AnalysisResult {
    let item = input.item;
    let prof = input.profile;
    let cat = item.category.as_deref();
    let ps = pseudo(item);
    let (top_ilvl, ilvl_source) = match input.top_tier_ilvl {
        Some(v) => (v, "craftofexile"),
        None => (input.top_tier_fallback, "fallback"),
    };
    let top_ok = item.item_level.map(|i| i >= top_ilvl).unwrap_or(false);
    let ctx = EvalCtx { item, pseudo: &ps, base_grade: input.meta.grade.as_deref(), top_tier_ilvl_ok: top_ok };
    let mut reasons: Vec<ScoreReason> = vec![];
    let mut notes = vec![];

    // 규칙
    for r in prof.all_rules_for(cat) {
        if eval(&r.when, &ctx) {
            reasons.push(ScoreReason { id: r.id.clone(), label: r.reason_ko.clone(), points: r.score, kind: "rule".into() });
        }
    }
    // 베이스 점수
    if let Some(g) = &input.meta.grade {
        let pts = prof.base_grade_points.get(g).copied().unwrap_or(match g.as_str() {
            "S" => 20.0,
            "A" => 10.0,
            _ => 0.0,
        });
        if pts != 0.0 {
            let usage = input.meta.usage_pct.map(|u| format!(" · 사용률 {u:.1}%")).unwrap_or_default();
            reasons.push(ScoreReason { id: "base_grade".into(), label: format!("메타 베이스 {g}{usage}"), points: pts, kind: "base".into() });
        }
    }
    if top_ok && prof.top_tier_ilvl_points != 0.0 && matches!(item.rarity, Rarity::Normal | Rarity::Magic | Rarity::Rare) {
        reasons.push(ScoreReason {
            id: "top_tier_ilvl".into(),
            label: format!("ilvl {} — 최상위 티어 가능 (기준 {top_ilvl})", item.item_level.unwrap_or(0)),
            points: prof.top_tier_ilvl_points,
            kind: "base".into(),
        });
    }
    // 티어 점수
    let mut highlights = vec![];
    let mut tier_missing = false;
    for m in item.mods.iter().filter(|m| m.kind.takes_affix_slot()) {
        let st = m.stats.iter().find(|s| s.trade_id.is_some()).or(m.stats.first());
        let w = st.map(|s| prof.weight_for(cat, s.stat_id.as_deref(), s.trade_id.as_deref())).unwrap_or(prof.default_stat_weight);
        let max_t = (input.max_tier_of)(m);
        let quality;
        match m.tier {
            Some(t) => {
                let maxt = max_t.unwrap_or(t.max(8)).max(t);
                let frac = (maxt - t + 1) as f64 / maxt as f64;
                let pts = frac * w;
                quality = if t <= 2 && w >= prof.default_stat_weight { "good" } else if frac >= 0.5 { "ok" } else { "weak" };
                if pts.abs() >= 0.05 {
                    reasons.push(ScoreReason { id: format!("tier:{}", m.mod_name.clone().unwrap_or_else(|| m.text())), label: format!("T{t}/{maxt} {}", m.text()), points: round1(pts), kind: "tier".into() });
                }
            }
            None => {
                tier_missing = true;
                quality = if w > prof.default_stat_weight { "ok" } else { "weak" };
                // 티어를 모르면 가치의 절반만 인정
                let pts = 0.5 * w;
                if pts.abs() >= 0.05 {
                    reasons.push(ScoreReason { id: format!("mod:{}", m.text()), label: format!("{} (티어 정보 없음)", m.text()), points: round1(pts), kind: "tier".into() });
                }
            }
        }
        highlights.push(ModHighlight {
            text: m.text(),
            tier: m.tier,
            max_tier: max_t,
            affix: m.generation.map(|a| format!("{a:?}").to_lowercase()),
            weight: w,
            quality: quality.into(),
        });
    }
    if !item.flags.has_advanced && matches!(item.rarity, Rarity::Rare | Rarity::Magic) {
        notes.push("티어 정보 없음 (Ctrl+Alt+C 고급 설명을 얻지 못함)".into());
    }
    // 빈 칸 보너스
    if !item.flags.corrupted && item.open_affixes > 0 && prof.open_affix_coef != 0.0 && !item.flags.unidentified {
        reasons.push(ScoreReason {
            id: "open_affix".into(),
            label: format!("빈 칸 {}개 → 강화 여지", item.open_affixes),
            points: round1(prof.open_affix_coef * item.open_affixes as f64),
            kind: "open".into(),
        });
    }
    // 시너지 / 감점
    for r in &prof.synergies {
        if eval(&r.when, &ctx) {
            reasons.push(ScoreReason { id: r.id.clone(), label: r.reason_ko.clone(), points: r.score, kind: "synergy".into() });
        }
    }
    for r in &prof.penalties {
        if eval(&r.when, &ctx) {
            reasons.push(ScoreReason { id: r.id.clone(), label: r.reason_ko.clone(), points: -r.score.abs(), kind: "penalty".into() });
        }
    }

    let raw: f64 = reasons.iter().map(|r| r.points).sum();
    let scale = if prof.score_scale > 0.0 { prof.score_scale } else { 100.0 };
    let score = (raw / scale * 100.0).clamp(0.0, 100.0).round();
    let grade = grade_of(score, input.thresholds).to_string();

    // 추천
    let can_craft = !item.flags.corrupted && item.open_affixes > 0 && matches!(item.rarity, Rarity::Rare | Rarity::Magic | Rarity::Normal);
    let (rec, rec_ko) = match (grade.as_str(), can_craft) {
        ("S" | "A", true) if prof.craft.sell_bias < 0.7 => ("craft", "강화 가이드 확인 (강화 여지 있음)"),
        ("S" | "A", _) => ("sell_now", "바로 판매 추천"),
        ("B", true) if input.stage != Stage::Starter => ("hold", "시세 확인 후 판단 (싸게 강화할 수 있으면 강화)"),
        ("B", _) => ("sell_now", "시세가 있으면 판매"),
        _ => ("vendor", "상점 판매/분해 추천"),
    };

    // 요약 줄
    let mut summary = vec![];
    let base_line = match (&input.meta.grade, input.meta.usage_pct) {
        (Some(g), Some(u)) => format!("✔ 베이스: {} — 메타 {g} ({u:.1}%)", item.base_type),
        (Some(g), None) => format!("✔ 베이스: {} — 메타 {g}", item.base_type),
        _ => format!("· 베이스: {} — 메타 정보 없음", item.base_type),
    };
    summary.push(base_line);
    if matches!(item.rarity, Rarity::Normal | Rarity::Magic | Rarity::Rare) {
        summary.push(format!(
            "{} ilvl {} {}",
            if top_ok { "✔" } else { "✘" },
            item.item_level.unwrap_or(0),
            if top_ok { "(최상위 티어 가능)".to_string() } else { format!("(최상위 티어는 {top_ilvl} 이상)") }
        ));
    }
    for h in highlights.iter().filter(|h| h.quality == "good").take(4) {
        summary.push(format!("✔ T{} {}", h.tier.unwrap_or(0), h.text));
    }
    if let (Some(p), Some(s)) = (item.open_prefixes, item.open_suffixes) {
        if !item.flags.corrupted && p + s > 0 {
            summary.push(format!("✔ 빈 칸: 접두 {p}, 접미 {s} → 강화 여지 있음"));
        }
    } else if item.open_affixes > 0 && !item.flags.corrupted {
        summary.push(format!("✔ 빈 칸 약 {}개", item.open_affixes));
    }
    for r in reasons.iter().filter(|r| r.kind == "penalty") {
        summary.push(format!("✘ {}", r.label));
    }
    if item.flags.corrupted {
        summary.push("✘ 타락 — 더 강화할 수 없음".into());
    }
    if input.meta.low_sample && input.meta.source == "ninja" {
        notes.push(format!("메타 표본 적음 ({}명)", input.meta.sample_size));
    }

    AnalysisResult {
        stage: input.stage,
        score,
        raw_score: round1(raw),
        grade,
        reasons,
        base: BaseEvaluation {
            base: item.base_ref.clone().unwrap_or_else(|| item.base_type.clone()),
            meta: input.meta,
            top_tier_ilvl: top_ilvl,
            top_tier_ilvl_ok: top_ok,
            ilvl_source: ilvl_source.into(),
            quality: item.quality,
            sockets: item.sockets,
            corrupted: item.flags.corrupted,
        },
        mods: highlights,
        open_prefixes: item.open_prefixes,
        open_suffixes: item.open_suffixes,
        open_affixes: item.open_affixes,
        recommendation: rec.into(),
        recommendation_ko: rec_ko.into(),
        summary_lines: summary,
        tier_info_missing: tier_missing,
        notes,
    }
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}
