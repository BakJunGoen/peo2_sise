//! 옵션 문장 ↔ stat ID 사전 (data-builder 출력 `stats.json`, EE2 stats.ndjson 기반)

use std::collections::HashMap;

use once_cell::sync::Lazy;
use regex::Regex;
use serde::Deserialize;

use crate::parser::types::Lang;

#[derive(Debug, Clone, Deserialize)]
pub struct Matcher {
    pub s: String,
    #[serde(default)]
    pub negate: bool,
    pub value: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StatEntry {
    pub id: Option<String>,
    #[serde(rename = "ref")]
    pub ref_text: String,
    #[serde(default = "one")]
    pub better: i32,
    /// "explicit" → ["explicit.stat_..."]
    #[serde(default)]
    pub trade: HashMap<String, Vec<String>>,
    #[serde(default)]
    pub matchers: HashMap<String, Vec<Matcher>>,
}

fn one() -> i32 {
    1
}

impl StatEntry {
    /// 옵션 종류(explicit/implicit/...)에 맞는 trade2 ID. 없으면 explicit → 아무거나.
    pub fn trade_id(&self, kind_key: &str) -> Option<&str> {
        self.trade
            .get(kind_key)
            .and_then(|v| v.first())
            .or_else(|| self.trade.get("explicit").and_then(|v| v.first()))
            .or_else(|| self.trade.values().find_map(|v| v.first()))
            .map(String::as_str)
    }
    pub fn pseudo_id(&self) -> Option<&str> {
        self.trade.get("pseudo").and_then(|v| v.first()).map(String::as_str)
    }
}

#[derive(Debug, Deserialize)]
struct StatsFile {
    stats: Vec<StatEntry>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StatMatch {
    pub entry: usize,
    pub negate: bool,
    pub template: String,
    pub values: Vec<f64>,
}

/// (항목 번호, negate, 고정 value)
type Hit = (usize, bool, Option<f64>);

#[derive(Debug, Default)]
pub struct StatDb {
    pub entries: Vec<StatEntry>,
    index: HashMap<Lang, HashMap<String, Vec<Hit>>>,
    by_id: HashMap<String, usize>,
    by_trade_num: HashMap<String, usize>,
}

static NUM: Lazy<Regex> = Lazy::new(|| Regex::new(r"[+-]?\d+(?:\.\d+)?").unwrap());
static THOUSANDS: Lazy<Regex> = Lazy::new(|| Regex::new(r"(\d),(\d{3})").unwrap());

/// 매처 문장 정규화: "+#" → "#", 공백 정리
fn norm_matcher(s: &str) -> String {
    s.replace("+#", "#").trim().to_string()
}

/// 숫자를 #으로 바꾼 템플릿과 숫자 목록
pub fn to_template(text: &str) -> (String, Vec<f64>) {
    let t = THOUSANDS.replace_all(text, "$1$2");
    let nums = find_numbers(&t);
    let mut values = vec![];
    let mut out = String::with_capacity(t.len());
    let mut last = 0;
    for (s, e, v) in nums {
        out.push_str(&t[last..s]);
        out.push('#');
        values.push(v);
        last = e;
    }
    out.push_str(&t[last..]);
    (out.trim().to_string(), values)
}

/// 숫자 위치 찾기. 부호(+/-)는 앞 글자가 숫자/문자가 아닐 때만 숫자에 포함한다 ("36-61" 의 '-' 는 구분자).
pub fn find_numbers(t: &str) -> Vec<(usize, usize, f64)> {
    NUM.find_iter(t)
        .map(|m| {
            let mut s = m.start();
            let bytes = t.as_bytes();
            if (bytes[s] == b'+' || bytes[s] == b'-') && s > 0 {
                let prev = t[..s].chars().last().unwrap_or(' ');
                if prev.is_alphanumeric() || prev == ')' {
                    s += 1;
                }
            }
            let v = t[s..m.end()].parse::<f64>().unwrap_or(0.0);
            (s, m.end(), v)
        })
        .collect()
}

impl StatDb {
    pub fn from_json(text: &str) -> anyhow::Result<StatDb> {
        let f: StatsFile = serde_json::from_str(text)?;
        Ok(Self::from_entries(f.stats))
    }

    pub fn from_entries(entries: Vec<StatEntry>) -> StatDb {
        let mut db = StatDb { entries, ..Default::default() };
        for (i, e) in db.entries.iter().enumerate() {
            for lang in Lang::all() {
                if let Some(ms) = e.matchers.get(lang.code()) {
                    let idx = db.index.entry(lang).or_default();
                    for m in ms {
                        idx.entry(norm_matcher(&m.s)).or_default().push((i, m.negate, m.value));
                    }
                }
            }
            if let Some(id) = &e.id {
                db.by_id.entry(id.clone()).or_insert(i);
            }
            for ids in e.trade.values() {
                for t in ids {
                    if let Some(num) = t.split('.').nth(1) {
                        db.by_trade_num.entry(num.to_string()).or_insert(i);
                    }
                }
            }
        }
        db
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn by_id(&self, id: &str) -> Option<&StatEntry> {
        self.by_id.get(id).map(|&i| &self.entries[i])
    }

    /// "explicit.stat_123" 또는 "stat_123" 으로 찾기
    pub fn by_trade_id(&self, trade_id: &str) -> Option<&StatEntry> {
        let num = trade_id.split('.').next_back().unwrap_or(trade_id);
        self.by_trade_num.get(num).map(|&i| &self.entries[i])
    }

    fn lookup(&self, lang: Lang, tpl: &str) -> Option<&Vec<(usize, bool, Option<f64>)>> {
        self.index.get(&lang)?.get(tpl)
    }

    /// "#" 템플릿 문장으로 직접 찾기 (Craft of Exile 모드 문장 → stat 연결용)
    pub fn lookup_template(&self, lang: Lang, tpl: &str) -> Option<&StatEntry> {
        let t = norm_matcher(tpl);
        self.lookup(lang, &t).and_then(|h| h.first()).map(|h| &self.entries[h.0])
    }

    /// 옵션 문장 한 줄(범위 표기 제거된 상태)을 사전에서 찾는다.
    pub fn match_line(&self, lang: Lang, text: &str) -> Option<StatMatch> {
        let (tpl, values) = to_template(text);
        if let Some(hits) = self.lookup(lang, &tpl) {
            let (entry, negate, _) = pick(hits, &values);
            return Some(StatMatch { entry, negate, template: tpl, values });
        }
        // 매처 안에 숫자가 그대로 들어 있는 경우 (예: "within 2 metres") → 일부 숫자를 원문으로 둔 조합을 시도
        let t = THOUSANDS.replace_all(text, "$1$2").into_owned();
        let nums = find_numbers(&t);
        let n = nums.len();
        if n == 0 || n > 5 {
            return None;
        }
        for mask in 1..(1u32 << n) {
            // mask 의 비트 = 원문으로 남길 숫자
            let mut out = String::new();
            let mut last = 0;
            let mut vals = vec![];
            for (i, (s, e, v)) in nums.iter().enumerate() {
                out.push_str(&t[last..*s]);
                if mask & (1 << i) != 0 {
                    out.push_str(t[*s..*e].trim_start_matches('+'));
                } else {
                    out.push('#');
                    vals.push(*v);
                }
                last = *e;
            }
            out.push_str(&t[last..]);
            let out = out.trim().to_string();
            if let Some(hits) = self.lookup(lang, &out) {
                let (entry, negate, _) = pick(hits, &vals);
                return Some(StatMatch { entry, negate, template: out, values: vals });
            }
        }
        None
    }
}

/// 같은 템플릿에 여러 항목이 있으면 고정 value 가 맞는 것 → 첫 번째
fn pick(hits: &[(usize, bool, Option<f64>)], values: &[f64]) -> (usize, bool, Option<f64>) {
    if let Some(v) = values.first() {
        if let Some(h) = hits.iter().find(|h| h.2.map(|x| (x - v.abs()).abs() < 1e-9).unwrap_or(false)) {
            return *h;
        }
    }
    *hits.iter().find(|h| h.2.is_none()).unwrap_or(&hits[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_extracts_numbers() {
        let (t, v) = to_template("Adds 5 to 82 Lightning Damage");
        assert_eq!(t, "Adds # to # Lightning Damage");
        assert_eq!(v, vec![5.0, 82.0]);
        let (t, v) = to_template("+87 to maximum Life");
        assert_eq!(t, "# to maximum Life");
        assert_eq!(v, vec![87.0]);
        let (t, v) = to_template("Physical Damage: 414-1,043");
        assert_eq!(t, "Physical Damage: #-#");
        assert_eq!(v, vec![414.0, 1043.0]);
        let (t, _) = to_template("생명력 최대치 +87");
        assert_eq!(t, "생명력 최대치 #");
    }
}
