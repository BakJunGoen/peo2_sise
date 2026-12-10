//! 강화 방법 카탈로그 `craft/methods.<season>.json` (§F4)

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::config::season::FeaturesCfg;
use crate::economy::snapshot::PriceSnapshot;
use crate::parser::types::Affix;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct Method {
    pub id: String,
    pub name: BTreeMap<String, String>,
    #[serde(default)]
    pub price_key: String,
    #[serde(default)]
    pub fallback_price_ex: f64,
    /// add_random_mod | remove_random_mod | reroll_one | upgrade_to_magic | upgrade_to_rare | guarantee_mod | reroll_values | omen | unsupported
    pub effect: String,
    #[serde(default)]
    pub applies_to: Vec<String>,
    #[serde(default)]
    pub min_mod_level: u32,
    #[serde(default)]
    pub add_mods: u32,
    /// omen 이 영향을 주는 방법
    #[serde(default)]
    pub modifies: Vec<String>,
    #[serde(default)]
    pub force_affix: Option<String>,
    #[serde(default)]
    pub extra_mods: u32,
    #[serde(default)]
    pub feature: String,
    #[serde(default)]
    pub note_ko: String,
}

impl Method {
    pub fn name_ko(&self) -> String {
        self.name.get("ko").or_else(|| self.name.get("en")).cloned().unwrap_or_else(|| self.id.clone())
    }
    pub fn force_affix(&self) -> Option<Affix> {
        match self.force_affix.as_deref() {
            Some("prefix") => Some(Affix::Prefix),
            Some("suffix") => Some(Affix::Suffix),
            _ => None,
        }
    }
    /// 시세 JSON 기준 가격 (ex). 없으면 fallback 과 함께 "추정" 표시
    pub fn price_ex(&self, snap: Option<&PriceSnapshot>) -> (f64, bool) {
        if !self.price_key.is_empty() {
            if let Some(v) = snap.and_then(|s| s.value_of(&self.price_key)) {
                return (v, false);
            }
        }
        (self.fallback_price_ex, true)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Catalog {
    #[serde(default)]
    pub schema: u32,
    #[serde(default)]
    pub season: String,
    pub methods: Vec<Method>,
}

impl Catalog {
    pub fn load(path: &Path) -> Result<Catalog> {
        let t = std::fs::read_to_string(path).with_context(|| format!("{} 없음", path.display()))?;
        let c: Catalog = serde_json::from_str(t.trim_start_matches('\u{feff}')).context("methods.json 형식 오류")?;
        Ok(c)
    }

    pub fn get(&self, id: &str) -> Option<&Method> {
        self.methods.iter().find(|m| m.id == id)
    }

    /// 프로필이 허용하고, 기능 스위치가 켜진 방법만
    pub fn allowed<'a>(&'a self, ids: &[String], features: &FeaturesCfg) -> Vec<&'a Method> {
        self.methods.iter().filter(|m| ids.contains(&m.id) && features.is_enabled(&m.feature)).collect()
    }

    pub fn validate(&self) -> Vec<String> {
        let mut errs = vec![];
        let known = ["add_random_mod", "remove_random_mod", "reroll_one", "upgrade_to_magic", "upgrade_to_rare", "guarantee_mod", "reroll_values", "omen", "unsupported"];
        for m in &self.methods {
            if !known.contains(&m.effect.as_str()) {
                errs.push(format!("{}: 알 수 없는 effect {}", m.id, m.effect));
            }
            for x in &m.modifies {
                if self.get(x).is_none() {
                    errs.push(format!("{}: modifies 에 없는 방법 {x}", m.id));
                }
            }
        }
        errs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_catalog_is_valid() {
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../craft/methods.poe2-1.0.json");
        let c = Catalog::load(&p).unwrap();
        assert!(c.validate().is_empty(), "{:?}", c.validate());
        assert!(c.get("exalted").is_some());
        let f = FeaturesCfg { craft_omen: false, ..FeaturesCfg::default() };
        let allowed = c.allowed(&["exalted".into(), "omen_dextral_exaltation".into()], &f);
        assert_eq!(allowed.len(), 1);
    }
}
