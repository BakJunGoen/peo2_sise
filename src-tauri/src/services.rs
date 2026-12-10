//! 기능 서비스: 명령(commands.rs)과 단축키 처리에서 같이 쓴다. Tauri 와 무관하게 테스트할 수 있게 둔다.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;

use crate::analysis::{score, AnalysisResult, ScoreInput, Stage, StageRecommendation};
use crate::craft::{self, CraftGuide, CraftInputs, TargetPrice};
use crate::economy::ninja;
use crate::economy::snapshot::{self, PriceSnapshot};
use crate::llm::LlmResponse;
use crate::parser::types::{ParsedItem, StatValue};
use crate::state::AppState;
use crate::trade::{self, league, PriceCheckResult, PriceContext};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct AnalyzeResponse {
    pub item: ParsedItem,
    pub analysis: Option<AnalysisResult>,
    pub stage: Stage,
    pub stage_recommendation: StageRecommendation,
    pub error: Option<String>,
}

pub fn parse_text(st: &AppState, text: &str) -> Result<ParsedItem, String> {
    let gd = st.gamedata.read().unwrap().clone();
    crate::parser::parse(&gd, text).map_err(|e| e.to_string())
}

pub fn resolve_stage(st: &AppState, stage: Option<&str>) -> Stage {
    stage.and_then(Stage::parse).unwrap_or_else(|| st.current_stage())
}

/// 옵션 가치 가중치 (현재 단계 프로필)
pub fn weight_fn(st: &AppState, stage: Stage, category: Option<String>) -> impl Fn(&StatValue) -> f64 {
    let profiles = st.profiles.read().unwrap().clone();
    move |s: &StatValue| profiles.get(stage).map(|p| p.weight_for(category.as_deref(), s.stat_id.as_deref(), s.trade_id.as_deref())).unwrap_or(1.0)
}

pub fn analyze(st: &AppState, item: &ParsedItem, stage: Stage) -> Option<AnalysisResult> {
    let cfg = st.cfg();
    let profiles = st.profiles.read().unwrap().clone();
    let profile = profiles.get(stage)?;
    let meta = st.meta.read().unwrap().lookup(item.category.as_deref(), item.base_ref.as_deref(), cfg.ninja_builds.min_sample_for_confidence);
    let coe = st.coe.read().unwrap().clone();
    let base_id = coe.as_ref().and_then(|c| item.base_ref.as_deref().and_then(|b| c.base_id_for(b)).map(String::from));
    let pool = match (&coe, &base_id) {
        (Some(c), Some(b)) => Some(c.pool_for(b)),
        _ => None,
    };
    let top = pool.as_ref().and_then(|p| p.top_tier_ilvl());
    let max_tier_of = |m: &crate::parser::types::ModLine| -> Option<u32> {
        let (c, b, p) = (coe.as_ref()?, base_id.as_ref()?, pool.as_ref()?);
        let (mid, _) = c.match_mod(b, m)?;
        p.mods.iter().find(|x| x.mod_id == mid).map(|x| x.tier_count()).or_else(|| c.tiers.get(&mid).and_then(|t| t.get(b)).map(|t| t.len() as u32))
    };
    Some(score(ScoreInput {
        item,
        profile,
        stage,
        meta,
        thresholds: &cfg.analysis.grade_thresholds,
        top_tier_ilvl: top,
        top_tier_fallback: cfg.gamedata.max_tier_ilvl_fallback,
        max_tier_of: &max_tier_of,
    }))
}

pub fn analyze_text(st: &AppState, text: &str, stage: Option<&str>) -> Result<AnalyzeResponse, String> {
    let item = parse_text(st, text)?;
    let stage = resolve_stage(st, stage);
    let analysis = analyze(st, &item, stage);
    let title = item.name.clone().map(|n| format!("{n} · {}", item.base_type)).unwrap_or_else(|| item.base_type.clone());
    let summary = analysis.as_ref().map(|a| format!("[{}] 잠재력 {} ({})", stage.key(), a.grade, a.score)).unwrap_or_default();
    if let Some(db) = &st.db {
        db.history_add(&item.hash, &title, &summary, &item.raw_text);
    }
    Ok(AnalyzeResponse { item, error: analysis.is_none().then(|| "단계 프로필을 읽지 못함".to_string()), analysis, stage, stage_recommendation: st.stage_recommendation() })
}

pub async fn price_check(st: &AppState, item: &ParsedItem, stage: Stage) -> PriceCheckResult {
    let cfg = st.cfg();
    let snap = st.snapshot();
    let ctx = PriceContext { cfg: &cfg, snapshot: snap.as_deref(), client: &st.trade, db: st.db.as_ref(), league: st.trade_league(), host: st.trade_host(item.lang) };
    let w = weight_fn(st, stage, item.category.clone());
    trade::price_check(&ctx, item, &w).await
}

pub async fn craft_guide(st: &AppState, item: &ParsedItem, stage: Stage, current_price: Option<f64>, search_targets: bool) -> CraftGuide {
    let cfg = st.cfg();
    let Some(coe) = st.coe.read().unwrap().clone() else {
        return CraftGuide::unavailable(stage, "Craft of Exile 데이터 없음 (데이터 수집 필요)");
    };
    let profiles = st.profiles.read().unwrap().clone();
    let Some(profile) = profiles.get(stage) else { return CraftGuide::unavailable(stage, "단계 프로필 없음") };
    let catalog = st.catalog.read().unwrap().clone();
    let gd = st.gamedata.read().unwrap().clone();
    let snap = st.snapshot();
    let budget = match stage {
        Stage::Starter => cfg.craft.budget_cap_div.starter,
        Stage::Mid => cfg.craft.budget_cap_div.mid,
        Stage::End => cfg.craft.budget_cap_div.end,
    };
    let expected = (!crate::config::season::is_tbd(&cfg.craftofexile.expected_league)).then(|| cfg.craftofexile.expected_league.clone());
    let inp = CraftInputs {
        item,
        profile,
        stage,
        coe: &coe,
        catalog: &catalog,
        features: &cfg.features,
        snapshot: snap.as_deref(),
        stats: &gd.stats,
        iterations: cfg.craft.sim_iterations,
        budget_div: budget,
        expected_league: expected,
        divine_display_threshold: cfg.price_check.divine_display_threshold,
    };
    let prep = match craft::prepare(&inp) {
        Ok(p) => p,
        Err(e) => return CraftGuide::unavailable(stage, &e),
    };
    // 목표 스펙 시세: 거래소 검색 (요청 예산 안에서, 목표마다 1회)
    let mut prices = vec![];
    let mut used = 0u32;
    let budget_req = cfg.trade.limits.max_requests_per_check;
    for (view, _) in &prep.targets {
        let mut tp = TargetPrice { price_ex: None, estimated: true };
        if search_targets && used < budget_req {
            if let Some(spec) = &view.price_spec {
                let ctx = PriceContext { cfg: &cfg, snapshot: snap.as_deref(), client: &st.trade, db: st.db.as_ref(), league: st.trade_league(), host: st.trade_host(item.lang) };
                match trade::price::search_once(&ctx, spec).await {
                    Ok((r, cached)) => {
                        if !cached {
                            used += 1;
                        }
                        // 보수적으로 하위 분위 가격 (target_price_percentile)
                        if let Some(s) = &r.stats {
                            if s.count >= 3 {
                                tp = TargetPrice { price_ex: Some(s.p25), estimated: false };
                            }
                        }
                    }
                    Err(e) => tracing::info!("목표 시세 검색 실패: {e}"),
                }
            }
        }
        prices.push(tp);
    }
    craft::finish(&inp, prep, &prices, current_price)
}

pub fn llm_cache_key(item: &ParsedItem, stage: Stage, snap: Option<&PriceSnapshot>) -> String {
    let mut h = Sha256::new();
    h.update(item.hash.as_bytes());
    h.update(stage.key().as_bytes());
    h.update(snap.map(|s| s.fetched_at.as_str()).unwrap_or("").as_bytes());
    hex::encode(&h.finalize()[..10])
}

pub async fn explain(st: &AppState, item: &ParsedItem, stage: Stage, price: Option<&PriceCheckResult>) -> LlmResponse {
    let Some(analysis) = analyze(st, item, stage) else {
        return LlmResponse { ok: false, advice: None, error: Some("분석 결과 없음".into()), cached: false, model: String::new(), latency_ms: 0 };
    };
    let snap = st.snapshot();
    let key = llm_cache_key(item, stage, snap.as_deref());
    let prompt = crate::llm::prompt::build_prompt(item, &analysis, price, None);
    st.llm.explain(st.db.as_ref(), &key, &prompt).await
}

// ---------------------------------------------------------------------------
// 리그 / 재화 시세
// ---------------------------------------------------------------------------

pub async fn resolve_leagues(st: &AppState) {
    let cfg = st.cfg();
    let host = cfg.trade.hosts.get("default").cloned().unwrap_or_default();
    let trade_list = st.trade.leagues(&host, &cfg.trade.paths.data_leagues, &cfg.trade.realm).await;
    let ninja_list = ninja::fetch_leagues(&st.http, &cfg.economy).await;
    let mut ls = st.league.write().unwrap();
    match trade_list {
        Ok(l) => {
            ls.trade_list = l.iter().map(|x| x.id.clone()).collect();
            ls.trade = Some(league::resolve(&cfg.league, &cfg.league.trade_id, &l));
        }
        Err(e) => {
            tracing::warn!("거래소 리그 목록 실패: {e}");
            ls.trade = Some(league::resolve(&cfg.league, &cfg.league.trade_id, &[]));
        }
    }
    match ninja_list {
        Ok(l) => {
            ls.ninja_list = l.iter().map(|x| x.id.clone()).collect();
            ls.ninja = Some(league::resolve(&cfg.league, &cfg.league.ninja_id, &l));
        }
        Err(e) => {
            tracing::warn!("poe.ninja 리그 목록 실패: {e:#}");
            ls.ninja = ls.trade.clone();
        }
    }
    tracing::info!("리그: trade={:?} ninja={:?}", ls.trade, ls.ninja);
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct EconomyRefresh {
    pub ok: bool,
    pub source: String,
    pub items: u32,
    pub fetched_at: String,
    pub error: Option<String>,
    #[ts(type = "number | null")]
    pub cooldown_secs: Option<u64>,
}

pub async fn refresh_economy(st: &AppState, manual: bool) -> EconomyRefresh {
    let cfg = st.cfg();
    if manual {
        let mut last = st.last_manual_refresh.lock().unwrap();
        let cd = Duration::from_secs(cfg.economy.manual_refresh_cooldown_min * 60);
        if let Some(t) = *last {
            if t.elapsed() < cd {
                return EconomyRefresh { ok: false, source: String::new(), items: 0, fetched_at: String::new(), error: Some("수동 새로고침은 5분에 한 번".into()), cooldown_secs: Some((cd - t.elapsed()).as_secs()) };
            }
        }
        *last = Some(Instant::now());
    }
    let league = st.ninja_league();
    let gd = st.gamedata.read().unwrap().clone();
    let res = ninja::fetch_snapshot(&st.http, &cfg.economy, &league, Some(&gd.bases)).await;
    let snap = match res {
        Ok(s) => Ok(s),
        Err(e) => {
            // 보조 출처: Craft of Exile 시세 파일
            let coe_prices = st.paths.data(&cfg.craftofexile.cache_dir).join("prices.json");
            let bundled = st.paths.resource(&cfg.gamedata.data_dir).join("coe/prices.json");
            let v = std::fs::read_to_string(&coe_prices).or_else(|_| std::fs::read_to_string(&bundled)).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
            match v.map(|v| ninja::snapshot_from_coe_prices(&v, &league, &cfg.economy.base_currency, &chrono::Utc::now().to_rfc3339())) {
                Some(Ok(s)) => {
                    tracing::warn!("poe.ninja 실패 → Craft of Exile 시세 사용: {e:#}");
                    Ok(s)
                }
                _ => Err(format!("{e:#}")),
            }
        }
    };
    match snap {
        Ok(s) => {
            if let Err(e) = snapshot::save(&st.paths.app_data, &s, cfg.economy.history_retention_days) {
                tracing::warn!("시세 저장 실패: {e:#}");
            }
            let out = EconomyRefresh { ok: true, source: s.source.clone(), items: s.items.len() as u32, fetched_at: s.fetched_at.clone(), error: None, cooldown_secs: None };
            *st.snapshot.write().unwrap() = Some(Arc::new(s));
            *st.economy_error.write().unwrap() = None;
            out
        }
        Err(e) => {
            *st.economy_error.write().unwrap() = Some(e.clone());
            EconomyRefresh { ok: false, source: String::new(), items: 0, fetched_at: String::new(), error: Some(e), cooldown_secs: None }
        }
    }
}

// ---------------------------------------------------------------------------
// 수집기
// ---------------------------------------------------------------------------

pub async fn collect_coe(st: &AppState, force: bool) -> Result<crate::collect::craftofexile::CoeUpdateReport, String> {
    let cfg = st.cfg();
    if !cfg.craftofexile.enabled {
        return Err("craftofexile.enabled = false".into());
    }
    let dir = st.paths.data(&cfg.craftofexile.cache_dir);
    let rep = crate::collect::craftofexile::update(&st.http, &cfg.craftofexile, &dir, force).await.map_err(|e| format!("{e:#}"))?;
    if !rep.changed.is_empty() {
        st.reload_data();
    }
    st.log_collector(format!("Craft of Exile: 변경 {:?}, 경고 {}건{}", rep.changed, rep.warnings.len(), if rep.skipped { " (주기 전, 건너뜀)" } else { "" }));
    Ok(rep)
}

pub async fn collect_ninja_builds(st: &AppState) -> Result<crate::collect::ninja_builds::BuildsReport, String> {
    use crate::collect::ninja_builds::*;
    let cfg = st.cfg();
    let nb = &cfg.ninja_builds;
    if !nb.enabled {
        return Err("ninja_builds.enabled = false".into());
    }
    let mut rep = BuildsReport::default();
    // 리그 URL
    let idx_url = format!("{}{}", nb.base_url, nb.paths.get("index_state").cloned().unwrap_or_default());
    let idx = crate::net::get_text(&st.http, &idx_url).await.ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).unwrap_or_default();
    let league_url = pick_league_url(&idx, &cfg.league.display_name, &nb.league_url).ok_or("poe.ninja 빌드 리그를 고르지 못함")?;
    rep.league_url = league_url.clone();
    let out_dir = st.paths.data(&nb.cache_dir).join(&st.season).join("characters");
    let script = st.paths.resource(&nb.collector_script);
    let script2 = script.clone();
    let nb2 = nb.clone();
    let out2 = out_dir.clone();
    let lu = league_url.clone();
    match tokio::task::spawn_blocking(move || run_collector(&nb2, &script2, &out2, &lu)).await {
        Ok(Ok(log)) => {
            rep.collected = true;
            st.log_collector(format!("poe.ninja 빌드 수집: {}", log.lines().last().unwrap_or("")));
        }
        Ok(Err(e)) => rep.warnings.push(format!("{e:#}")),
        Err(e) => rep.warnings.push(e.to_string()),
    }
    // 집계 (수집 실패여도 이전 JSON 이 있으면 집계)
    let gd = st.gamedata.read().unwrap().clone();
    match aggregate(&out_dir, &gd.bases, nb, &st.season, &league_url) {
        Ok(meta) => {
            rep.characters = meta.sample_size;
            rep.slots = meta.slots.len() as u32;
            rep.items = meta.slots.values().map(|v| v.iter().map(|e| e.count).sum::<u32>()).sum();
            let out = st.paths.data(&cfg.analysis.meta_bases_file);
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p).ok();
            }
            std::fs::write(&out, serde_json::to_string_pretty(&meta).unwrap_or_default()).map_err(|e| e.to_string())?;
            rep.output = out.display().to_string();
            st.reload_data();
        }
        Err(e) => rep.warnings.push(format!("집계: {e:#}")),
    }
    Ok(rep)
}
