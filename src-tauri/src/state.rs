//! 앱 전역 상태: 설정, 정적 데이터, 시세 스냅샷, 서비스(거래소/LLM)

use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::analysis::{recommend_stage, MetaDb, ProfileSet, Stage, StageRecommendation};
use crate::config::{self, env, AppPaths, LoadedConfig, RuntimeConfig};
use crate::craft::catalog::Catalog;
use crate::craft::pool::CoeData;
use crate::economy::snapshot::{self, PriceSnapshot};
use crate::gamedata::GameData;
use crate::llm::LlmService;
use crate::parser::types::{Lang, ParsedItem};
use crate::store::{settings, Db, UserSettings};
use crate::trade::league::ResolvedLeague;
use crate::trade::TradeClient;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct CaptureEvent {
    #[ts(type = "number")]
    pub id: u64,
    /// price | analyze | craft | manual
    pub mode: String,
    pub text: String,
    pub advanced: bool,
    pub at: String,
    pub item: Option<ParsedItem>,
    pub error: Option<String>,
    pub elapsed_ms: u32,
}

#[derive(Debug, Clone, Default)]
pub struct LeagueState {
    pub trade: Option<ResolvedLeague>,
    pub ninja: Option<ResolvedLeague>,
    pub trade_list: Vec<String>,
    pub ninja_list: Vec<String>,
}

pub struct AppState {
    pub paths: AppPaths,
    pub season: String,
    pub loaded: RwLock<LoadedConfig>,
    pub settings: RwLock<UserSettings>,
    pub gamedata: RwLock<Arc<GameData>>,
    pub profiles: RwLock<Arc<ProfileSet>>,
    pub meta: RwLock<Arc<MetaDb>>,
    pub catalog: RwLock<Arc<Catalog>>,
    pub coe: RwLock<Option<Arc<CoeData>>>,
    pub snapshot: RwLock<Option<Arc<PriceSnapshot>>>,
    pub db: Option<Db>,
    pub http: reqwest::Client,
    pub trade: TradeClient,
    pub llm: Arc<LlmService>,
    pub league: RwLock<LeagueState>,
    pub last_capture: RwLock<Option<CaptureEvent>>,
    pub capture_seq: Mutex<u64>,
    pub last_manual_refresh: Mutex<Option<Instant>>,
    pub data_errors: RwLock<Vec<String>>,
    pub hotkey_errors: RwLock<Vec<String>>,
    pub economy_error: RwLock<Option<String>>,
    pub collector_log: RwLock<Vec<String>>,
}

impl AppState {
    pub fn init(tauri_resource_dir: Option<PathBuf>) -> AppState {
        env::load_dotenv();
        let paths = AppPaths::resolve(tauri_resource_dir);
        let season = config::season_id_from_env();
        std::fs::create_dir_all(&paths.app_data).ok();
        let user = settings::load(&paths.app_data);
        let loaded = config::load_config(&paths.config_dir, &season, &user.config_overrides, &env::collect_process_overrides());
        let cfg = loaded.cfg.clone();
        let db = match Db::open(&paths.data(crate::config::constants::DB_FILE)) {
            Ok(d) => Some(d),
            Err(e) => {
                tracing::error!("SQLite 캐시 열기 실패 (캐시 없이 동작): {e:#}");
                None
            }
        };
        let http = crate::net::client(&cfg.http);
        let trade = TradeClient::new(http.clone(), &cfg.trade.limits.fallback_rate_limit);
        let llm = LlmService::new(cfg.llm.clone(), &paths.app_data);
        let st = AppState {
            paths,
            season,
            loaded: RwLock::new(loaded),
            settings: RwLock::new(user),
            gamedata: RwLock::new(Arc::new(GameData::empty())),
            profiles: RwLock::new(Arc::new(ProfileSet::default())),
            meta: RwLock::new(Arc::new(MetaDb::default())),
            catalog: RwLock::new(Arc::new(Catalog::default())),
            coe: RwLock::new(None),
            snapshot: RwLock::new(None),
            db,
            http,
            trade,
            llm,
            league: RwLock::new(LeagueState::default()),
            last_capture: RwLock::new(None),
            capture_seq: Mutex::new(0),
            last_manual_refresh: Mutex::new(None),
            data_errors: RwLock::new(vec![]),
            hotkey_errors: RwLock::new(vec![]),
            economy_error: RwLock::new(None),
            collector_log: RwLock::new(vec![]),
        };
        st.reload_data();
        st
    }

    pub fn cfg(&self) -> RuntimeConfig {
        self.loaded.read().unwrap().cfg.clone()
    }

    /// 시즌 설정 다시 읽기 (파일 변경/설정 저장 시)
    pub fn reload_config(&self) {
        let user = self.settings.read().unwrap().config_overrides.clone();
        let lc = config::load_config(&self.paths.config_dir, &self.season, &user, &env::collect_process_overrides());
        self.llm.update_config(lc.cfg.llm.clone());
        *self.loaded.write().unwrap() = lc;
    }

    /// 정적 데이터(사전, 프로필, 메타, 카탈로그, Craft of Exile) 다시 읽기
    pub fn reload_data(&self) {
        let cfg = self.cfg();
        let mut errs = vec![];
        match GameData::load(&self.paths.resource(&cfg.gamedata.data_dir)) {
            Ok(g) => *self.gamedata.write().unwrap() = Arc::new(g),
            Err(e) => errs.push(format!("게임 데이터: {e:#}")),
        }
        let profiles = ProfileSet::load(&self.paths.resource(&cfg.analysis.profiles_dir));
        errs.extend(profiles.errors.iter().map(|e| format!("프로필: {e}")));
        *self.profiles.write().unwrap() = Arc::new(profiles);
        let meta = MetaDb::load(&self.paths.prefer_data(&cfg.analysis.meta_bases_file), &self.paths.resource(&cfg.analysis.meta_bases_override_file));
        // 메타 파일이 아직 없는 것은 정상 (수집 전)
        errs.extend(meta.errors.iter().filter(|e| !e.contains("없음")).map(|e| format!("메타 베이스: {e}")));
        *self.meta.write().unwrap() = Arc::new(meta);
        match Catalog::load(&self.paths.resource(&cfg.craft.methods_file)) {
            Ok(c) => {
                errs.extend(c.validate().into_iter().map(|e| format!("강화 카탈로그: {e}")));
                *self.catalog.write().unwrap() = Arc::new(c);
            }
            Err(e) => errs.push(format!("강화 카탈로그: {e:#}")),
        }
        // Craft of Exile: 앱 수집 캐시 → 번들 순
        let coe_user = self.paths.data(&cfg.craftofexile.cache_dir);
        let coe_bundled = self.paths.resource(&cfg.gamedata.data_dir).join("coe");
        let coe = CoeData::load_dir(&coe_user).or_else(|_| CoeData::load_dir(&coe_bundled));
        match coe {
            Ok(c) => *self.coe.write().unwrap() = Some(Arc::new(c)),
            Err(e) => errs.push(format!("Craft of Exile 데이터: {e:#} → 강화 가이드 꺼짐")),
        }
        for e in &errs {
            tracing::warn!("{e}");
        }
        *self.data_errors.write().unwrap() = errs;
    }

    pub fn save_settings(&self, s: UserSettings) -> anyhow::Result<()> {
        settings::save(&self.paths.app_data, &s)?;
        *self.settings.write().unwrap() = s;
        self.reload_config();
        Ok(())
    }

    pub fn trade_league(&self) -> String {
        let ov = self.settings.read().unwrap().league_override.clone();
        if !ov.trim().is_empty() {
            return ov;
        }
        self.league.read().unwrap().trade.as_ref().map(|l| l.id.clone()).unwrap_or_else(|| {
            let c = self.cfg();
            if crate::config::season::is_tbd(&c.league.trade_id) {
                c.league.fallback_id
            } else {
                c.league.trade_id
            }
        })
    }

    pub fn ninja_league(&self) -> String {
        let ov = self.settings.read().unwrap().league_override.clone();
        if !ov.trim().is_empty() {
            return ov;
        }
        self.league.read().unwrap().ninja.as_ref().map(|l| l.id.clone()).unwrap_or_else(|| self.trade_league())
    }

    pub fn trade_host(&self, lang: Lang) -> String {
        let c = self.cfg();
        c.trade.hosts.get(lang.code()).or_else(|| c.trade.hosts.get("default")).cloned().unwrap_or_else(|| "https://www.pathofexile.com".into())
    }

    pub fn stage_recommendation(&self) -> StageRecommendation {
        let c = self.cfg();
        recommend_stage(&c.stage, &c.league.start_at, chrono::Utc::now())
    }

    /// 사용자가 고른 단계 → 없으면 자동 추천
    pub fn current_stage(&self) -> Stage {
        let league = self.trade_league();
        self.settings.read().unwrap().stage_by_league.get(&league).and_then(|s| Stage::parse(s)).unwrap_or_else(|| self.stage_recommendation().stage)
    }

    pub fn snapshot(&self) -> Option<Arc<PriceSnapshot>> {
        self.snapshot.read().unwrap().clone()
    }

    pub fn load_snapshot_from_disk(&self) {
        let league = self.ninja_league();
        if let Some(s) = snapshot::load_latest(&self.paths.app_data, &league) {
            *self.snapshot.write().unwrap() = Some(Arc::new(s));
        }
    }

    pub fn next_capture_id(&self) -> u64 {
        let mut n = self.capture_seq.lock().unwrap();
        *n += 1;
        *n
    }

    pub fn log_collector(&self, msg: impl Into<String>) {
        let m = format!("{} {}", chrono::Local::now().format("%m-%d %H:%M"), msg.into());
        tracing::info!("{m}");
        let mut l = self.collector_log.write().unwrap();
        l.push(m);
        let n = l.len();
        if n > 50 {
            l.drain(0..n - 50);
        }
    }
}
