//! LLM 프롬프트 (§7.4). 숫자는 LLM 이 만들지 않는다 — 계산 결과를 해설만 하게 한다.
//! 계정/캐릭터/판매자 정보는 넣지 않는다 (§7.5).

use serde_json::json;

use super::schema::JSON_SCHEMA_HINT;
use crate::analysis::AnalysisResult;
use crate::parser::types::ParsedItem;
use crate::trade::PriceCheckResult;

pub fn system_append() -> String {
    format!(
        "너는 Path of Exile 2 아이템 감정 보조다. 규칙:\n\
         1) 도구(파일, 터미널, 웹)를 절대 쓰지 마라.\n\
         2) 확률·비용·시세·점수 숫자를 새로 만들지 마라. 주어진 계산 결과만 인용하라.\n\
         3) 한국어로, 짧게 답하라.\n\
         4) 아래 JSON 형식으로만 답하라. 다른 문장은 쓰지 마라.\n{JSON_SCHEMA_HINT}"
    )
}

/// 아이템 원문에서 메모(가격) 줄은 뺀다
fn sanitized_text(item: &ParsedItem) -> String {
    item.raw_text.lines().filter(|l| !l.trim_start().starts_with("Note:") && !l.trim_start().starts_with("메모:")).collect::<Vec<_>>().join("\n")
}

pub fn build_prompt(item: &ParsedItem, analysis: &AnalysisResult, price: Option<&PriceCheckResult>, extra: Option<&str>) -> String {
    let mods: Vec<_> = item
        .mods
        .iter()
        .map(|m| json!({ "kind": format!("{:?}", m.kind), "affix": m.generation, "tier": m.tier, "text": m.text() }))
        .collect();
    let summary = json!({
        "item": {
            "class": item.category, "rarity": format!("{:?}", item.rarity), "base": item.base_ref.clone().unwrap_or(item.base_type.clone()),
            "ilvl": item.item_level, "quality": item.quality, "corrupted": item.flags.corrupted, "fractured": item.flags.fractured,
            "openPrefixes": item.open_prefixes, "openSuffixes": item.open_suffixes, "mods": mods,
        },
        "stage": analysis.stage,
        "ruleEngine": {
            "score": analysis.score, "grade": analysis.grade, "recommendation": analysis.recommendation,
            "reasons": analysis.reasons.iter().map(|r| format!("{} ({:+})", r.label, r.points)).collect::<Vec<_>>(),
            "baseMeta": analysis.base.meta.grade, "topTierIlvlOk": analysis.base.top_tier_ilvl_ok,
        },
        "price": price.map(|p| json!({ "display": p.display, "range": p.range_display, "confidence": p.confidence, "listings": p.stats.as_ref().map(|s| s.count) })),
    });
    let mut s = format!(
        "다음 아이템을 감정해 줘. 룰 엔진 결과를 바탕으로 해설하고, 놓친 기회나 주의점이 있으면 덧붙여.\n\n[계산 결과 JSON]\n{}\n\n[클립보드 원문]\n{}\n",
        serde_json::to_string_pretty(&summary).unwrap_or_default(),
        sanitized_text(item)
    );
    if let Some(e) = extra {
        s.push_str("\n[강화 가이드 요약]\n");
        s.push_str(e);
        s.push('\n');
    }
    s.push_str("\nJSON 형식으로만 답해.");
    s
}

pub fn retry_prompt(err: &str) -> String {
    format!("앞의 답이 형식 검증에 실패했다 ({err}). 설명 없이 다음 JSON 형식으로만 다시 답해:\n{JSON_SCHEMA_HINT}")
}
