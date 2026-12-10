//! PO2NFORCE — PoE2 아이템 분석 · 시세 · 강화 가이드 오버레이 (개인용)
//! 전체 설계: docs/PLANNING.md

pub mod analysis;
pub mod capture;
pub mod collect;
pub mod commands;
pub mod config;
pub mod craft;
pub mod economy;
pub mod gamedata;
pub mod llm;
pub mod net;
pub mod parser;
pub mod services;
pub mod state;
pub mod store;
pub mod trade;

use std::sync::Arc;
use std::time::Duration;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager, WindowEvent};

use state::AppState;

fn init_logging(app_data: &std::path::Path) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let level = std::env::var(config::constants::ENV_LOG).unwrap_or_else(|_| "info".into());
    let filter = tracing_subscriber::EnvFilter::try_new(format!("po2nforce_lib={level},po2nforce={level},warn")).unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let dir = app_data.join(config::constants::LOG_DIR);
    std::fs::create_dir_all(&dir).ok();
    let appender = tracing_appender::rolling::daily(dir, "po2nforce.log");
    let (nb, guard) = tracing_appender::non_blocking(appender);
    let _ = tracing_subscriber::fmt().with_env_filter(filter).with_writer(nb).with_ansi(false).try_init();
    Some(guard)
}

/// 백그라운드 작업: 리그 확인 → 시세 폴링 → LLM 예열 → 수집기
fn spawn_background(app: tauri::AppHandle, st: Arc<AppState>) {
    // 시세 + 리그
    {
        let st = st.clone();
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            services::resolve_leagues(&st).await;
            st.load_snapshot_from_disk();
            let _ = app.emit("status-changed", ());
            loop {
                let cfg = st.cfg();
                let stale = st.snapshot().map(|s| s.age_minutes(chrono::Utc::now()).map(|m| m >= cfg.economy.poll_interval_min as i64).unwrap_or(true)).unwrap_or(true);
                if stale && !net::is_offline() {
                    let r = services::refresh_economy(&st, false).await;
                    if r.ok {
                        let _ = app.emit("economy-updated", ());
                    } else {
                        tracing::warn!("시세 갱신 실패: {:?}", r.error);
                        let _ = app.emit("status-changed", ());
                    }
                }
                tokio::time::sleep(Duration::from_secs(60)).await;
            }
        });
    }
    // LLM 예열
    {
        let st = st.clone();
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if st.cfg().llm.enabled {
                if let Err(e) = st.llm.start().await {
                    tracing::warn!("LLM 시작 실패 (LLM 없이 동작): {e:#}");
                }
                let _ = app.emit("status-changed", ());
            }
        });
    }
    // 수집기 (하루 1회)
    {
        let st = st.clone();
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(20)).await;
            loop {
                if !net::is_offline() {
                    if let Err(e) = services::collect_coe(&st, false).await {
                        st.log_collector(format!("Craft of Exile 실패: {e}"));
                    }
                    let cfg = st.cfg();
                    if cfg.ninja_builds.enabled {
                        let meta_file = st.paths.data(&cfg.analysis.meta_bases_file);
                        let age_h = std::fs::metadata(&meta_file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map(|d| d.as_secs() / 3600);
                        let due = age_h.map(|h| h >= cfg.ninja_builds.refresh_hours).unwrap_or(true);
                        let has_ego = llm::acp_client::resolve_command(&cfg.ninja_builds.ego_browser_command).is_some();
                        if due && has_ego {
                            match services::collect_ninja_builds(&st).await {
                                Ok(r) => st.log_collector(format!("poe.ninja 빌드: 캐릭터 {}명, 슬롯 {}개 {:?}", r.characters, r.slots, r.warnings)),
                                Err(e) => st.log_collector(format!("poe.ninja 빌드 실패: {e}")),
                            }
                        } else if due && !has_ego {
                            st.log_collector("poe.ninja 빌드: ego-browser 없음 → 수집 생략 (이전 데이터/직접 관리 표 사용)");
                        }
                    }
                    let _ = app.emit("status-changed", ());
                }
                tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
            }
        });
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let res_dir = app.path().resource_dir().ok();
            // 로그를 먼저 켜야 데이터 로딩 기록이 남는다
            config::env::load_dotenv();
            let guard = init_logging(&config::resolve_app_data());
            app.manage(guard);
            let st = Arc::new(AppState::init(res_dir));
            tracing::info!(
                "PO2NFORCE {} 시작 — season={} config={} data={}",
                config::constants::APP_VERSION,
                st.season,
                st.paths.config_dir.display(),
                st.paths.app_data.display()
            );
            let status = st.loaded.read().unwrap().status.clone();
            tracing::info!("설정 상태: TBD {}건, provisional {}건, 오류 {}건", status.tbd.len(), status.provisional.len(), status.errors.len());
            app.manage(st.clone());

            // 시즌 설정 파일 변경 감지 → 다시 읽기
            {
                let st2 = st.clone();
                let handle = app.handle().clone();
                let file = st.loaded.read().unwrap().season_file.clone();
                if let Err(e) = config::spawn_watcher(file, move || {
                    st2.reload_config();
                    let _ = handle.emit("config-reloaded", ());
                }) {
                    tracing::warn!("설정 파일 감시 실패: {e:#}");
                }
            }

            capture::hotkey::register_all(app.handle());

            // 트레이 메뉴
            let show = MenuItem::with_id(app, "dashboard", "대시보드", true, None::<&str>)?;
            let settings = MenuItem::with_id(app, "settings", "설정", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &settings, &quit])?;
            let mut tray = TrayIconBuilder::new().menu(&menu).tooltip("PO2NFORCE").on_menu_event(|app, ev| match ev.id().as_ref() {
                "dashboard" | "settings" => {
                    if let Some(w) = app.get_webview_window(ev.id().as_ref()) {
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                }
                "quit" => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|tray, ev| {
                if let tauri::tray::TrayIconEvent::Click { button: tauri::tray::MouseButton::Left, button_state: tauri::tray::MouseButtonState::Up, .. } = ev {
                    if let Some(w) = tray.app_handle().get_webview_window("dashboard") {
                        let _ = w.unminimize();
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                }
            });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            spawn_background(app.handle().clone(), st);
            Ok(())
        })
        .on_window_event(|window, event| {
            // 창 닫기 버튼 → 숨김 (오버레이 앱이라 트레이에 남는다). 종료는 트레이 메뉴 "종료".
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_runtime_config,
            commands::get_config_status,
            commands::get_app_status,
            commands::get_settings,
            commands::save_settings,
            commands::parse_item,
            commands::analyze_item,
            commands::price_check,
            commands::craft_guide,
            commands::llm_explain,
            commands::llm_restart,
            commands::get_economy,
            commands::refresh_economy,
            commands::get_price_history,
            commands::get_history,
            commands::set_stage,
            commands::reload_data,
            commands::run_collector,
            commands::get_last_capture,
            commands::show_manual_capture,
            commands::hide_overlay,
            commands::show_window,
        ])
        .build(tauri::generate_context!())
        .expect("Tauri 앱 생성 실패")
        .run(|app, ev| {
            if let tauri::RunEvent::ExitRequested { .. } = ev {
                if let Some(st) = app.try_state::<Arc<AppState>>() {
                    let llm = st.llm.clone();
                    tauri::async_runtime::block_on(async move { llm.shutdown().await });
                }
            }
        });
}
