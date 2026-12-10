//! poe.ninja 빌드 데이터 (§3.4): ego-lite 수집 스크립트 실행 → 캐릭터 JSON 집계 → 메타 베이스 표
//!
//! 캐릭터 JSON 형식은 poe.ninja 내부용이라 바뀔 수 있으므로, 장비 객체를 "baseType + inventoryId 를 가진 객체"
//! 로 재귀 탐색하는 느슨한 방식으로 읽는다.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::analysis::meta_base::{MetaBaseEntry, MetaBases};
use crate::config::constants::META_BASES_SCHEMA;
use crate::config::season::{is_tbd, NinjaBuildsCfg};
use crate::gamedata::BaseDb;
use crate::parser::types::Lang;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct BuildsReport {
    pub league_url: String,
    pub collected: bool,
    pub characters: u32,
    pub items: u32,
    pub slots: u32,
    pub output: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EquipItem {
    pub base_type: String,
    pub slot: String,
    pub rarity: String,
    pub ilvl: u32,
    pub mod_ids: Vec<String>,
}

fn rarity_of(o: &serde_json::Map<String, Value>) -> String {
    if let Some(r) = o.get("rarity") {
        if let Some(s) = r.as_str() {
            return s.to_string();
        }
        if let Some(n) = r.as_u64() {
            return match n {
                0 => "Normal",
                1 => "Magic",
                2 => "Rare",
                3 => "Unique",
                _ => "Other",
            }
            .into();
        }
    }
    match o.get("frameType").and_then(|v| v.as_u64()) {
        Some(0) => "Normal".into(),
        Some(1) => "Magic".into(),
        Some(2) => "Rare".into(),
        Some(3) => "Unique".into(),
        _ => String::new(),
    }
}

/// 캐릭터 JSON 에서 장비 목록 찾기
pub fn extract_items(v: &Value) -> Vec<EquipItem> {
    let mut out = vec![];
    fn walk(v: &Value, out: &mut Vec<EquipItem>) {
        match v {
            Value::Object(o) => {
                if let (Some(bt), Some(slot)) = (o.get("baseType").and_then(|x| x.as_str()), o.get("inventoryId").and_then(|x| x.as_str())) {
                    let mod_ids = o
                        .get("mods")
                        .and_then(|m| m.get("explicit"))
                        .and_then(|e| e.as_array())
                        .map(|a| a.iter().filter_map(|x| x.get("id").and_then(|i| i.as_str()).or(x.as_str()).map(String::from)).collect())
                        .unwrap_or_default();
                    out.push(EquipItem {
                        base_type: bt.to_string(),
                        slot: slot.to_string(),
                        rarity: rarity_of(o),
                        ilvl: o.get("ilvl").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                        mod_ids,
                    });
                    return;
                }
                for c in o.values() {
                    walk(c, out);
                }
            }
            Value::Array(a) => {
                for c in a {
                    walk(c, out);
                }
            }
            _ => {}
        }
    }
    walk(v, &mut out);
    out
}

fn char_class(v: &Value) -> Option<String> {
    for k in ["class", "ascendancy", "characterClass"] {
        if let Some(s) = v.get(k).and_then(|x| x.as_str()) {
            return Some(s.to_string());
        }
        if let Some(s) = v.get("character").and_then(|c| c.get(k)).and_then(|x| x.as_str()) {
            return Some(s.to_string());
        }
    }
    None
}

/// 캐릭터 JSON 폴더 → 메타 베이스 표
pub fn aggregate(dir: &Path, bases: &BaseDb, cfg: &NinjaBuildsCfg, season: &str, league: &str) -> Result<MetaBases> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .with_context(|| format!("{} 없음", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "json").unwrap_or(false))
        .collect();
    files.sort();
    // 슬롯(분류) → 베이스 → (수, ilvl 합, 모드 수, 직업 수)
    struct Acc {
        count: u32,
        ilvl_sum: u64,
        mods: HashMap<String, u32>,
        classes: BTreeMap<String, u32>,
    }
    let mut slots: BTreeMap<String, HashMap<String, Acc>> = BTreeMap::new();
    let mut slot_totals: HashMap<String, u32> = HashMap::new();
    let mut chars = 0u32;
    for f in &files {
        let Ok(t) = std::fs::read_to_string(f) else { continue };
        let Ok(v) = serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')) else { continue };
        let items = extract_items(&v);
        if items.is_empty() {
            continue;
        }
        chars += 1;
        let class = char_class(&v);
        for it in items {
            if !it.rarity.eq_ignore_ascii_case("rare") {
                continue;
            }
            // 슬롯 = 베이스 분류 (Ring/Ring2 → Ring 등). 사전에 없으면 inventoryId 사용
            let cat = bases.find_base(Lang::En, &it.base_type).and_then(|b| b.cat.clone()).unwrap_or_else(|| it.slot.trim_end_matches('2').to_string());
            *slot_totals.entry(cat.clone()).or_default() += 1;
            let acc = slots.entry(cat).or_default().entry(it.base_type.clone()).or_insert(Acc { count: 0, ilvl_sum: 0, mods: HashMap::new(), classes: BTreeMap::new() });
            acc.count += 1;
            acc.ilvl_sum += it.ilvl as u64;
            for m in it.mod_ids {
                *acc.mods.entry(m).or_default() += 1;
            }
            if let Some(c) = &class {
                *acc.classes.entry(c.clone()).or_default() += 1;
            }
        }
    }
    if chars == 0 {
        bail!("집계할 캐릭터 JSON 이 없음 ({})", dir.display());
    }
    let rule = &cfg.grade_rule;
    let mut out = MetaBases {
        schema: META_BASES_SCHEMA,
        season: season.into(),
        generated_at: chrono::Utc::now().to_rfc3339(),
        source: "poe.ninja builds".into(),
        league: league.into(),
        sample_size: chars,
        slots: BTreeMap::new(),
    };
    for (cat, m) in slots {
        let total = *slot_totals.get(&cat).unwrap_or(&1) as f64;
        let mut list: Vec<MetaBaseEntry> = m
            .into_iter()
            .map(|(base, a)| {
                let mut mods: Vec<(String, u32)> = a.mods.into_iter().collect();
                mods.sort_by(|x, y| y.1.cmp(&x.1).then(x.0.cmp(&y.0)));
                MetaBaseEntry {
                    base,
                    count: a.count,
                    usage_pct: (a.count as f64 / total * 1000.0).round() / 10.0,
                    grade: String::new(),
                    avg_ilvl: (a.ilvl_sum as f64 / a.count.max(1) as f64 * 10.0).round() / 10.0,
                    top_mods: mods.into_iter().take(10).map(|(k, _)| k).collect(),
                    classes: a.classes,
                    note: String::new(),
                }
            })
            .collect();
        list.sort_by(|a, b| b.count.cmp(&a.count).then(a.base.cmp(&b.base)));
        for (i, e) in list.iter_mut().enumerate() {
            e.grade = if (i as u32) < rule.s_top_n || e.usage_pct >= rule.s_min_pct {
                "S".into()
            } else if e.usage_pct >= rule.a_min_pct {
                "A".into()
            } else {
                "B".into()
            };
        }
        out.slots.insert(cat, list);
    }
    Ok(out)
}

/// index-state 의 buildLeagues 에서 리그 URL 이름 고르기
pub fn pick_league_url(index_state: &Value, display_name: &str, configured: &str) -> Option<String> {
    if !is_tbd(configured) {
        return Some(configured.to_string());
    }
    let leagues = index_state["buildLeagues"].as_array()?;
    let want = display_name.to_lowercase();
    leagues
        .iter()
        .find(|l| l["name"].as_str().map(|n| n.to_lowercase() == want).unwrap_or(false))
        .or_else(|| leagues.iter().find(|l| !l["hardcore"].as_bool().unwrap_or(false) && !l["name"].as_str().unwrap_or("").contains("Standard")))
        .and_then(|l| l["url"].as_str().map(String::from))
}

/// ego-browser 로 수집 스크립트 실행 (보안 확인이 사람 확인을 요구하면 브라우저 창에서 직접 누름)
pub fn run_collector(cfg: &NinjaBuildsCfg, script: &Path, out_dir: &Path, league_url: &str) -> Result<String> {
    let exe = crate::llm::acp_client::resolve_command(&cfg.ego_browser_command)
        .with_context(|| format!("'{}' 를 찾지 못함 (ego-lite 미설치 → 빌드 데이터 수집 생략, 이전 데이터 사용)", cfg.ego_browser_command))?;
    std::fs::create_dir_all(out_dir)?;
    let paths = serde_json::to_string(&cfg.paths)?;
    let mut cmd = std::process::Command::new(&exe);
    cmd.arg("nodejs")
        .arg(script)
        .arg("--base")
        .arg(&cfg.base_url)
        .arg("--league")
        .arg(league_url)
        .arg("--out")
        .arg(out_dir)
        .arg("--max")
        .arg(cfg.max_characters.to_string())
        .arg("--min-level")
        .arg(cfg.min_level.to_string())
        .arg("--delay")
        .arg(cfg.request_delay_ms.to_string())
        .arg("--paths")
        .arg(paths);
    let out = cmd.output().context("ego-browser 실행 실패")?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    if !out.status.success() {
        bail!("수집 스크립트 실패 ({}): {}", out.status, String::from_utf8_lossy(&out.stderr));
    }
    Ok(stdout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamedata::test_support::GAMEDATA;
    use serde_json::json;

    #[test]
    fn aggregates_characters() {
        let dir = tempfile::tempdir().unwrap();
        let mk = |class: &str, boots: &str| {
            json!({ "class": class, "items": [
                { "itemData": { "baseType": boots, "inventoryId": "Boots", "rarity": "Rare", "ilvl": 82, "mods": { "explicit": [{ "id": "movement_velocity" }, { "id": "life" }] } } },
                { "itemData": { "baseType": "Prismatic Ring", "inventoryId": "Ring", "rarity": "Rare", "ilvl": 80 } },
                { "itemData": { "baseType": "Prismatic Ring", "inventoryId": "Ring2", "rarity": "Unique", "ilvl": 80 } }
            ]})
        };
        for i in 0..10 {
            let boots = if i < 7 { "Wrapped Sandals" } else { "Velour Shoes" };
            std::fs::write(dir.path().join(format!("c{i}.json")), serde_json::to_string(&mk(if i % 2 == 0 { "Lich" } else { "Ranger" }, boots)).unwrap()).unwrap();
        }
        let cfg = NinjaBuildsCfg { grade_rule: crate::config::season::GradeRule { s_top_n: 1, s_min_pct: 50.0, a_min_pct: 20.0 }, ..NinjaBuildsCfg::default() };
        let m = aggregate(dir.path(), &GAMEDATA.bases, &cfg, "poe2-1.0", "Test").unwrap();
        assert_eq!(m.sample_size, 10);
        let boots = &m.slots["Boots"];
        assert_eq!(boots[0].base, "Wrapped Sandals");
        assert_eq!(boots[0].count, 7);
        assert_eq!(boots[0].usage_pct, 70.0);
        assert_eq!(boots[0].grade, "S");
        assert_eq!(boots[1].grade, "A");
        assert_eq!(boots[0].top_mods[0], "life");
        assert_eq!(boots[0].classes["Lich"], 4);
        // 유니크는 세지 않음
        assert_eq!(m.slots["Ring"][0].count, 10);
    }

    #[test]
    fn picks_league() {
        let idx = json!({ "buildLeagues": [ { "name": "Standard", "url": "standard" }, { "name": "Conquerors of Wraeclast", "url": "conquerors" } ] });
        assert_eq!(pick_league_url(&idx, "Conquerors of Wraeclast", "TBD").as_deref(), Some("conquerors"));
        assert_eq!(pick_league_url(&idx, "x", "fixed").as_deref(), Some("fixed"));
    }
}
