//! 옵션 문장 한 줄 처리: 수치 범위 "87(85-99)" 분리, 줄 끝 표시 "(rune)" 처리, 사전 매칭

use once_cell::sync::Lazy;
use regex::Regex;

use super::lang::{ClientStrings, Marker};
use super::types::{ModKind, StatValue};
use crate::gamedata::stats::find_numbers;
use crate::gamedata::GameData;

static RANGE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?<v>[+-]?\d+(?:\.\d+)?)\((?<a>[+-]?\d+(?:\.\d+)?)-(?<b>[+-]?\d+(?:\.\d+)?)\)").unwrap()
});
static TRAILING_MARKER: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s*\(([^()\d]+)\)\s*$").unwrap());

/// 범위 표기를 걷어낸 결과
#[derive(Debug, Clone, PartialEq)]
pub struct CleanLine {
    pub text: String,
    /// 정리된 문장 안에서 값의 시작 위치 → 범위
    pub ranges_at: Vec<(usize, (f64, f64))>,
    pub marker: Option<Marker>,
}

/// "Adds 5(1-5) to 82(62-89) Lightning Damage (desecrated)" →
/// text "Adds 5 to 82 Lightning Damage", ranges [(1,5),(62,89)], marker Desecrated
pub fn clean_line(cs: &ClientStrings, line: &str) -> CleanLine {
    let mut s = line.trim().to_string();
    if let Some(stripped) = s.strip_suffix(cs.unscalable_value) {
        s = stripped.to_string();
    } else if let Some(idx) = s.find(" — ") {
        // 다른 언어/변형의 "— Unscalable Value"
        s.truncate(idx);
    }
    // 줄 끝 표시는 여러 개일 수 있다: "... (augmented) (desecrated)"
    let mut marker = None;
    while let Some(c) = TRAILING_MARKER.captures(&s) {
        let word = c.get(1).unwrap().as_str().to_string();
        let whole = c.get(0).unwrap();
        match cs.marker(&word) {
            Some(m) => {
                if !matches!(m, Marker::Ignore) && marker.is_none() {
                    marker = Some(m);
                }
                s.truncate(whole.start());
            }
            None => break,
        }
    }
    let mut out = String::with_capacity(s.len());
    let mut ranges_at = vec![];
    let mut last = 0;
    for c in RANGE.captures_iter(&s) {
        let m = c.get(0).unwrap();
        out.push_str(&s[last..m.start()]);
        let v = c.name("v").unwrap().as_str();
        let a: f64 = c["a"].parse().unwrap_or(0.0);
        let b: f64 = c["b"].parse().unwrap_or(0.0);
        ranges_at.push((out.len(), (a.min(b), a.max(b))));
        out.push_str(v);
        last = m.end();
    }
    out.push_str(&s[last..]);
    CleanLine { text: out.trim().to_string(), ranges_at, marker }
}

/// 정리된 줄 → StatValue (사전 매칭 포함)
pub fn to_stat_value(gd: &GameData, cs: &ClientStrings, clean: &CleanLine, kind: ModKind) -> StatValue {
    let nums = find_numbers(&clean.text);
    let ranges: Vec<Option<(f64, f64)>> = nums
        .iter()
        .map(|(s, e, _)| clean.ranges_at.iter().find(|(p, _)| *p + 1 >= *s && *p < *e).map(|(_, r)| *r))
        .collect();
    let m = gd.stats.match_line(cs.lang, &clean.text);
    match m {
        Some(m) => {
            let e = &gd.stats.entries[m.entry];
            let mut value = if m.values.is_empty() {
                None
            } else {
                Some(m.values.iter().sum::<f64>() / m.values.len() as f64)
            };
            if m.negate {
                value = value.map(|v| -v);
            }
            // 범위는 템플릿 자리(#)의 값에만 맞춘다
            let ranges = if m.values.len() == nums.len() { ranges } else { vec![None; m.values.len()] };
            StatValue {
                text: clean.text.clone(),
                template: m.template,
                stat_id: e.id.clone(),
                trade_id: e.trade_id(kind.trade_key()).map(String::from),
                ref_text: Some(e.ref_text.clone()),
                values: m.values,
                ranges,
                negate: m.negate,
                value,
            }
        }
        None => {
            let (tpl, values) = crate::gamedata::stats::to_template(&clean.text);
            let value = values.first().copied();
            StatValue {
                text: clean.text.clone(),
                template: tpl,
                stat_id: None,
                trade_id: None,
                ref_text: None,
                values,
                ranges,
                negate: false,
                value,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::lang::en::EN;

    #[test]
    fn cleans_ranges_and_markers() {
        let c = clean_line(&EN, "Adds 5(1-5) to 82(62-89) Lightning Damage (desecrated)");
        assert_eq!(c.text, "Adds 5 to 82 Lightning Damage");
        assert_eq!(c.ranges_at.len(), 2);
        assert_eq!(c.ranges_at[1].1, (62.0, 89.0));
        assert_eq!(c.marker, Some(Marker::Kind(ModKind::Desecrated)));

        let c = clean_line(&EN, "48(50-46)% reduced Duration of Bleeding on You");
        assert_eq!(c.text, "48% reduced Duration of Bleeding on You");
        assert_eq!(c.ranges_at[0].1, (46.0, 50.0));

        let c = clean_line(&EN, "Area has patches of Shocked Ground — Unscalable Value");
        assert_eq!(c.text, "Area has patches of Shocked Ground");

        let c = clean_line(&EN, "36% increased Physical Damage (rune)");
        assert_eq!(c.marker, Some(Marker::Kind(ModKind::Rune)));
        assert_eq!(c.text, "36% increased Physical Damage");

        let c = clean_line(&EN, "+4.4(3.81-4.4)% to Critical Hit Chance");
        assert_eq!(c.text, "+4.4% to Critical Hit Chance");
    }
}
