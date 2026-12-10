//! 베이스 아이템 사전 (data-builder 출력 `bases.json`, EE2 items.ndjson 기반)

use std::collections::HashMap;

use serde::Deserialize;

use crate::parser::types::Lang;

#[derive(Debug, Clone, Deserialize)]
pub struct BaseEntry {
    #[serde(rename = "ref", default)]
    pub ref_name: String,
    /// ITEM | UNIQUE | GEM
    pub ns: String,
    pub cat: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(rename = "tradeTag")]
    pub trade_tag: Option<String>,
    /// 유니크의 베이스 이름 (영어)
    pub unique: Option<String>,
    pub map: Option<u32>,
    pub names: HashMap<String, String>,
}

impl BaseEntry {
    pub fn name(&self, lang: Lang) -> &str {
        self.names.get(lang.code()).or_else(|| self.names.get("en")).map(String::as_str).unwrap_or(&self.ref_name)
    }
}

#[derive(Debug, Deserialize)]
struct BasesFile {
    items: Vec<BaseEntry>,
}

#[derive(Debug, Default)]
pub struct BaseDb {
    pub entries: Vec<BaseEntry>,
    by_name: HashMap<(Lang, String), Vec<usize>>,
    by_ref: HashMap<String, Vec<usize>>,
    by_trade_tag: HashMap<String, usize>,
}

impl BaseDb {
    pub fn from_json(text: &str) -> anyhow::Result<BaseDb> {
        let f: BasesFile = serde_json::from_str(text)?;
        Ok(Self::from_entries(f.items))
    }

    pub fn from_entries(entries: Vec<BaseEntry>) -> BaseDb {
        let mut db = BaseDb { entries, ..Default::default() };
        for (i, e) in db.entries.iter().enumerate() {
            for lang in Lang::all() {
                if let Some(n) = e.names.get(lang.code()) {
                    db.by_name.entry((lang, n.clone())).or_default().push(i);
                }
            }
            db.by_ref.entry(e.ref_name.clone()).or_default().push(i);
            if let Some(t) = &e.trade_tag {
                db.by_trade_tag.entry(t.clone()).or_insert(i);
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

    /// 이름이 정확히 일치하는 항목 (ITEM/GEM 우선, UNIQUE 는 제외)
    pub fn find_base(&self, lang: Lang, name: &str) -> Option<&BaseEntry> {
        let idx = self.by_name.get(&(lang, name.to_string()))?;
        idx.iter().map(|&i| &self.entries[i]).find(|e| e.ns != "UNIQUE")
    }

    /// 유니크 이름 + (선택) 베이스로 찾기
    pub fn find_unique(&self, lang: Lang, name: &str, base_ref: Option<&str>) -> Option<&BaseEntry> {
        let idx = self.by_name.get(&(lang, name.to_string()))?;
        let mut it = idx.iter().map(|&i| &self.entries[i]).filter(|e| e.ns == "UNIQUE");
        match base_ref {
            Some(b) => {
                let all: Vec<_> = it.collect();
                all.iter().find(|e| e.unique.as_deref() == Some(b)).copied().or_else(|| all.first().copied())
            }
            None => it.next(),
        }
    }

    pub fn find_by_ref(&self, ref_name: &str) -> Option<&BaseEntry> {
        let idx = self.by_ref.get(ref_name)?;
        idx.iter().map(|&i| &self.entries[i]).find(|e| e.ns != "UNIQUE").or_else(|| idx.first().map(|&i| &self.entries[i]))
    }

    pub fn find_by_trade_tag(&self, tag: &str) -> Option<&BaseEntry> {
        self.by_trade_tag.get(tag).map(|&i| &self.entries[i])
    }

    /// 매직 아이템 이름("Crackling Temple Maul of the Brute")에서 가장 긴 베이스 이름을 찾는다.
    pub fn find_in_text(&self, lang: Lang, text: &str) -> Option<&BaseEntry> {
        let mut best: Option<(usize, &BaseEntry)> = None;
        for e in &self.entries {
            if e.ns != "ITEM" {
                continue;
            }
            let Some(n) = e.names.get(lang.code()) else { continue };
            if n.chars().count() < 3 || !text.contains(n.as_str()) {
                continue;
            }
            // 단어 경계 확인 (영어만): "Ring" 이 "Ringmail" 에 걸리지 않게
            if lang == Lang::En && !word_bounded(text, n) {
                continue;
            }
            let len = n.chars().count();
            if best.map(|(l, _)| len > l).unwrap_or(true) {
                best = Some((len, e));
            }
        }
        best.map(|(_, e)| e)
    }
}

fn word_bounded(text: &str, needle: &str) -> bool {
    let mut start = 0;
    while let Some(pos) = text[start..].find(needle) {
        let a = start + pos;
        let b = a + needle.len();
        let before_ok = a == 0 || !text[..a].chars().last().map(|c| c.is_alphanumeric()).unwrap_or(false);
        let after_ok = b >= text.len() || !text[b..].chars().next().map(|c| c.is_alphanumeric()).unwrap_or(false);
        if before_ok && after_ok {
            return true;
        }
        start = a + 1;
        while !text.is_char_boundary(start) {
            start += 1;
        }
    }
    false
}
