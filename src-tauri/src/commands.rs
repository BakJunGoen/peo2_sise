//! 프론트엔드에서 부르는 Tauri 명령 (invoke)

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use ts_rs::TS;

use crate::analysis::{Stage, StageRecommendation};
use crate::config::{ConfigStatus, RuntimeConfig};
use crate::craft::CraftGuide;
use crate::economy::snapshot::{self, HistoryPoint, PriceSnapshot};
use crate::llm::{LlmResponse, LlmStatus};
use crate::parser::types::ParsedItem;
use crate::services::{self, AnalyzeResponse, EconomyRefresh};
use crate::state::{AppState, CaptureEvent};
use crate::store::{db::HistoryEntry, UserSettings};
use crate::trade::PriceCheckResult;

type St<'a> = State<'a, Arc<AppState>>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct AppStatus {
    pub app_version: String,
    pub season: String,
    pub config_dir: String,
    pub resource_root: String,
    pub app_data: String,
    pub trade_league: String,
    pub trade_league_how: Option<String>,
    pub ninja_league: String,
    pub trade_leagues: Vec<String>,
    pub ninja_leagues: Vec<String>,
    pub stage: Stage,
    pub stage_recommendation: StageRecommendation,
    pub snapshot_fetched_at: Option<String>,
    pub snapshot_source: Option<String>,
    pub snapshot_items: u32,
    pub snapshot_stale: bool,
    pub divine_rate: Option<f64>,
    pub economy_error: Option<String>,
    pub bases: u32,
    pub stats: u32,
    pub coe_version: Option<String>,
    pub coe_leagues: Vec<String>,
    pub meta_source: String,
    pub meta_sample: u32,
    pub meta_generated_at: String,
    pub data_errors: Vec<String>,
    pub hotkey_errors: Vec<String>,
    pub collector_log: Vec<String>,
    pub llm: LlmStatus,
    pub offline: bool,
}

#[tauri::command]
pub fn get_runtime_config(st: St) -> RuntimeConfig {
    st.cfg()
}

#[tauri::command]
pub fn get_config_status(st: St) -> ConfigStatus {
    st.loaded.read().unwrap().status.clone()
}

#[tauri::command]
pub fn get_app_status(st: St) -> AppStatus {
    let cfg = st.cfg();
    let snap = st.snapshot();
    let ls = st.league.read().unwrap().clone();
    let gd = st.gamedata.read().unwrap().clone();
    let coe = st.coe.read().unwrap().clone();
    let meta = st.meta.read().unwrap().clone();
    AppStatus {
        app_version: crate::config::constants::APP_VERSION.into(),
        season: st.season.clone(),
        config_dir: st.paths.config_dir.display().to_string(),
        resource_root: st.paths.resource_root.display().to_string(),
        app_data: st.paths.app_data.display().to_string(),
        trade_league: st.trade_league(),
        trade_league_how: ls.trade.as_ref().map(|l| l.how.clone()),
        ninja_league: st.ninja_league(),
        trade_leagues: ls.trade_list.clone(),
        ninja_leagues: ls.ninja_list.clone(),
        stage: st.current_stage(),
        stage_recommendation: st.stage_recommendation(),
        snapshot_fetched_at: snap.as_ref().map(|s| s.fetched_at.clone()),
        snapshot_source: snap.as_ref().map(|s| s.source.clone()),
        snapshot_items: snap.as_ref().map(|s| s.items.len() as u32).unwrap_or(0),
        snapshot_stale: snap.as_ref().map(|s| s.is_stale(chrono::Utc::now(), cfg.economy.stale_after_min)).unwrap_or(true),
        divine_rate: snap.as_ref().and_then(|s| s.divine_rate()),
        economy_error: st.economy_error.read().unwrap().clone(),
        bases: gd.bases.len() as u32,
        stats: gd.stats.len() as u32,
        coe_version: coe.as_ref().map(|c| c.version.clone()),
        coe_leagues: coe.as_ref().map(|c| c.leagues.clone()).unwrap_or_default(),
        meta_source: meta.auto.source.clone(),
        meta_sample: meta.auto.sample_size,
        meta_generated_at: meta.auto.generated_at.clone(),
        data_errors: st.data_errors.read().unwrap().clone(),
        hotkey_errors: st.hotkey_errors.read().unwrap().clone(),
        collector_log: st.collector_log.read().unwrap().clone(),
        llm: st.llm.status(st.db.as_ref()),
        offline: crate::net::is_offline(),
    }
}

#[tauri::command]
pub fn get_settings(st: St) -> UserSettings {
    st.settings.read().unwrap().clone()
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, st: St<'_>, settings: UserSettings) -> Result<(), String> {
    let old_hotkeys = st.settings.read().unwrap().hotkeys.clone();
    let llm_before = st.cfg().llm;
    st.save_settings(settings.clone()).map_err(|e| format!("{e:#}"))?;
    if old_hotkeys != settings.hotkeys {
        crate::capture::hotkey::register_all(&app);
    }
    let llm_after = st.cfg().llm;
    if llm_before.enabled != llm_after.enabled || llm_before.model != llm_after.model || llm_before.command != llm_after.command {
        let s = st.inner().clone();
        tauri::async_runtime::spawn(async move {
            if s.cfg().llm.enabled {
                let _ = s.llm.start().await;
            } else {
                s.llm.shutdown().await;
            }
        });
    }
    let _ = app.emit("settings-changed", ());
    Ok(())
}

#[tauri::command]
pub fn parse_item(st: St, text: String) -> Result<ParsedItem, String> {
    services::parse_text(&st, &text)
}

#[tauri::command]
pub fn analyze_item(st: St, text: String, stage: Option<String>) -> Result<AnalyzeResponse, String> {
    services::analyze_text(&st, &text, stage.as_deref())
}

#[tauri::command]
pub async fn price_check(st: St<'_>, text: String, stage: Option<String>) -> Result<PriceCheckResult, String> {
    let item = services::parse_text(&st, &text)?;
    let stage = services::resolve_stage(&st, stage.as_deref());
    Ok(services::price_check(&st, &item, stage).await)
}

#[tauri::command]
pub async fn craft_guide(st: St<'_>, text: String, stage: Option<String>, current_price: Option<f64>, search_targets: Option<bool>) -> Result<CraftGuide, String> {
    let item = services::parse_text(&st, &text)?;
    let stage = services::resolve_stage(&st, stage.as_deref());
    Ok(services::craft_guide(&st, &item, stage, current_price, search_targets.unwrap_or(true)).await)
}

#[tauri::command]
pub async fn llm_explain(st: St<'_>, text: String, stage: Option<String>, price: Option<PriceCheckResult>) -> Result<LlmResponse, String> {
    let item = services::parse_text(&st, &text)?;
    let stage = services::resolve_stage(&st, stage.as_deref());
    Ok(services::explain(&st, &item, stage, price.as_ref()).await)
}

#[tauri::command]
pub async fn llm_restart(st: St<'_>) -> Result<LlmStatus, String> {
    let r = st.llm.start().await;
    let s = st.llm.status(st.db.as_ref());
    r.map(|_| s.clone()).or(Ok(s))
}

#[tauri::command]
pub fn get_economy(st: St) -> Option<PriceSnapshot> {
    st.snapshot().map(|s| (*s).clone())
}

#[tauri::command]
pub async fn refresh_economy(app: AppHandle, st: St<'_>, manual: Option<bool>) -> Result<EconomyRefresh, String> {
    let r = services::refresh_economy(&st, manual.unwrap_or(true)).await;
    if r.ok {
        let _ = app.emit("economy-updated", ());
    }
    Ok(r)
}

#[tauri::command]
pub fn get_price_history(st: St, item_id: String) -> Vec<HistoryPoint> {
    snapshot::history_series(&st.paths.app_data, &st.ninja_league(), &item_id)
}

#[tauri::command]
pub fn get_history(st: St, limit: Option<usize>) -> Vec<HistoryEntry> {
    st.db.as_ref().map(|d| d.history_list(limit.unwrap_or(200))).unwrap_or_default()
}

#[tauri::command]
pub fn set_stage(app: AppHandle, st: St, stage: Option<String>) -> Result<Stage, String> {
    let league = st.trade_league();
    let mut s = st.settings.read().unwrap().clone();
    match stage.as_deref().and_then(Stage::parse) {
        Some(x) => {
            s.stage_by_league.insert(league, x.key().into());
        }
        None => {
            s.stage_by_league.remove(&league);
        }
    }
    st.save_settings(s).map_err(|e| format!("{e:#}"))?;
    let cur = st.current_stage();
    let _ = app.emit("stage-changed", cur);
    Ok(cur)
}

#[tauri::command]
pub fn reload_data(st: St) -> Vec<String> {
    st.reload_config();
    st.reload_data();
    st.data_errors.read().unwrap().clone()
}

#[tauri::command]
pub async fn run_collector(st: St<'_>, which: String) -> Result<String, String> {
    match which.as_str() {
        "coe" => services::collect_coe(&st, true).await.map(|r| serde_json::to_string(&r).unwrap_or_default()),
        "ninja" => services::collect_ninja_builds(&st).await.map(|r| serde_json::to_string(&r).unwrap_or_default()),
        "leagues" => {
            services::resolve_leagues(&st).await;
            Ok(st.trade_league())
        }
        _ => Err(format!("알 수 없는 수집기: {which}")),
    }
}

#[tauri::command]
pub fn get_last_capture(st: St) -> Option<CaptureEvent> {
    st.last_capture.read().unwrap().clone()
}

/// 대시보드 수동 붙여넣기 → 오버레이에 띄우기 (테스트·디버깅용, §F1 수동 모드)
#[tauri::command]
pub fn show_manual_capture(app: AppHandle, st: St, text: String, mode: Option<String>) -> Result<CaptureEvent, String> {
    let ev = crate::capture::hotkey::make_event(&st, text, mode.unwrap_or_else(|| "analyze".into()), true, 0);
    crate::capture::hotkey::show_overlay(&app, &ev, false);
    Ok(ev)
}

#[tauri::command]
pub fn hide_overlay(app: AppHandle) {
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.hide();
    }
}

#[tauri::command]
pub fn show_window(app: AppHandle, label: String) {
    if let Some(w) = app.get_webview_window(&label) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}
