//! Craft of Exile 데이터 수집 (§3.3): 메인 페이지에서 `?v=` 버전을 읽어 바뀐 파일만 다시 받는다.
//! 저장: `%APPDATA%/po2nforce/coe/{data,common,prices,lang_en,lang_ko}.json` + versions.json

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{bail, Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::config::season::CraftOfExileCfg;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct CoeUpdateReport {
    pub checked_at: String,
    pub skipped: bool,
    pub changed: Vec<String>,
    pub versions: BTreeMap<String, String>,
    pub leagues: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct VersionsFile {
    checked_at: String,
    #[serde(flatten)]
    versions: BTreeMap<String, Value>,
}

/// "poecd={...}" → JSON (첫 '=' 앞을 잘라낸다)
pub fn strip_js_var(text: &str, var: &str) -> Result<Value> {
    let t = text.trim_start_matches('\u{feff}').trim();
    let i = t.find('=').context("JS 변수 대입 형식이 아님")?;
    let head = t[..i].trim();
    if !var.is_empty() && !head.ends_with(var) {
        tracing::warn!("Craft of Exile 변수 이름이 예상과 다름: {head} (예상 {var})");
    }
    let body = t[i + 1..].trim().trim_end_matches(';');
    serde_json::from_str(body).context("JSON 파싱 실패")
}

/// 메인 HTML 에서 파일별 ?v= 값
pub fn extract_versions(html: &str, cfg: &CraftOfExileCfg) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (k, f) in &cfg.files {
        let file = f.path.rsplit('/').next().unwrap_or(&f.path);
        if let Ok(re) = Regex::new(&format!(r"{}\?v=(\d+)", regex::escape(file))) {
            if let Some(c) = re.captures(html) {
                out.insert(k.clone(), c[1].to_string());
            }
        }
    }
    out
}

fn validate(key: &str, v: &Value) -> Result<()> {
    match key {
        "data" if v.get("modifiers").is_none() || v.get("tiers").is_none() || v.get("basemods").is_none() => bail!("data: modifiers/tiers/basemods 없음 (구조 변경?)"),
        "common" if v.get("leagues").is_none() => bail!("common: leagues 없음"),
        "prices" if v.get("data").is_none() => bail!("prices: data 없음"),
        k if k.starts_with("lang") && v.get("mod").is_none() => bail!("{k}: mod 사전 없음"),
        _ => Ok(()),
    }
}

pub async fn update(client: &reqwest::Client, cfg: &CraftOfExileCfg, dir: &Path, force: bool) -> Result<CoeUpdateReport> {
    std::fs::create_dir_all(dir)?;
    let vpath = dir.join("versions.json");
    let old: VersionsFile = std::fs::read_to_string(&vpath).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut rep = CoeUpdateReport { checked_at: chrono::Utc::now().to_rfc3339(), ..Default::default() };
    if !force {
        if let Ok(t) = chrono::DateTime::parse_from_rfc3339(&old.checked_at) {
            let age = chrono::Utc::now() - t.with_timezone(&chrono::Utc);
            if age.num_hours() < cfg.check_interval_hours as i64 && dir.join("data.json").exists() {
                rep.skipped = true;
                rep.versions = old.versions.iter().filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string()))).collect();
                return Ok(rep);
            }
        }
    }
    let html = crate::net::get_text(client, &format!("{}{}", cfg.base_url, cfg.page_path)).await.context("Craft of Exile 메인 페이지")?;
    let versions = extract_versions(&html, cfg);
    if versions.is_empty() {
        rep.warnings.push("메인 페이지에서 ?v= 버전을 찾지 못함 (사이트 구조 변경?) → 매번 다시 받음".into());
    }
    let mut new_versions = BTreeMap::new();
    for (k, f) in &cfg.files {
        let v = versions.get(k).cloned().unwrap_or_default();
        let prev = old.versions.get(k).and_then(|x| x.as_str()).unwrap_or("");
        let target = dir.join(format!("{k}.json"));
        if !force && !v.is_empty() && v == prev && target.exists() {
            new_versions.insert(k.clone(), v);
            continue;
        }
        let url = if v.is_empty() { format!("{}{}", cfg.base_url, f.path) } else { format!("{}{}?v={v}", cfg.base_url, f.path) };
        match crate::net::get_text(client, &url).await.and_then(|t| strip_js_var(&t, &f.var)) {
            Ok(json) => match validate(k, &json) {
                Ok(()) => {
                    let body = serde_json::to_string(&json)?;
                    // ?v= 가 없는 파일은 내용 해시로 변경 여부를 판단한다
                    let v = if v.is_empty() {
                        use sha2::Digest;
                        format!("sha:{}", hex::encode(&sha2::Sha256::digest(body.as_bytes())[..8]))
                    } else {
                        v
                    };
                    if v == prev && target.exists() {
                        new_versions.insert(k.clone(), v);
                        continue;
                    }
                    let tmp = dir.join(format!("{k}.json.tmp"));
                    std::fs::write(&tmp, body)?;
                    std::fs::rename(&tmp, &target)?;
                    rep.changed.push(k.clone());
                    new_versions.insert(k.clone(), v);
                }
                Err(e) => {
                    rep.warnings.push(format!("{e:#} → 이전 캐시 유지"));
                    new_versions.insert(k.clone(), prev.to_string());
                }
            },
            Err(e) => {
                rep.warnings.push(format!("{k} 받기 실패: {e:#} → 이전 캐시 유지"));
                new_versions.insert(k.clone(), prev.to_string());
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    if let Some(c) = std::fs::read_to_string(dir.join("common.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        rep.leagues = c["leagues"].as_array().map(|a| a.iter().filter_map(|l| l["name"].as_str().map(String::from)).collect()).unwrap_or_default();
    }
    if !crate::config::season::is_tbd(&cfg.expected_league) && !rep.leagues.contains(&cfg.expected_league) {
        rep.warnings.push(format!("Craft of Exile 에 '{}' 리그가 아직 없음 → 이전 시즌 데이터", cfg.expected_league));
    }
    rep.versions = new_versions.clone();
    let mut vf = VersionsFile { checked_at: rep.checked_at.clone(), versions: BTreeMap::new() };
    for (k, v) in new_versions {
        vf.versions.insert(k, Value::String(v));
    }
    std::fs::write(&vpath, serde_json::to_string_pretty(&vf)?)?;
    Ok(rep)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_and_extracts() {
        let v = strip_js_var("poecd={\"a\":1};", "poecd").unwrap();
        assert_eq!(v["a"], 1);
        let html = r#"<script src="json/poe2/main/poec_data.json?v=1781640702"></script> json/poe2/poec_common.json?v=17 "#;
        let cfg = CraftOfExileCfg::default();
        let vs = extract_versions(html, &cfg);
        assert_eq!(vs.get("data").map(String::as_str), Some("1781640702"));
        assert_eq!(vs.get("common").map(String::as_str), Some("17"));
        assert!(!vs.contains_key("prices"));
        assert!(validate("data", &serde_json::json!({"x":1})).is_err());
    }
}
