//! 재화 시세 스냅샷 `prices/{league}/latest.json` + 시간별 기록 (§F5)

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::config::constants::{PRICES_DIR, PRICES_SCHEMA};

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct LocalizedName {
    #[serde(default)]
    pub en: Option<String>,
    #[serde(default)]
    pub ko: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct PriceItem {
    #[serde(default)]
    pub name: LocalizedName,
    pub category: String,
    /// 기준 재화(baseCurrency) 단위 가격
    pub value: f64,
    #[serde(default)]
    pub volume: f64,
    /// 변동률 % (poe.ninja sparkline totalChange)
    #[serde(default)]
    pub change24h: f64,
    #[serde(default)]
    pub icon: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct PriceSnapshot {
    pub schema: u32,
    pub league: String,
    pub source: String,
    pub fetched_at: String,
    pub base_currency: String,
    /// 기준 재화로 환산한 주요 재화 (예: divine = 1 div 가 몇 ex)
    pub rates: BTreeMap<String, f64>,
    pub items: BTreeMap<String, PriceItem>,
}

impl PriceSnapshot {
    pub fn empty(league: &str, base: &str) -> PriceSnapshot {
        PriceSnapshot {
            schema: PRICES_SCHEMA,
            league: league.into(),
            source: "none".into(),
            fetched_at: String::new(),
            base_currency: base.into(),
            rates: BTreeMap::new(),
            items: BTreeMap::new(),
        }
    }

    pub fn fetched(&self) -> Option<DateTime<Utc>> {
        DateTime::parse_from_rfc3339(&self.fetched_at).ok().map(|d| d.with_timezone(&Utc))
    }

    pub fn age_minutes(&self, now: DateTime<Utc>) -> Option<i64> {
        self.fetched().map(|f| (now - f).num_minutes())
    }

    pub fn is_stale(&self, now: DateTime<Utc>, stale_after_min: u64) -> bool {
        self.age_minutes(now).map(|m| m > stale_after_min as i64).unwrap_or(true)
    }

    /// 1 div = ? ex
    pub fn divine_rate(&self) -> Option<f64> {
        self.rates.get("divine").copied().or_else(|| self.items.get("divine").map(|i| i.value)).filter(|v| *v > 0.0)
    }

    /// 재화 ID(ninja/trade id)로 기준 재화 단위 가격
    pub fn value_of(&self, id: &str) -> Option<f64> {
        if id == self.base_currency {
            return Some(1.0);
        }
        self.items.get(id).map(|i| i.value).or_else(|| self.rates.get(id).copied())
    }

    /// 이름(영/한)으로 찾기
    pub fn find_by_name(&self, name: &str) -> Option<(&String, &PriceItem)> {
        let n = name.trim().to_lowercase();
        self.items.iter().find(|(_, it)| {
            it.name.en.as_deref().map(|x| x.to_lowercase() == n).unwrap_or(false)
                || it.name.ko.as_deref().map(|x| x.to_lowercase() == n).unwrap_or(false)
        })
    }
}

/// 리그 이름을 폴더 이름으로
pub fn league_dir_name(league: &str) -> String {
    league.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

pub fn league_dir(app_data: &Path, league: &str) -> PathBuf {
    app_data.join(PRICES_DIR).join(league_dir_name(league))
}

pub fn load_latest(app_data: &Path, league: &str) -> Option<PriceSnapshot> {
    let p = league_dir(app_data, league).join("latest.json");
    let t = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(&t).ok()
}

/// latest.json + history/<YYYY-MM-DDTHH>.json 저장, 보관 기간 지난 기록 삭제
pub fn save(app_data: &Path, snap: &PriceSnapshot, retention_days: u64) -> Result<PathBuf> {
    let dir = league_dir(app_data, &snap.league);
    let hist = dir.join("history");
    std::fs::create_dir_all(&hist).context("시세 폴더 생성 실패")?;
    let text = serde_json::to_string_pretty(snap)?;
    let latest = dir.join("latest.json");
    let tmp = dir.join("latest.json.tmp");
    std::fs::write(&tmp, &text)?;
    std::fs::rename(&tmp, &latest)?;
    let ts = snap.fetched().unwrap_or_else(Utc::now);
    std::fs::write(hist.join(format!("{}.json", ts.format("%Y-%m-%dT%H"))), serde_json::to_string(snap)?)?;
    prune_history(&hist, ts - Duration::days(retention_days as i64));
    Ok(latest)
}

fn prune_history(hist: &Path, before: DateTime<Utc>) {
    let cutoff = before.format("%Y-%m-%dT%H").to_string();
    if let Ok(rd) = std::fs::read_dir(hist) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if let Some(stem) = name.strip_suffix(".json") {
                if stem < cutoff.as_str() {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct HistoryPoint {
    pub ts: String,
    pub value: f64,
}

/// 기록 스냅샷에서 한 재화의 시간별 추이
pub fn history_series(app_data: &Path, league: &str, item_id: &str) -> Vec<HistoryPoint> {
    let hist = league_dir(app_data, league).join("history");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&hist)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().map(|x| x == "json").unwrap_or(false)).collect())
        .unwrap_or_default();
    files.sort();
    files
        .iter()
        .filter_map(|p| {
            let t = std::fs::read_to_string(p).ok()?;
            let s: PriceSnapshot = serde_json::from_str(&t).ok()?;
            Some(HistoryPoint { ts: s.fetched_at.clone(), value: s.value_of(item_id)? })
        })
        .collect()
}

/// D5: 1 div 미만은 ex, 이상은 div 로 표시
pub fn format_price(value_ex: f64, divine_rate: Option<f64>, threshold_div: f64) -> String {
    match divine_rate {
        Some(r) if r > 0.0 && value_ex / r >= threshold_div => format!("{} div", trim_num(value_ex / r)),
        _ => format!("{} ex", trim_num(value_ex)),
    }
}

pub fn trim_num(v: f64) -> String {
    let a = v.abs();
    if a >= 100.0 {
        format!("{:.0}", v)
    } else if a >= 10.0 {
        format!("{:.1}", v).trim_end_matches(".0").to_string()
    } else if a >= 0.1 {
        let s = format!("{:.2}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        let s = format!("{:.4}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_load_history() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = PriceSnapshot::empty("Test League", "exalted");
        s.fetched_at = "2026-12-10T09:00:00Z".into();
        s.rates.insert("divine".into(), 300.0);
        s.items.insert(
            "divine".into(),
            PriceItem { name: LocalizedName { en: Some("Divine Orb".into()), ko: None }, category: "Currency".into(), value: 300.0, volume: 1.0, change24h: 0.0, icon: None },
        );
        save(dir.path(), &s, 14).unwrap();
        let mut s2 = s.clone();
        s2.fetched_at = "2026-12-10T10:00:00Z".into();
        s2.items.get_mut("divine").unwrap().value = 310.0;
        save(dir.path(), &s2, 14).unwrap();
        let l = load_latest(dir.path(), "Test League").unwrap();
        assert_eq!(l.items["divine"].value, 310.0);
        let h = history_series(dir.path(), "Test League", "divine");
        assert_eq!(h.len(), 2);
        // 오래된 기록 삭제
        let mut s3 = s.clone();
        s3.fetched_at = "2026-12-30T10:00:00Z".into();
        save(dir.path(), &s3, 14).unwrap();
        assert_eq!(history_series(dir.path(), "Test League", "divine").len(), 1);
        assert_eq!(s.find_by_name("divine orb").unwrap().0, "divine");
    }

    #[test]
    fn price_format() {
        assert_eq!(format_price(150.0, Some(300.0), 1.0), "150 ex");
        assert_eq!(format_price(450.0, Some(300.0), 1.0), "1.5 div");
        assert_eq!(format_price(12.34, None, 1.0), "12.3 ex");
        assert_eq!(format_price(0.5, Some(300.0), 1.0), "0.5 ex");
    }
}
