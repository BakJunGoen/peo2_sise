//! 메타 베이스 표 (§F3-a): poe.ninja 빌드 집계(`meta/bases.<season>.json`) + 직접 관리 덮어쓰기(yaml)

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct MetaBaseEntry {
    /// 영어 베이스 이름
    pub base: String,
    pub count: u32,
    pub usage_pct: f64,
    /// S | A | B
    pub grade: String,
    pub avg_ilvl: f64,
    /// 자주 붙은 옵션 (trade/모드 ID 또는 문장) 상위 10개
    pub top_mods: Vec<String>,
    /// 주로 쓰는 직업 → 수
    pub classes: BTreeMap<String, u32>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct MetaBases {
    pub schema: u32,
    pub season: String,
    pub generated_at: String,
    pub source: String,
    pub league: String,
    /// 집계한 캐릭터 수
    pub sample_size: u32,
    /// 분류(슬롯) → 베이스 목록 (사용률 내림차순)
    pub slots: BTreeMap<String, Vec<MetaBaseEntry>>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
struct OverrideFile {
    slots: BTreeMap<String, Vec<MetaBaseEntry>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct MetaLookup {
    pub grade: Option<String>,
    pub usage_pct: Option<f64>,
    pub count: Option<u32>,
    pub sample_size: u32,
    pub low_sample: bool,
    /// ninja | override | none
    pub source: String,
    pub note: Option<String>,
    pub top_mods: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct MetaDb {
    pub auto: MetaBases,
    overrides: BTreeMap<String, Vec<MetaBaseEntry>>,
    pub errors: Vec<String>,
}

impl MetaDb {
    pub fn load(auto_file: &Path, override_file: &Path) -> MetaDb {
        let mut db = MetaDb::default();
        match std::fs::read_to_string(auto_file) {
            Ok(t) => match serde_json::from_str::<MetaBases>(t.trim_start_matches('\u{feff}')) {
                Ok(m) => db.auto = m,
                Err(e) => db.errors.push(format!("{} 형식 오류: {e}", auto_file.display())),
            },
            Err(_) => db.errors.push(format!("{} 없음 (빌드 데이터 수집 전)", auto_file.display())),
        }
        if let Ok(t) = std::fs::read_to_string(override_file) {
            match serde_yaml::from_str::<OverrideFile>(&t) {
                Ok(o) => db.overrides = o.slots,
                Err(e) => db.errors.push(format!("{} 형식 오류: {e}", override_file.display())),
            }
        }
        db
    }

    pub fn lookup(&self, category: Option<&str>, base_ref: Option<&str>, min_sample: u32) -> MetaLookup {
        let sample = self.auto.sample_size;
        let mut out = MetaLookup { grade: None, usage_pct: None, count: None, sample_size: sample, low_sample: sample < min_sample, source: "none".into(), note: None, top_mods: vec![] };
        let (Some(cat), Some(base)) = (category, base_ref) else { return out };
        if let Some(e) = self.overrides.get(cat).and_then(|v| v.iter().find(|e| e.base == base)) {
            out.grade = Some(e.grade.clone()).filter(|g| !g.is_empty());
            out.source = "override".into();
            out.note = Some(e.note.clone()).filter(|n| !n.is_empty());
            out.top_mods = e.top_mods.clone();
            // 자동 집계 값이 있으면 사용률은 그쪽 것
            if let Some(a) = self.auto.slots.get(cat).and_then(|v| v.iter().find(|x| x.base == base)) {
                out.usage_pct = Some(a.usage_pct);
                out.count = Some(a.count);
            }
            return out;
        }
        if let Some(e) = self.auto.slots.get(cat).and_then(|v| v.iter().find(|e| e.base == base)) {
            out.grade = Some(e.grade.clone());
            out.usage_pct = Some(e.usage_pct);
            out.count = Some(e.count);
            out.source = "ninja".into();
            out.top_mods = e.top_mods.clone();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_wins() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.json");
        let o = dir.path().join("o.yaml");
        std::fs::write(&a, r#"{"schema":1,"sampleSize":500,"slots":{"Boots":[{"base":"X","count":50,"usagePct":10,"grade":"S"},{"base":"Y","count":5,"usagePct":1,"grade":"B"}]}}"#).unwrap();
        std::fs::write(&o, "slots:\n  Boots:\n    - base: Y\n      grade: A\n      note: 수동\n").unwrap();
        let db = MetaDb::load(&a, &o);
        assert_eq!(db.lookup(Some("Boots"), Some("X"), 200).grade.as_deref(), Some("S"));
        let y = db.lookup(Some("Boots"), Some("Y"), 200);
        assert_eq!(y.grade.as_deref(), Some("A"));
        assert_eq!(y.source, "override");
        assert_eq!(y.usage_pct, Some(1.0));
        assert!(!y.low_sample);
        assert_eq!(db.lookup(Some("Boots"), Some("Z"), 200).grade, None);
    }
}
