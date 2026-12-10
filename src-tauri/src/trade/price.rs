//! 시세 확인 전체 흐름 (§F2): 스택형은 로컬 시세, 그 밖은 trade2 단계적 완화 검색

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;

use super::client::{TradeClient, TradeError};
use super::query::{query_json, SearchSpec, StatFilter};
use super::relax::{base_spec, plan_filters, relax_steps};
use super::stats::{compute, confidence, Listing, PriceStats};
use crate::config::RuntimeConfig;
use crate::economy::ninja::slug_id;
use crate::economy::snapshot::{format_price, PriceSnapshot};
use crate::parser::types::{ParsedItem, Rarity, StatValue};
use crate::store::Db;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct PriceCheckResult {
    /// local | trade | unavailable
    pub mode: String,
    pub league: String,
    /// 대표 가격 (ex). 레어는 하위 25%, 스택형은 개당 시세
    pub value_ex: Option<f64>,
    pub display: String,
    pub range_display: String,
    pub stats: Option<PriceStats>,
    pub total: u32,
    pub relax_step: u32,
    pub requests_used: u32,
    /// high | mid | low
    pub confidence: String,
    pub filters: Vec<StatFilter>,
    pub query_id: Option<String>,
    pub web_url: Option<String>,
    pub cached: bool,
    #[ts(type = "number | null")]
    pub rate_limited_secs: Option<u64>,
    pub stale_prices: bool,
    pub notes: Vec<String>,
    pub error: Option<String>,
}

pub struct PriceContext<'a> {
    pub cfg: &'a RuntimeConfig,
    pub snapshot: Option<&'a PriceSnapshot>,
    pub client: &'a TradeClient,
    pub db: Option<&'a Db>,
    pub league: String,
    pub host: String,
}

/// 거래소 재화 이름 → 스냅샷 ID
fn currency_to_snapshot_id(cfg: &RuntimeConfig, trade_cur: &str) -> String {
    cfg.currency_ids.iter().find(|(_, v)| v.trade == trade_cur).map(|(_, v)| v.ninja.clone()).unwrap_or_else(|| trade_cur.to_string())
}

pub fn convert_listings(cfg: &RuntimeConfig, snap: Option<&PriceSnapshot>, listings: &mut [Listing]) {
    for l in listings.iter_mut() {
        let id = currency_to_snapshot_id(cfg, &l.currency);
        l.price_ex = snap
            .and_then(|s| s.value_of(&id))
            .map(|v| v * l.amount)
            .or(if id == "exalted" { Some(l.amount) } else { None });
    }
}

/// 스택형 아이템 로컬 시세 조회
pub fn local_price(item: &ParsedItem, snap: &PriceSnapshot) -> Option<(String, f64)> {
    let mut keys = vec![];
    if let Some(r) = &item.base_ref {
        keys.push(r.clone());
    }
    keys.push(item.base_type.clone());
    for k in &keys {
        if let Some((id, it)) = snap.find_by_name(k) {
            return Some((id.clone(), it.value));
        }
        let slug = slug_id(k);
        if let Some(it) = snap.items.get(&slug) {
            return Some((slug, it.value));
        }
    }
    None
}

fn cache_key(league: &str, q: &serde_json::Value) -> String {
    let mut h = Sha256::new();
    h.update(league.as_bytes());
    h.update(q.to_string().as_bytes());
    format!("trade:{}", hex::encode(&h.finalize()[..12]))
}

/// 거래소에서 열기 URL
pub fn web_url(cfg: &RuntimeConfig, host: &str, league: &str, query_id: &str) -> String {
    format!(
        "{}{}",
        host,
        cfg.trade
            .paths
            .web_search
            .replace("{realm}", &cfg.trade.realm)
            .replace("{league}", &urlencoding::encode(league))
            .replace("{query_id}", query_id)
    )
}

/// SearchSpec 하나로 검색 + 통계 (강화 가이드의 목표 아이템 가격 조회에도 쓴다)
pub async fn search_once(ctx: &PriceContext<'_>, spec: &SearchSpec) -> Result<(PriceCheckResult, bool), TradeError> {
    let cfg = ctx.cfg;
    let pc = &cfg.price_check;
    let q = query_json(spec);
    let key = cache_key(&ctx.league, &q);
    if let Some(mut cached) = ctx.db.and_then(|d| d.cache_get(&key)).and_then(|t| serde_json::from_str::<PriceCheckResult>(&t).ok()) {
        cached.cached = true;
        return Ok((cached, true));
    }
    let paths = &cfg.trade.paths;
    let limits = &cfg.trade.limits;
    let search = ctx.client.search(&ctx.host, &paths.search, &ctx.league, &q).await?;
    let mut res = PriceCheckResult { league: ctx.league.clone(), mode: "trade".into(), requests_used: 1, ..Default::default() };
    let mut listings = if search.result.is_empty() {
        vec![]
    } else {
        match ctx
            .client
            .fetch(&ctx.host, &paths.fetch, &search.result, &search.id, limits.fetch_batch_size as usize, limits.max_listings as usize)
            .await
        {
            Ok(l) => l,
            Err(TradeError::RateLimited { wait_secs }) => {
                res.rate_limited_secs = Some(wait_secs);
                vec![]
            }
            Err(e) => {
                res.error = Some(e.to_string());
                vec![]
            }
        }
    };
    convert_listings(cfg, ctx.snapshot, &mut listings);
    res.stats = compute(&listings, pc.dedupe_by_account, pc.outlier_method == "iqr", pc.low_percentile);
    res.total = search.total;
    res.query_id = Some(search.id.clone());
    res.web_url = Some(web_url(cfg, &ctx.host, &ctx.league, &search.id));
    res.filters = spec.stats.clone();
    if res.rate_limited_secs.is_none() && res.error.is_none() {
        if let Some(d) = ctx.db {
            d.cache_put(&key, &serde_json::to_string(&res).unwrap_or_default(), limits.cache_ttl_secs);
        }
    }
    Ok((res, false))
}

pub async fn price_check(ctx: &PriceContext<'_>, item: &ParsedItem, weight: &(dyn Fn(&StatValue) -> f64 + Sync)) -> PriceCheckResult {
    let cfg = ctx.cfg;
    let pc = &cfg.price_check;
    let now = chrono::Utc::now();
    let div = ctx.snapshot.and_then(|s| s.divine_rate());
    let fmt = |v: f64| format_price(v, div, pc.divine_display_threshold);
    let mut res = PriceCheckResult { league: ctx.league.clone(), confidence: "low".into(), ..Default::default() };
    let stale = ctx.snapshot.map(|s| s.is_stale(now, cfg.economy.stale_after_min)).unwrap_or(true);
    res.stale_prices = stale;

    // 1) 스택형: 로컬 시세 JSON (거래소 요청 없음)
    if item.is_stackable() {
        match ctx.snapshot.and_then(|s| local_price(item, s)) {
            Some((_id, v)) => {
                res.mode = "local".into();
                res.value_ex = Some(v);
                res.display = fmt(v);
                let stack = item.properties.stack_size.unwrap_or(1).max(1) as f64;
                if stack > 1.0 {
                    res.range_display = format!("{}개 = {}", stack as u32, fmt(v * stack));
                }
                res.confidence = "high".into();
            }
            None => {
                res.mode = "unavailable".into();
                res.error = Some("로컬 재화 시세에 없는 항목 (대시보드에서 시세 갱신 필요)".into());
            }
        }
        return res;
    }

    // 2) 장비: 단계적 완화 검색
    if item.flags.unidentified && item.rarity != Rarity::Unique {
        res.notes.push("미확인 아이템: 베이스 기준으로만 검색".into());
    }
    let base = base_spec(item, pc.online_only);
    if base.type_name.is_none() && base.name.is_none() {
        res.mode = "unavailable".into();
        res.error = Some("베이스를 사전에서 찾지 못해 검색할 수 없음".into());
        return res;
    }
    let filters = plan_filters(item, weight, pc);
    res.filters = filters.clone();
    let max_req = cfg.trade.limits.max_requests_per_check.max(1) as usize;
    let steps: Vec<SearchSpec> = relax_steps(&base, &filters, pc, max_req);
    let mut used = 0u32;

    for (i, spec) in steps.iter().enumerate() {
        match search_once(ctx, spec).await {
            Ok((mut r, cached)) => {
                if !cached {
                    used += 1;
                }
                r.relax_step = i as u32;
                let count = r.stats.as_ref().map(|s| s.count).unwrap_or(0);
                if let Some(s) = &r.stats {
                    r.value_ex = Some(s.p25);
                    r.display = format!("≈ {}", fmt(s.median));
                    r.range_display = format!("{} ~ {}", fmt(s.min), fmt(s.max));
                    r.confidence = confidence(s.count, i, r.total).into();
                } else {
                    r.display = "매물 없음".into();
                    r.confidence = "low".into();
                }
                res = PriceCheckResult { stale_prices: stale, notes: res.notes.clone(), ..r };
                if count >= pc.min_results_before_relax || res.rate_limited_secs.is_some() {
                    break;
                }
            }
            Err(TradeError::RateLimited { wait_secs }) => {
                res.rate_limited_secs = Some(wait_secs);
                res.error = Some(format!("요청 제한: {wait_secs}초 뒤 다시 시도 (자동 재시도 안 함)"));
                break;
            }
            Err(e) => {
                res.error = Some(e.to_string());
                break;
            }
        }
    }
    res.requests_used = used;
    if res.mode.is_empty() {
        res.mode = "unavailable".into();
    }
    if stale {
        res.notes.push("재화 시세가 오래됨 → 환산 가격이 부정확할 수 있음".into());
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::economy::snapshot::{LocalizedName, PriceItem};

    #[test]
    fn converts_and_finds_local() {
        let cfg = RuntimeConfig::default();
        let mut snap = PriceSnapshot::empty("L", "exalted");
        snap.items.insert(
            "divine".into(),
            PriceItem { name: LocalizedName { en: Some("Divine Orb".into()), ko: Some("신성한 오브".into()) }, category: "Currency".into(), value: 300.0, volume: 0.0, change24h: 0.0, icon: None },
        );
        let mut l = vec![Listing { amount: 2.0, currency: "divine".into(), price_ex: None, account: "a".into() }];
        convert_listings(&cfg, Some(&snap), &mut l);
        assert_eq!(l[0].price_ex, Some(600.0));

        let text = std::fs::read_to_string(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ko/KoCurrencyDivine.txt")).unwrap();
        let item = crate::parser::parse(&crate::gamedata::test_support::GAMEDATA, &text).unwrap();
        assert_eq!(local_price(&item, &snap).unwrap().1, 300.0);
    }
}
