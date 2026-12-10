//! poe.ninja PoE2 Economy API → PriceSnapshot (§F5)
//!
//! 응답 형식 (2026-12-10 확인):
//!   { core: { items:[{id,name,category,detailsId}], rates:{exalted:1915, chaos:5.18}, primary:"divine", secondary:"chaos" },
//!     lines: [{ id, primaryValue, volumePrimaryValue, sparkline:{ totalChange } }],
//!     items: [{ id, name, image, category, detailsId }] }
//! primaryValue 는 core.primary 재화 단위 → baseCurrency(exalted) 로 환산한다.

use std::collections::{BTreeMap, HashMap};

use anyhow::{bail, Context, Result};
use serde::Deserialize;

use super::snapshot::{LocalizedName, PriceItem, PriceSnapshot};
use crate::config::constants::PRICES_SCHEMA;
use crate::config::season::EconomyCfg;
use crate::gamedata::BaseDb;
use crate::parser::types::Lang;
use crate::trade::league::LeagueInfo;

#[derive(Debug, Deserialize)]
pub struct Overview {
    pub core: Core,
    #[serde(default)]
    pub lines: Vec<Line>,
    #[serde(default)]
    pub items: Vec<ItemDef>,
}

#[derive(Debug, Deserialize)]
pub struct Core {
    #[serde(default)]
    pub items: Vec<ItemDef>,
    #[serde(default)]
    pub rates: HashMap<String, f64>,
    pub primary: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ItemDef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub id: String,
    pub primary_value: f64,
    #[serde(default)]
    pub volume_primary_value: f64,
    #[serde(default)]
    pub sparkline: Option<Sparkline>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sparkline {
    #[serde(default)]
    pub total_change: Option<f64>,
}

pub fn parse_overview(text: &str) -> Result<Overview> {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).context("poe.ninja overview 형식 오류")
}

/// primary 1단위 = ? base
fn primary_to_base(core: &Core, base: &str) -> Option<f64> {
    if core.primary == base {
        Some(1.0)
    } else {
        core.rates.get(base).copied().filter(|v| *v > 0.0)
    }
}

/// 여러 type 의 overview 를 하나의 스냅샷으로 합친다.
pub fn build_snapshot(league: &str, base: &str, overviews: &[(String, Overview)], bases: Option<&BaseDb>, fetched_at: &str) -> Result<PriceSnapshot> {
    let mut snap = PriceSnapshot {
        schema: PRICES_SCHEMA,
        league: league.into(),
        source: "poe.ninja".into(),
        fetched_at: fetched_at.into(),
        base_currency: base.into(),
        rates: BTreeMap::new(),
        items: BTreeMap::new(),
    };
    for (ty, ov) in overviews {
        let Some(mult) = primary_to_base(&ov.core, base) else { continue };
        let defs: HashMap<&str, &ItemDef> = ov.items.iter().chain(ov.core.items.iter()).map(|d| (d.id.as_str(), d)).collect();
        // 주요 재화 환율: primary 와 rates 에 있는 재화
        if snap.rates.is_empty() {
            snap.rates.insert(ov.core.primary.clone(), mult);
            for (k, v) in &ov.core.rates {
                if *v > 0.0 && k != base {
                    // rates[k] = primary 1단위가 k 몇 개 → k 1개 = mult / v base
                    snap.rates.insert(k.clone(), mult / v);
                }
            }
        }
        for l in &ov.lines {
            let def = defs.get(l.id.as_str());
            let en = def.map(|d| d.name.clone());
            let ko = en.as_deref().and_then(|n| bases.and_then(|b| b.find_base(Lang::En, n)).map(|e| e.name(Lang::Ko).to_string()));
            snap.items.insert(
                l.id.clone(),
                PriceItem {
                    name: LocalizedName { en, ko },
                    category: def.and_then(|d| d.category.clone()).unwrap_or_else(|| ty.clone()),
                    value: l.primary_value * mult,
                    volume: l.volume_primary_value * mult,
                    change24h: l.sparkline.as_ref().and_then(|s| s.total_change).unwrap_or(0.0),
                    icon: def.and_then(|d| d.image.clone()),
                },
            );
        }
    }
    if snap.items.is_empty() {
        bail!("poe.ninja 응답에 시세 항목이 없음 (리그 이름/타입 확인 필요)");
    }
    snap.items.entry(base.to_string()).or_insert_with(|| PriceItem {
        name: LocalizedName { en: Some("Exalted Orb".into()), ko: None },
        category: "Currency".into(),
        value: 1.0,
        volume: 0.0,
        change24h: 0.0,
        icon: None,
    });
    Ok(snap)
}

/// poe.ninja 리그 목록
pub async fn fetch_leagues(client: &reqwest::Client, cfg: &EconomyCfg) -> Result<Vec<LeagueInfo>> {
    let url = format!("{}{}", cfg.base_url, cfg.leagues_path);
    let t = crate::net::get_text(client, &url).await?;
    #[derive(Deserialize)]
    struct L {
        id: String,
        #[serde(default)]
        name: Option<String>,
    }
    let v: Vec<L> = serde_json::from_str(t.trim_start_matches('\u{feff}'))?;
    Ok(v.into_iter().map(|l| LeagueInfo { name: l.name.unwrap_or_else(|| l.id.clone()), id: l.id }).collect())
}

pub async fn fetch_snapshot(client: &reqwest::Client, cfg: &EconomyCfg, league: &str, bases: Option<&BaseDb>) -> Result<PriceSnapshot> {
    let mut overviews = vec![];
    let mut errors = vec![];
    for ty in cfg.effective_types() {
        let url = format!(
            "{}{}",
            cfg.base_url,
            cfg.overview_path.replace("{league}", &urlencoding::encode(league)).replace("{type}", &urlencoding::encode(&ty))
        );
        match crate::net::get_text(client, &url).await.and_then(|t| parse_overview(&t)) {
            Ok(ov) => overviews.push((ty, ov)),
            Err(e) => errors.push(format!("{ty}: {e:#}")),
        }
        // 요청 사이 간격 (poe.ninja 부담 줄이기)
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
    if overviews.is_empty() {
        bail!("poe.ninja 시세를 하나도 받지 못함: {}", errors.join("; "));
    }
    if !errors.is_empty() {
        tracing::warn!("poe.ninja 일부 타입 실패: {}", errors.join("; "));
    }
    build_snapshot(league, &cfg.base_currency, &overviews, bases, &chrono::Utc::now().to_rfc3339())
}

/// 보조 출처: Craft of Exile poec_prices.json → 스냅샷 (chaos 기준 값을 base 로 환산)
pub fn snapshot_from_coe_prices(prices: &serde_json::Value, league_ninja_name: &str, base: &str, fetched_at: &str) -> Result<PriceSnapshot> {
    let data = prices.get("data").and_then(|d| d.get(league_ninja_name)).context("Craft of Exile 시세에 해당 리그 없음")?;
    let cur = data.get("currency").and_then(|c| c.as_object()).context("currency 항목 없음")?;
    let base_name = match base {
        "exalted" => "Exalted Orb",
        "divine" => "Divine Orb",
        "chaos" => "Chaos Orb",
        other => other,
    };
    let base_chaos = cur.get(base_name).and_then(|v| v.as_f64()).filter(|v| *v > 0.0).context("기준 재화 시세 없음")?;
    let mut snap = PriceSnapshot::empty(league_ninja_name, base);
    snap.source = "craftofexile".into();
    snap.fetched_at = fetched_at.into();
    for (name, v) in cur {
        let Some(c) = v.as_f64() else { continue };
        let id = slug_id(name);
        snap.items.insert(
            id,
            PriceItem { name: LocalizedName { en: Some(name.clone()), ko: None }, category: "Currency".into(), value: c / base_chaos, volume: 0.0, change24h: 0.0, icon: None },
        );
    }
    // poe.ninja 와 같은 짧은 ID 별칭
    for (alias, name) in [("divine", "Divine Orb"), ("exalted", "Exalted Orb"), ("chaos", "Chaos Orb"), ("regal", "Regal Orb"), ("annul", "Orb of Annulment"), ("alch", "Orb of Alchemy"), ("transmute", "Orb of Transmutation"), ("aug", "Orb of Augmentation"), ("vaal", "Vaal Orb")] {
        if let Some(it) = snap.items.get(&slug_id(name)).cloned() {
            snap.items.insert(alias.into(), it);
        }
    }
    if let Some(d) = snap.items.get("divine").map(|i| i.value) {
        snap.rates.insert("divine".into(), d);
    }
    if let Some(c) = snap.items.get("chaos").map(|i| i.value) {
        snap.rates.insert("chaos".into(), c);
    }
    Ok(snap)
}

/// "Omen of Dextral Exaltation" → "omen-of-dextral-exaltation" (poe.ninja detailsId 형식)
pub fn slug_id(name: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in name.to_lowercase().chars() {
        if c.is_alphanumeric() {
            out.push(c);
            dash = false;
        } else if c == '\'' {
            continue;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    out.trim_end_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fx(name: &str) -> String {
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ninja").join(name)).unwrap()
    }

    #[test]
    fn builds_snapshot_from_fixture() {
        let cur = parse_overview(&fx("overview_currency.json")).unwrap();
        let ess = parse_overview(&fx("overview_essences.json")).unwrap();
        let snap = build_snapshot("Standard", "exalted", &[("Currency".into(), cur), ("Essences".into(), ess)], None, "2026-12-10T09:00:00Z").unwrap();
        let div = snap.divine_rate().unwrap();
        assert!(div > 10.0, "1 div = {div} ex");
        assert!((snap.items["exalted"].value - 1.0).abs() < 0.05, "exalted = {}", snap.items["exalted"].value);
        assert!((snap.items["divine"].value - div).abs() / div < 0.01);
        assert!(snap.items.values().any(|i| i.category == "Essences" || i.name.en.as_deref().unwrap_or("").contains("Essence")));
        assert_eq!(snap.items["divine"].name.en.as_deref(), Some("Divine Orb"));
    }

    #[test]
    fn slugs() {
        assert_eq!(slug_id("Omen of Dextral Exaltation"), "omen-of-dextral-exaltation");
        assert_eq!(slug_id("Glassblower's Bauble"), "glassblowers-bauble");
    }

    #[test]
    fn coe_fallback() {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/poe2-1.0/coe/prices.json");
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        let league = v["index"][0]["ninja"].as_str().unwrap().to_string();
        let s = snapshot_from_coe_prices(&v, &league, "exalted", "2026-12-10T00:00:00Z").unwrap();
        assert!(s.divine_rate().unwrap() > 1.0);
        assert!((s.value_of("exalted").unwrap() - 1.0).abs() < 1e-9);
    }
}
