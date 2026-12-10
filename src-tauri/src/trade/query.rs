//! trade2 검색 쿼리 생성 (EE2 `pathofexile-trade.ts`, `create-stat-filters.ts` 참고)

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use ts_rs::TS;

use crate::parser::types::{ModKind, ParsedItem, Rarity};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct StatFilter {
    /// trade2 stat ID (explicit.stat_… / pseudo.pseudo_…)
    pub id: String,
    pub label: String,
    /// 아이템의 현재 값
    pub current: f64,
    /// 검색 하한
    pub min: Option<f64>,
    /// 가치 가중치 (높을수록 먼저 고르고, 완화 때 늦게 뺀다)
    pub weight: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct CountGroup {
    /// 필터 중 최소 몇 개를 만족해야 하는가
    pub min: u32,
    pub filters: Vec<StatFilter>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct SearchSpec {
    pub type_name: Option<String>,
    pub name: Option<String>,
    /// normal | magic | rare | unique | nonunique
    pub rarity: Option<String>,
    pub category: Option<String>,
    pub ilvl_min: Option<u32>,
    pub quality_min: Option<u32>,
    pub corrupted: Option<bool>,
    pub stats: Vec<StatFilter>,
    /// trade2 "count" 그룹 (예: 좋은 옵션 중 1개 이상)
    #[serde(default)]
    pub count_groups: Vec<CountGroup>,
    pub online_only: bool,
}

/// 분류 → trade2 category 옵션
pub fn trade_category(cat: &str) -> Option<&'static str> {
    Some(match cat {
        "Bow" => "weapon.bow",
        "Crossbow" => "weapon.crossbow",
        "One Hand Mace" => "weapon.onemace",
        "Two Hand Mace" => "weapon.twomace",
        "One Hand Sword" => "weapon.onesword",
        "Two Hand Sword" => "weapon.twosword",
        "One Hand Axe" => "weapon.oneaxe",
        "Two Hand Axe" => "weapon.twoaxe",
        "Spear" => "weapon.spear",
        "Warstaff" => "weapon.warstaff",
        "Staff" => "weapon.staff",
        "Wand" => "weapon.wand",
        "Sceptre" => "weapon.sceptre",
        "Dagger" => "weapon.dagger",
        "Claw" => "weapon.claw",
        "Flail" => "weapon.flail",
        "Talisman" => "weapon.talisman",
        "Helmet" => "armour.helmet",
        "Body Armour" => "armour.chest",
        "Gloves" => "armour.gloves",
        "Boots" => "armour.boots",
        "Shield" => "armour.shield",
        "Buckler" => "armour.buckler",
        "Focus" => "armour.focus",
        "Quiver" => "armour.quiver",
        "Amulet" => "accessory.amulet",
        "Ring" => "accessory.ring",
        "Belt" => "accessory.belt",
        "Jewel" => "jewel",
        "Flask" => "flask",
        "Charm" => "flask.charm",
        "Map" => "map.waystone",
        _ => return None,
    })
}

pub fn rarity_option(r: Rarity) -> Option<&'static str> {
    Some(match r {
        Rarity::Normal => "normal",
        Rarity::Magic => "magic",
        Rarity::Rare => "rare",
        Rarity::Unique => "unique",
        _ => return None,
    })
}

/// 로컬 pseudo 합산 (EE2 `pseudo/` 의 일부): 원소 저항 합, 전체 저항 합, 생명력 합
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pseudo {
    pub total_elemental_resistance: f64,
    pub total_resistance: f64,
    pub total_life: f64,
    pub total_energy_shield: f64,
    pub resist_lines: usize,
}

pub const PSEUDO_ELE_RES: &str = "pseudo.pseudo_total_elemental_resistance";
pub const PSEUDO_ALL_RES: &str = "pseudo.pseudo_total_resistance";
pub const PSEUDO_LIFE: &str = "pseudo.pseudo_total_life";

pub fn is_resist_stat(stat_id: &str) -> Option<(f64, bool)> {
    // (배수, 원소 저항인가)
    match stat_id {
        "base_fire_damage_resistance_%" | "base_cold_damage_resistance_%" | "base_lightning_damage_resistance_%" => Some((1.0, true)),
        "base_resist_all_elements_%" => Some((3.0, true)),
        "base_chaos_damage_resistance_%" => Some((1.0, false)),
        _ => None,
    }
}

pub fn pseudo(item: &ParsedItem) -> Pseudo {
    let mut p = Pseudo::default();
    for m in &item.mods {
        if matches!(m.kind, ModKind::Enchant) {
            continue;
        }
        for s in &m.stats {
            let (Some(id), Some(v)) = (s.stat_id.as_deref(), s.value) else { continue };
            if let Some((mult, ele)) = is_resist_stat(id) {
                p.total_resistance += v * mult;
                if ele {
                    p.total_elemental_resistance += v * mult;
                }
                p.resist_lines += 1;
            } else if id == "base_maximum_life" {
                p.total_life += v;
            } else if id == "additional_strength" {
                p.total_life += v / 2.0;
            } else if id == "base_maximum_energy_shield" || id == "local_energy_shield" {
                p.total_energy_shield += v;
            }
        }
    }
    p
}

/// SearchSpec → trade2 쿼리 JSON
pub fn query_json(spec: &SearchSpec) -> Value {
    let mut query = json!({
        "status": { "option": if spec.online_only { "online" } else { "any" } },
        "stats": [{ "type": "and", "filters": [] }],
        "filters": {}
    });
    if let Some(t) = &spec.type_name {
        query["type"] = json!(t);
    }
    if let Some(n) = &spec.name {
        query["name"] = json!(n);
    }
    let filters: Vec<Value> = spec
        .stats
        .iter()
        .map(|f| {
            let mut v = json!({ "id": f.id, "disabled": false });
            if let Some(min) = f.min {
                v["value"] = json!({ "min": round2(min) });
            }
            v
        })
        .collect();
    query["stats"][0]["filters"] = Value::Array(filters);
    for g in &spec.count_groups {
        let fs: Vec<Value> = g
            .filters
            .iter()
            .map(|f| {
                let mut v = json!({ "id": f.id, "disabled": false });
                if let Some(min) = f.min {
                    v["value"] = json!({ "min": round2(min) });
                }
                v
            })
            .collect();
        query["stats"].as_array_mut().unwrap().push(json!({ "type": "count", "value": { "min": g.min }, "filters": fs }));
    }

    let mut type_filters = serde_json::Map::new();
    if let Some(r) = &spec.rarity {
        type_filters.insert("rarity".into(), json!({ "option": r }));
    }
    if let Some(c) = &spec.category {
        type_filters.insert("category".into(), json!({ "option": c }));
    }
    if !type_filters.is_empty() {
        query["filters"]["type_filters"] = json!({ "filters": type_filters });
    }
    let mut misc = serde_json::Map::new();
    if let Some(i) = spec.ilvl_min {
        misc.insert("ilvl".into(), json!({ "min": i }));
    }
    if let Some(q) = spec.quality_min {
        misc.insert("quality".into(), json!({ "min": q }));
    }
    if let Some(c) = spec.corrupted {
        misc.insert("corrupted".into(), json!({ "option": if c { "true" } else { "false" } }));
    }
    if !misc.is_empty() {
        query["filters"]["misc_filters"] = json!({ "filters": misc });
    }
    json!({ "query": query, "sort": { "price": "asc" } })
}

fn round2(v: f64) -> f64 {
    (v * 100.0).floor() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_query() {
        let spec = SearchSpec {
            type_name: Some("Rider Bow".into()),
            rarity: Some("rare".into()),
            category: Some("weapon.bow".into()),
            ilvl_min: Some(80),
            stats: vec![StatFilter { id: "explicit.stat_1".into(), label: "x".into(), current: 10.0, min: Some(8.5), weight: 1.0 }],
            online_only: true,
            ..Default::default()
        };
        let q = query_json(&spec);
        assert_eq!(q["query"]["type"], "Rider Bow");
        assert_eq!(q["query"]["status"]["option"], "online");
        assert_eq!(q["query"]["stats"][0]["filters"][0]["value"]["min"], 8.5);
        assert_eq!(q["query"]["filters"]["misc_filters"]["filters"]["ilvl"]["min"], 80);
        assert_eq!(q["sort"]["price"], "asc");
    }
}
