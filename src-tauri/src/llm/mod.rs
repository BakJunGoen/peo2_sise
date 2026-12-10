//! LLM 해설 — Antigravity CLI(`agy acp`) ACP (§7)
//!
//! - LLM 이 없어도 모든 기능이 돈다 (실행 파일 없음/로그인 안 됨/시간 초과 → 룰 엔진 결과만)
//! - 세션 1개를 미리 만들어 두고(예열) 요청마다 새 세션을 쓴다 (대화가 쌓이면 토큰이 늘어나므로)
//! - 프로세스가 죽거나 응답이 없으면 자동 재시작 1회, 그래도 실패하면 LLM 표시만 끈다
//! - 캐시: (아이템 해시 + 단계 + 시세 스냅샷 시각) 24시간, 하루 호출 상한

pub mod acp_client;
pub mod prompt;
pub mod schema;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use ts_rs::TS;

use crate::config::season::LlmCfg;
use crate::store::Db;
use acp_client::AcpClient;
pub use schema::LlmAdvice;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct LlmStatus {
    pub enabled: bool,
    /// disabled | starting | ready | error | not_found
    pub state: String,
    pub command: String,
    pub resolved_path: Option<String>,
    pub model: String,
    pub agent_info: Option<String>,
    pub auth_methods: Vec<String>,
    pub available_models: Vec<String>,
    pub last_error: Option<String>,
    pub login_hint: String,
    pub calls_today: u32,
    pub daily_limit: u32,
    pub last_latency_ms: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct LlmResponse {
    pub ok: bool,
    pub advice: Option<LlmAdvice>,
    pub error: Option<String>,
    pub cached: bool,
    pub model: String,
    pub latency_ms: u32,
}

struct Inner {
    client: Option<Arc<AcpClient>>,
    prewarmed: Option<String>,
    restarts: u32,
}

pub struct LlmService {
    cfg: std::sync::RwLock<LlmCfg>,
    sandbox: PathBuf,
    inner: Mutex<Inner>,
    status: std::sync::RwLock<LlmStatus>,
}

fn today_key() -> String {
    format!("llm_calls:{}", chrono::Local::now().format("%Y-%m-%d"))
}

impl LlmService {
    pub fn new(cfg: LlmCfg, app_data: &std::path::Path) -> Arc<LlmService> {
        let sandbox = app_data.join(&cfg.sandbox_dir);
        let status = LlmStatus {
            enabled: cfg.enabled,
            state: if cfg.enabled { "starting".into() } else { "disabled".into() },
            command: cfg.command.clone(),
            model: cfg.model.clone(),
            login_hint: cfg.login_hint.clone(),
            daily_limit: cfg.daily_call_limit,
            ..Default::default()
        };
        Arc::new(LlmService {
            cfg: std::sync::RwLock::new(cfg),
            sandbox,
            inner: Mutex::new(Inner { client: None, prewarmed: None, restarts: 0 }),
            status: std::sync::RwLock::new(status),
        })
    }

    pub fn status(&self, db: Option<&Db>) -> LlmStatus {
        let mut s = self.status.read().unwrap().clone();
        if let Some(d) = db {
            s.calls_today = d.counter_get(&today_key()) as u32;
        }
        s
    }

    fn set_status<F: FnOnce(&mut LlmStatus)>(&self, f: F) {
        f(&mut self.status.write().unwrap());
    }

    pub fn update_config(&self, cfg: LlmCfg) {
        self.set_status(|s| {
            s.enabled = cfg.enabled;
            s.model = cfg.model.clone();
            s.command = cfg.command.clone();
            s.daily_limit = cfg.daily_call_limit;
            if !cfg.enabled {
                s.state = "disabled".into();
            }
        });
        *self.cfg.write().unwrap() = cfg;
    }

    fn cfg(&self) -> LlmCfg {
        self.cfg.read().unwrap().clone()
    }

    fn timeout(&self) -> Duration {
        Duration::from_millis(self.cfg().timeout_ms.max(2000))
    }

    /// 프로세스 시작 + initialize + 세션 예열
    pub async fn start(&self) -> anyhow::Result<()> {
        let cfg = self.cfg();
        if !cfg.enabled {
            self.set_status(|s| s.state = "disabled".into());
            return Ok(());
        }
        let resolved = acp_client::resolve_command(&cfg.command);
        self.set_status(|s| {
            s.state = "starting".into();
            s.resolved_path = resolved.as_ref().map(|p| p.display().to_string());
        });
        if resolved.is_none() {
            let msg = format!("'{}' 를 찾지 못함 — Antigravity CLI 설치/경로 확인 (LLM 없이 동작)", cfg.command);
            self.set_status(|s| {
                s.state = "not_found".into();
                s.last_error = Some(msg.clone());
            });
            anyhow::bail!(msg);
        }
        let mut inner = self.inner.lock().await;
        if let Some(c) = inner.client.take() {
            c.kill().await;
        }
        let client = match AcpClient::spawn(&cfg.command, &cfg.args, &self.sandbox).await {
            Ok(c) => c,
            Err(e) => {
                self.set_status(|s| {
                    s.state = "error".into();
                    s.last_error = Some(format!("{e:#}"));
                });
                return Err(e);
            }
        };
        let init = match client.initialize(Duration::from_secs(15)).await {
            Ok(v) => v,
            Err(e) => {
                let tail = client.stderr_tail.lock().unwrap().join("\n");
                client.kill().await;
                let msg = format!("initialize 실패: {e:#}{}", if tail.is_empty() { String::new() } else { format!("\n{tail}") });
                self.set_status(|s| {
                    s.state = "error".into();
                    s.last_error = Some(msg.clone());
                });
                anyhow::bail!(msg);
            }
        };
        let auth: Vec<String> = init["authMethods"].as_array().map(|a| a.iter().filter_map(|m| m["id"].as_str().map(String::from)).collect()).unwrap_or_default();
        let agent = init["agentInfo"].as_object().map(|o| format!("{} {}", o.get("name").and_then(|v| v.as_str()).unwrap_or(""), o.get("version").and_then(|v| v.as_str()).unwrap_or("")));
        self.set_status(|s| {
            s.auth_methods = auth;
            s.agent_info = agent;
        });
        inner.client = Some(client.clone());
        match self.make_session(&client).await {
            Ok((sid, models)) => {
                inner.prewarmed = Some(sid);
                self.set_status(|s| {
                    s.state = "ready".into();
                    s.available_models = models;
                    s.last_error = None;
                });
                Ok(())
            }
            Err(e) => {
                let msg = format!("세션 생성 실패 (로그인 필요할 수 있음: {}): {e:#}", cfg.login_hint);
                self.set_status(|s| {
                    s.state = "error".into();
                    s.last_error = Some(msg.clone());
                });
                anyhow::bail!(msg)
            }
        }
    }

    async fn make_session(&self, client: &AcpClient) -> anyhow::Result<(String, Vec<String>)> {
        let cfg = self.cfg();
        let (sid, r) = client.new_session(&self.sandbox, &prompt::system_append(), self.timeout().max(Duration::from_secs(15))).await?;
        let models: Vec<String> = r["models"]["availableModels"]
            .as_array()
            .map(|a| a.iter().filter_map(|m| m["modelId"].as_str().or(m["id"].as_str()).map(String::from)).collect())
            .unwrap_or_default();
        let current = r["models"]["currentModelId"].as_str().unwrap_or("");
        if current != cfg.model {
            client.set_model(&sid, &cfg.model, Duration::from_secs(10)).await?;
        }
        Ok((sid, models))
    }

    async fn take_session(&self) -> anyhow::Result<(Arc<AcpClient>, String)> {
        let mut inner = self.inner.lock().await;
        let alive = inner.client.as_ref().map(|c| c.is_alive()).unwrap_or(false);
        if !alive {
            if inner.restarts >= 1 && inner.client.is_some() {
                anyhow::bail!("ACP 프로세스 재시작 실패 → LLM 표시 끔");
            }
            inner.restarts += 1;
            drop(inner);
            self.start().await?;
            inner = self.inner.lock().await;
        }
        let client = inner.client.clone().ok_or_else(|| anyhow::anyhow!("ACP 연결 없음"))?;
        let sid = match inner.prewarmed.take() {
            Some(s) => s,
            None => self.make_session(&client).await?.0,
        };
        Ok((client, sid))
    }

    fn prewarm_in_background(self: &Arc<Self>) {
        let me = self.clone();
        tokio::spawn(async move {
            let client = me.inner.lock().await.client.clone();
            if let Some(c) = client {
                if let Ok((sid, _)) = me.make_session(&c).await {
                    let mut inner = me.inner.lock().await;
                    if inner.prewarmed.is_none() {
                        inner.prewarmed = Some(sid);
                    } else {
                        c.close_session(&sid).await;
                    }
                }
            }
        });
    }

    /// 해설 요청. cache_key 가 같으면 캐시 사용.
    pub async fn explain(self: &Arc<Self>, db: Option<&Db>, cache_key: &str, prompt_text: &str) -> LlmResponse {
        let cfg = self.cfg();
        let t0 = Instant::now();
        let fail = |e: String| LlmResponse { ok: false, advice: None, error: Some(e), cached: false, model: cfg.model.clone(), latency_ms: t0.elapsed().as_millis() as u32 };
        if !cfg.enabled {
            return fail("LLM 사용 꺼짐".into());
        }
        let key = format!("llm:{}:{cache_key}", cfg.model);
        if let Some(a) = db.and_then(|d| d.cache_get(&key)).and_then(|t| serde_json::from_str::<LlmAdvice>(&t).ok()) {
            return LlmResponse { ok: true, advice: Some(a), error: None, cached: true, model: cfg.model.clone(), latency_ms: 0 };
        }
        if let Some(d) = db {
            if d.counter_get(&today_key()) >= cfg.daily_call_limit as i64 {
                return fail(format!("오늘 호출 상한({}) 도달", cfg.daily_call_limit));
            }
        }
        let (client, sid) = match self.take_session().await {
            Ok(x) => x,
            Err(e) => return fail(format!("{e:#}")),
        };
        if let Some(d) = db {
            d.counter_incr(&today_key());
        }
        let timeout = self.timeout();
        let mut result = client.prompt(&sid, prompt_text, timeout).await.map_err(|e| format!("{e:#}")).and_then(|t| schema::parse_advice(&t));
        let mut retries = 0;
        while let Err(e) = &result {
            if retries >= cfg.json_retry || e.contains("시간 초과") || e.contains("종료") {
                break;
            }
            retries += 1;
            let e2 = e.clone();
            result = client.prompt(&sid, &prompt::retry_prompt(&e2), timeout).await.map_err(|e| format!("{e:#}")).and_then(|t| schema::parse_advice(&t));
        }
        // 사용한 세션은 닫고 다음 세션 예열
        {
            let c = client.clone();
            let s = sid.clone();
            tokio::spawn(async move { c.close_session(&s).await });
        }
        self.prewarm_in_background();
        let latency = t0.elapsed().as_millis() as u32;
        self.set_status(|s| s.last_latency_ms = Some(latency));
        match result {
            Ok(a) => {
                if let Some(d) = db {
                    d.cache_put(&key, &serde_json::to_string(&a).unwrap_or_default(), cfg.cache_ttl_hours * 3600);
                }
                self.set_status(|s| {
                    s.state = "ready".into();
                    s.last_error = None;
                });
                LlmResponse { ok: true, advice: Some(a), error: None, cached: false, model: cfg.model.clone(), latency_ms: latency }
            }
            Err(e) => {
                if !client.is_alive() {
                    self.set_status(|s| {
                        s.state = "error".into();
                        s.last_error = Some(e.clone());
                    });
                }
                LlmResponse { ok: false, advice: None, error: Some(e), cached: false, model: cfg.model.clone(), latency_ms: latency }
            }
        }
    }

    pub async fn shutdown(&self) {
        let mut inner = self.inner.lock().await;
        if let Some(c) = inner.client.take() {
            c.kill().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mock_cfg() -> Option<LlmCfg> {
        let node = acp_client::resolve_command("node")?;
        let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mock-acp.mjs");
        Some(LlmCfg {
            command: node.display().to_string(),
            args: vec![script.display().to_string()],
            model: "gemini-4-hydrogen-low".into(),
            timeout_ms: 8000,
            ..LlmCfg::default()
        })
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn talks_to_mock_acp_server() {
        let Some(cfg) = mock_cfg() else {
            eprintln!("node 없음 → 건너뜀");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open_in_memory().unwrap();
        let svc = LlmService::new(cfg, dir.path());
        svc.start().await.expect("mock start");
        let st = svc.status(Some(&db));
        assert_eq!(st.state, "ready", "{:?}", st.last_error);
        assert!(st.auth_methods.contains(&"oauth-personal".to_string()));
        let r = svc.explain(Some(&db), "item1", "테스트 아이템").await;
        assert!(r.ok, "{:?}", r.error);
        assert_eq!(r.advice.as_ref().unwrap().recommendation, "craft");
        assert!(!r.cached);
        // 캐시
        let r2 = svc.explain(Some(&db), "item1", "테스트 아이템").await;
        assert!(r2.cached);
        // 형식이 깨진 응답 → 1회 재요청 후 성공
        let r3 = svc.explain(Some(&db), "item2", "BROKEN_JSON_ONCE").await;
        assert!(r3.ok, "{:?}", r3.error);
        assert_eq!(svc.status(Some(&db)).calls_today, 2);
        svc.shutdown().await;
    }

    #[tokio::test]
    async fn missing_binary_is_graceful() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = LlmCfg { command: "definitely-not-a-real-binary-xyz".into(), ..LlmCfg::default() };
        let svc = LlmService::new(cfg, dir.path());
        assert!(svc.start().await.is_err());
        assert_eq!(svc.status(None).state, "not_found");
        let r = svc.explain(None, "k", "p").await;
        assert!(!r.ok);
    }
}
