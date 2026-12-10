//! LLM 응답 스키마 (§7.4) — 받은 텍스트를 serde 로 검증한다.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct Opportunity {
    pub idea: String,
    /// low | mid | high
    pub confidence: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct LlmAdvice {
    pub summary_ko: String,
    #[serde(default)]
    pub highlights: Vec<String>,
    #[serde(default)]
    pub concerns: Vec<String>,
    #[serde(default)]
    pub extra_opportunities: Vec<Opportunity>,
    /// sell_now | craft | hold | vendor
    pub recommendation: String,
}

pub const JSON_SCHEMA_HINT: &str = r#"{ "summary_ko": "…", "highlights": ["…"], "concerns": ["…"],
  "extra_opportunities": [{ "idea": "…", "confidence": "low|mid|high" }],
  "recommendation": "sell_now|craft|hold|vendor" }"#;

/// 텍스트에서 JSON 객체를 꺼내 검증한다 (코드 블록, 앞뒤 설명 허용)
pub fn parse_advice(text: &str) -> Result<LlmAdvice, String> {
    let t = text.trim();
    let start = t.find('{').ok_or("JSON 객체 없음")?;
    let end = t.rfind('}').ok_or("JSON 객체 없음")?;
    if end <= start {
        return Err("JSON 범위 오류".into());
    }
    let mut a: LlmAdvice = serde_json::from_str(&t[start..=end]).map_err(|e| format!("JSON 검증 실패: {e}"))?;
    if a.summary_ko.trim().is_empty() {
        return Err("summary_ko 비어 있음".into());
    }
    if !["sell_now", "craft", "hold", "vendor"].contains(&a.recommendation.as_str()) {
        return Err(format!("recommendation 값 오류: {}", a.recommendation));
    }
    for o in &mut a.extra_opportunities {
        if !["low", "mid", "high"].contains(&o.confidence.as_str()) {
            o.confidence = "low".into();
        }
    }
    a.highlights.truncate(5);
    a.concerns.truncate(5);
    a.extra_opportunities.truncate(3);
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fenced_json() {
        let t = "결과입니다\n```json\n{\"summary_ko\":\"좋음\",\"highlights\":[\"a\"],\"concerns\":[],\"extra_opportunities\":[{\"idea\":\"x\",\"confidence\":\"???\"}],\"recommendation\":\"craft\"}\n```";
        let a = parse_advice(t).unwrap();
        assert_eq!(a.recommendation, "craft");
        assert_eq!(a.extra_opportunities[0].confidence, "low");
        assert!(parse_advice("{\"summary_ko\":\"x\",\"recommendation\":\"buy\"}").is_err());
        assert!(parse_advice("no json").is_err());
    }
}
