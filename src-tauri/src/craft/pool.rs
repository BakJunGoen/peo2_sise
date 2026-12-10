//! Craft of Exile 데이터 → 모드 풀 (§3.3, §6.2)
//!
//! `poec_data.json` 의 주요 키: bitems(베이스 아이템), bases(크래프팅 베이스 분류), modifiers(모드),
//! tiers[mod_id][base_id][] (ilvl, weighting, nvalues), basemods[base_id], mtypes(태그), essences
//! 숫자도 문자열로 들어 있으므로 모두 직접 변환한다.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde_json::Value;

use crate::parser::types::{Affix, ModLine};

#[derive(Debug, Clone, PartialEq)]
pub struct Tier {
    pub ilvl: u32,
    pub weight: u32,
    pub values: Vec<(f64, f64)>,
}

#[derive(Debug, Clone)]
pub struct CoeMod {
    pub id: String,
    /// prefix | suffix | socket | corrupted …
    pub affix: String,
    /// 1 = Base, 10 = Desecrated, 13 = Essence
    pub mgroup: String,
    pub groups: Vec<String>,
    pub tags: Vec<String>,
    pub name_en: String,
    pub name_ko: Option<String>,
}

impl CoeMod {
    pub fn affix(&self) -> Option<Affix> {
        match self.affix.as_str() {
            "prefix" => Some(Affix::Prefix),
            "suffix" => Some(Affix::Suffix),
            _ => None,
        }
    }
    /// 문장 조각 (하이브리드는 여러 개)
    pub fn parts(&self) -> Vec<String> {
        self.name_en.split(['\n', ',']).map(norm_text).filter(|s| !s.is_empty()).collect()
    }
}

#[derive(Debug, Clone)]
pub struct CoeEssence {
    pub id: String,
    pub name: String,
    /// base_id → 이 에센스가 보장하는 모드 ID 목록
    pub mods_by_base: HashMap<String, Vec<(String, u32)>>,
}

#[derive(Debug, Default)]
pub struct CoeData {
    pub version: String,
    pub mods: HashMap<String, CoeMod>,
    pub tiers: HashMap<String, HashMap<String, Vec<Tier>>>,
    pub basemods: HashMap<String, Vec<String>>,
    /// 영어 베이스 아이템 이름 → id_base
    pub bitem_base: HashMap<String, String>,
    /// id_base → 분류 이름 (예: "Boots (DEX/INT)")
    pub base_names: HashMap<String, String>,
    pub essences: Vec<CoeEssence>,
    pub leagues: Vec<String>,
}

/// 비교용 문장 정규화: 소문자, '+' 제거, 공백 정리
pub fn norm_text(s: &str) -> String {
    s.replace('+', "").split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase().trim().to_string()
}

fn s_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn u_of(v: &Value) -> u32 {
    match v {
        Value::String(s) => s.parse().unwrap_or(0),
        Value::Number(n) => n.as_u64().unwrap_or(0) as u32,
        _ => 0,
    }
}

/// "[[5,8]]" / "[1,100]" / "[14]" → [(5,8)] / [(1,100)] / [(14,14)]
pub fn parse_nvalues(s: &str) -> Vec<(f64, f64)> {
    let Ok(v) = serde_json::from_str::<Value>(s) else { return vec![] };
    let Some(arr) = v.as_array() else { return vec![] };
    if arr.iter().all(|x| x.is_number()) {
        // [a,b] 한 쌍 또는 [n] 고정값
        let nums: Vec<f64> = arr.iter().filter_map(|x| x.as_f64()).collect();
        return match nums.len() {
            1 => vec![(nums[0], nums[0])],
            2 => vec![(nums[0], nums[1])],
            _ => nums.into_iter().map(|n| (n, n)).collect(),
        };
    }
    arr.iter()
        .filter_map(|x| match x {
            Value::Array(p) if p.len() >= 2 => Some((p[0].as_f64()?, p[1].as_f64()?)),
            Value::Array(p) if p.len() == 1 => p[0].as_f64().map(|n| (n, n)),
            Value::Number(n) => n.as_f64().map(|n| (n, n)),
            _ => None,
        })
        .collect()
}

impl CoeData {
    pub fn from_values(data: &Value, lang_ko: Option<&Value>, common: Option<&Value>, version: &str) -> Result<CoeData> {
        let seq = |k: &str| data.get(k).and_then(|v| v.get("seq")).and_then(|v| v.as_array()).cloned().unwrap_or_default();
        if data.get("modifiers").is_none() || data.get("tiers").is_none() {
            bail!("poec_data 구조가 예상과 다름 (modifiers/tiers 없음)");
        }
        let mut d = CoeData { version: version.to_string(), ..Default::default() };
        let mtype_names: HashMap<String, String> = seq("mtypes").iter().map(|m| (s_of(&m["id_mtype"]), s_of(&m["name_mtype"]))).collect();
        let ko_mods = lang_ko.and_then(|l| l.get("mod")).and_then(|m| m.as_object());
        for m in seq("modifiers") {
            let id = s_of(&m["id_modifier"]);
            let groups: Vec<String> = m["modgroups"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
            let tags: Vec<String> = m["mtypes"]
                .as_str()
                .unwrap_or("")
                .split('|')
                .filter(|x| !x.is_empty())
                .filter_map(|x| mtype_names.get(x).cloned())
                .collect();
            let name_ko = ko_mods.and_then(|k| k.get(&id)).and_then(|v| v.as_str()).map(String::from);
            d.mods.insert(
                id.clone(),
                CoeMod { id, affix: s_of(&m["affix"]), mgroup: s_of(&m["id_mgroup"]), groups, tags, name_en: s_of(&m["name_modifier"]), name_ko },
            );
        }
        if let Some(t) = data["tiers"].as_object() {
            for (mid, by_base) in t {
                let Some(bb) = by_base.as_object() else { continue };
                let mut m = HashMap::new();
                for (bid, list) in bb {
                    let tiers: Vec<Tier> = list
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .map(|t| Tier { ilvl: u_of(&t["ilvl"]), weight: u_of(&t["weighting"]), values: parse_nvalues(t["nvalues"].as_str().unwrap_or("[]")) })
                                .collect()
                        })
                        .unwrap_or_default();
                    m.insert(bid.clone(), tiers);
                }
                d.tiers.insert(mid.clone(), m);
            }
        }
        if let Some(bm) = data["basemods"].as_object() {
            for (bid, list) in bm {
                d.basemods.insert(bid.clone(), list.as_array().map(|a| a.iter().map(s_of).collect()).unwrap_or_default());
            }
        }
        for b in seq("bitems") {
            d.bitem_base.insert(s_of(&b["name_bitem"]), s_of(&b["id_base"]));
        }
        for b in seq("bases") {
            d.base_names.insert(s_of(&b["id_base"]), s_of(&b["name_base"]));
        }
        for e in seq("essences") {
            let tiers: Value = e["tiers"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null);
            let mut mods_by_base = HashMap::new();
            if let Some(o) = tiers.as_object() {
                for (bid, groups) in o {
                    let mut v = vec![];
                    for g in groups.as_array().into_iter().flatten() {
                        for x in g.as_array().into_iter().flatten() {
                            v.push((s_of(&x["mod"]), u_of(&x["ilvl"])));
                        }
                    }
                    mods_by_base.insert(bid.clone(), v);
                }
            }
            d.essences.push(CoeEssence { id: s_of(&e["id_essence"]), name: s_of(&e["name_essence"]), mods_by_base });
        }
        if let Some(c) = common {
            d.leagues = c["leagues"].as_array().map(|a| a.iter().map(|l| s_of(&l["name"])).collect()).unwrap_or_default();
        }
        Ok(d)
    }

    /// 폴더(앱 수집 캐시 또는 번들 data/<season>/coe)에서 읽기
    pub fn load_dir(dir: &Path) -> Result<CoeData> {
        let read = |n: &str| -> Option<Value> {
            let t = std::fs::read_to_string(dir.join(n)).ok()?;
            serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()
        };
        let data = read("data.json").with_context(|| format!("{} 에 data.json 없음", dir.display()))?;
        let version = std::fs::read_to_string(dir.join("versions.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v["data"].as_str().map(String::from))
            .unwrap_or_else(|| "bundled".into());
        Self::from_values(&data, read("lang_ko.json").as_ref(), read("common.json").as_ref(), &version)
    }

    pub fn base_id_for(&self, base_ref_en: &str) -> Option<&str> {
        self.bitem_base.get(base_ref_en).map(String::as_str)
    }

    /// 무작위로 붙을 수 있는 일반 모드 풀 (Base 그룹, 접두/접미, 가중치 > 0)
    pub fn pool_for(&self, base_id: &str) -> ModPool {
        let mut entries = vec![];
        for mid in self.basemods.get(base_id).into_iter().flatten() {
            let Some(m) = self.mods.get(mid) else { continue };
            if m.mgroup != "1" {
                continue;
            }
            let Some(affix) = m.affix() else { continue };
            let Some(tiers) = self.tiers.get(mid).and_then(|t| t.get(base_id)) else { continue };
            let mut tiers: Vec<Tier> = tiers.iter().filter(|t| t.weight > 0).cloned().collect();
            if tiers.is_empty() {
                continue;
            }
            tiers.sort_by_key(|t| t.ilvl);
            entries.push(PoolMod { mod_id: mid.clone(), affix, groups: m.groups.clone(), tags: m.tags.clone(), name: m.name_en.clone(), name_ko: m.name_ko.clone(), tiers });
        }
        entries.sort_by(|a, b| a.mod_id.cmp(&b.mod_id));
        ModPool { base_id: base_id.to_string(), mods: entries }
    }

    /// 아이템 옵션 한 줄 → (모드 ID, 티어 번호 1=최상위). 모든 모드 그룹(에센스·훼손 포함)에서 찾는다.
    pub fn match_mod(&self, base_id: &str, line: &ModLine) -> Option<(String, Option<u32>)> {
        let want: HashSet<String> = line
            .stats
            .iter()
            .filter_map(|s| s.ref_text.as_deref().or(Some(s.template.as_str())))
            .flat_map(|t| t.split(['\n', ',']).map(norm_text).collect::<Vec<_>>())
            .filter(|s| !s.is_empty())
            .collect();
        if want.is_empty() {
            return None;
        }
        let mut best: Option<(String, Option<u32>)> = None;
        for mid in self.basemods.get(base_id).into_iter().flatten() {
            let Some(m) = self.mods.get(mid) else { continue };
            if let (Some(a), Some(g)) = (m.affix(), line.generation) {
                if a != g {
                    continue;
                }
            }
            let parts: HashSet<String> = m.parts().into_iter().collect();
            if parts != want {
                continue;
            }
            let tiers = self.tiers.get(mid).and_then(|t| t.get(base_id));
            let n = tiers.map(|t| t.len() as u32).unwrap_or(0);
            let tier = line.tier.filter(|t| *t >= 1 && *t <= n.max(1)).or_else(|| {
                // 값으로 티어 추정
                let v = line.stats.first().and_then(|s| s.values.first().copied())?;
                let mut ts: Vec<&Tier> = tiers?.iter().collect();
                ts.sort_by_key(|t| t.ilvl);
                let idx = ts.iter().position(|t| t.values.first().map(|(a, b)| v >= a.min(*b) && v <= a.max(*b)).unwrap_or(false))?;
                Some(n - idx as u32)
            });
            let prefer = m.mgroup == "1";
            if best.is_none() || prefer {
                best = Some((mid.clone(), tier));
                if prefer {
                    break;
                }
            }
        }
        best
    }
}

#[derive(Debug, Clone)]
pub struct PoolMod {
    pub mod_id: String,
    pub affix: Affix,
    pub groups: Vec<String>,
    pub tags: Vec<String>,
    pub name: String,
    pub name_ko: Option<String>,
    /// ilvl 오름차순 (마지막 = 최상위 티어)
    pub tiers: Vec<Tier>,
}

impl PoolMod {
    pub fn tier_count(&self) -> u32 {
        self.tiers.len() as u32
    }
    /// tiers 인덱스 → 게임 티어 번호 (1 = 최상위)
    pub fn tier_number(&self, idx: usize) -> u32 {
        self.tiers.len() as u32 - idx as u32
    }
    pub fn top_tier_ilvl(&self) -> u32 {
        self.tiers.last().map(|t| t.ilvl).unwrap_or(0)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ModPool {
    pub base_id: String,
    pub mods: Vec<PoolMod>,
}

impl ModPool {
    pub fn index_of(&self, mod_id: &str) -> Option<usize> {
        self.mods.iter().position(|m| m.mod_id == mod_id)
    }

    /// "최상위 티어 가능 ilvl": 가중치 있는 모드들의 최상위 티어 최소 레벨 중 최댓값
    pub fn top_tier_ilvl(&self) -> Option<u32> {
        self.mods.iter().map(|m| m.top_tier_ilvl()).max()
    }

    pub fn total_weight(&self, affix: Option<Affix>, ilvl: u32) -> u64 {
        self.mods
            .iter()
            .filter(|m| affix.map(|a| a == m.affix).unwrap_or(true))
            .flat_map(|m| m.tiers.iter())
            .filter(|t| t.ilvl <= ilvl)
            .map(|t| t.weight as u64)
            .sum()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use once_cell::sync::Lazy;
    use std::path::PathBuf;
    use std::sync::Arc;

    pub static COE: Lazy<Arc<CoeData>> = Lazy::new(|| {
        Arc::new(CoeData::load_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/poe2-1.0/coe")).expect("data/poe2-1.0/coe 필요"))
    });

    #[test]
    fn nvalues() {
        assert_eq!(parse_nvalues("[[5,8]]"), vec![(5.0, 8.0)]);
        assert_eq!(parse_nvalues("[[5,8],[10,12]]"), vec![(5.0, 8.0), (10.0, 12.0)]);
        assert_eq!(parse_nvalues("[1,100]"), vec![(1.0, 100.0)]);
        assert_eq!(parse_nvalues("[14]"), vec![(14.0, 14.0)]);
    }

    #[test]
    fn loads_bundled_data() {
        let c = &*COE;
        assert!(c.mods.len() > 500, "{}", c.mods.len());
        let bid = c.base_id_for("Rider Bow").expect("Rider Bow 베이스");
        let pool = c.pool_for(bid);
        assert!(pool.mods.len() > 10);
        assert!(pool.mods.iter().any(|m| m.affix == Affix::Prefix));
        assert!(pool.mods.iter().any(|m| m.affix == Affix::Suffix));
        let top = pool.top_tier_ilvl().unwrap();
        assert!((60..=90).contains(&top), "top tier ilvl {top}");
    }

    #[test]
    fn matches_item_mods_to_coe() {
        let text = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/en/RareItem.txt")).unwrap();
        let item = crate::parser::parse(&crate::gamedata::test_support::GAMEDATA, &text).unwrap();
        let c = &*COE;
        let bid = c.base_id_for("Rider Bow").unwrap();
        let slot: Vec<_> = item.mods.iter().filter(|m| m.kind.takes_affix_slot()).collect();
        let matched = slot.iter().filter(|m| c.match_mod(bid, m).is_some()).count();
        assert!(matched >= 3, "matched {matched}/{}", slot.len());
        let (_, tier) = c.match_mod(bid, slot[0]).unwrap();
        assert_eq!(tier, Some(4));
    }
}
