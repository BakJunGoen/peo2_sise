//! ACP(Agent Client Protocol) 클라이언트 — `agy acp` 자식 프로세스와 stdio JSON-RPC 2.0 (한 줄에 메시지 하나) 로 대화한다 (§7.2).
//!
//! - initialize (clientCapabilities: fs 읽기/쓰기 false, terminal false)
//! - session/new { cwd, mcpServers: [] , _meta.antigravity.systemPrompt.append }
//! - session/set_model { sessionId, modelId }
//! - session/prompt { sessionId, prompt: [{type:"text", text}] } → stopReason
//! - session/update 알림의 agent_message_chunk 텍스트를 이어 붙인다
//! - session/request_permission 요청은 항상 거절(cancelled)

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{oneshot, Mutex};

type Pending = Arc<std::sync::Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;

pub struct AcpClient {
    child: Mutex<Child>,
    stdin: Mutex<ChildStdin>,
    next_id: AtomicU64,
    pending: Pending,
    chunks: Arc<std::sync::Mutex<HashMap<String, String>>>,
    alive: Arc<AtomicBool>,
    pub init_result: std::sync::Mutex<Value>,
    pub stderr_tail: Arc<std::sync::Mutex<Vec<String>>>,
}

/// PATH 에서 실행 파일 찾기 (Windows: .exe/.cmd/.bat)
pub fn resolve_command(cmd: &str) -> Option<PathBuf> {
    let p = Path::new(cmd);
    if p.is_absolute() || cmd.contains('/') || cmd.contains('\\') {
        return p.exists().then(|| p.to_path_buf());
    }
    let exts: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat", ""] } else { &[""] };
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for e in exts {
            let c = dir.join(format!("{cmd}{e}"));
            if c.is_file() {
                return Some(c);
            }
        }
    }
    // 흔한 설치 위치 (Windows)
    if cfg!(windows) {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let c = PathBuf::from(local).join(cmd).join("bin").join(format!("{cmd}.exe"));
            if c.is_file() {
                return Some(c);
            }
        }
    }
    None
}

fn build_command(exe: &Path, args: &[String]) -> Command {
    let ext = exe.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let mut c = if cfg!(windows) && (ext == "cmd" || ext == "bat") {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(exe);
        c
    } else {
        Command::new(exe)
    };
    c.args(args);
    #[cfg(windows)]
    {
        // 콘솔 창 숨기기 (CREATE_NO_WINDOW)
        c.creation_flags(0x0800_0000);
    }
    c
}

impl AcpClient {
    pub async fn spawn(command: &str, args: &[String], cwd: &Path) -> Result<Arc<AcpClient>> {
        let exe = resolve_command(command).ok_or_else(|| anyhow!("'{command}' 실행 파일을 찾지 못함 (설정 llm.command 또는 PO2N__LLM__COMMAND 로 경로 지정)"))?;
        std::fs::create_dir_all(cwd).ok();
        let mut child = build_command(&exe, args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .with_context(|| format!("{} 실행 실패", exe.display()))?;
        let stdin = child.stdin.take().context("stdin 없음")?;
        let stdout = child.stdout.take().context("stdout 없음")?;
        let stderr = child.stderr.take();
        let client = Arc::new(AcpClient {
            child: Mutex::new(child),
            stdin: Mutex::new(stdin),
            next_id: AtomicU64::new(1),
            pending: Arc::new(std::sync::Mutex::new(HashMap::new())),
            chunks: Arc::new(std::sync::Mutex::new(HashMap::new())),
            alive: Arc::new(AtomicBool::new(true)),
            init_result: std::sync::Mutex::new(Value::Null),
            stderr_tail: Arc::new(std::sync::Mutex::new(vec![])),
        });
        // stdout 읽기
        {
            let c = client.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }
                    let Ok(msg) = serde_json::from_str::<Value>(line) else {
                        tracing::debug!("ACP 비JSON 출력: {line}");
                        continue;
                    };
                    c.handle_message(msg).await;
                }
                c.alive.store(false, Ordering::SeqCst);
                let mut p = c.pending.lock().unwrap();
                for (_, tx) in p.drain() {
                    let _ = tx.send(Err("ACP 프로세스 종료".into()));
                }
            });
        }
        if let Some(err) = stderr {
            let tail = client.stderr_tail.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(l)) = lines.next_line().await {
                    let mut t = tail.lock().unwrap();
                    t.push(l);
                    let n = t.len();
                    if n > 30 {
                        t.drain(0..n - 30);
                    }
                }
            });
        }
        Ok(client)
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    async fn write(&self, v: &Value) -> Result<()> {
        let mut s = serde_json::to_string(v)?;
        s.push('\n');
        let mut w = self.stdin.lock().await;
        w.write_all(s.as_bytes()).await?;
        w.flush().await?;
        Ok(())
    }

    async fn handle_message(&self, msg: Value) {
        let has_method = msg.get("method").is_some();
        let id = msg.get("id").cloned();
        if !has_method {
            // 응답
            if let Some(n) = id.as_ref().and_then(|v| v.as_u64()) {
                let tx = self.pending.lock().unwrap().remove(&n);
                if let Some(tx) = tx {
                    let r = if let Some(e) = msg.get("error") {
                        Err(e.get("message").and_then(|m| m.as_str()).unwrap_or("ACP 오류").to_string())
                    } else {
                        Ok(msg.get("result").cloned().unwrap_or(Value::Null))
                    };
                    let _ = tx.send(r);
                }
            }
            return;
        }
        let method = msg["method"].as_str().unwrap_or("");
        match (method, id) {
            ("session/update", None) => {
                let p = &msg["params"];
                let sid = p["sessionId"].as_str().unwrap_or("").to_string();
                let upd = &p["update"];
                if upd["sessionUpdate"].as_str() == Some("agent_message_chunk") {
                    let text = upd["content"]["text"].as_str().unwrap_or("");
                    self.chunks.lock().unwrap().entry(sid).or_default().push_str(text);
                }
            }
            ("session/request_permission", Some(id)) => {
                // 권한 요청은 항상 거절
                let _ = self.write(&json!({ "jsonrpc": "2.0", "id": id, "result": { "outcome": { "outcome": "cancelled" } } })).await;
            }
            (_, Some(id)) => {
                // fs/*, terminal/* 등 클라이언트 기능은 제공하지 않음
                let _ = self.write(&json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "not supported by client" } })).await;
            }
            _ => {}
        }
    }

    pub async fn request(&self, method: &str, params: Value, timeout: Duration) -> Result<Value> {
        if !self.is_alive() {
            bail!("ACP 프로세스가 종료됨");
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap().insert(id, tx);
        self.write(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).await?;
        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(Ok(v))) => Ok(v),
            Ok(Ok(Err(e))) => bail!("{method}: {e}"),
            Ok(Err(_)) => bail!("{method}: 응답 채널 닫힘"),
            Err(_) => {
                self.pending.lock().unwrap().remove(&id);
                bail!("{method}: 시간 초과 ({}ms)", timeout.as_millis())
            }
        }
    }

    pub async fn initialize(&self, timeout: Duration) -> Result<Value> {
        let r = self
            .request(
                "initialize",
                json!({
                    "protocolVersion": 1,
                    "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false },
                    "clientInfo": { "name": "po2nforce", "version": crate::config::constants::APP_VERSION }
                }),
                timeout,
            )
            .await?;
        *self.init_result.lock().unwrap() = r.clone();
        Ok(r)
    }

    /// 새 세션 → (sessionId, 응답 전체)
    pub async fn new_session(&self, cwd: &Path, system_append: &str, timeout: Duration) -> Result<(String, Value)> {
        let r = self
            .request(
                "session/new",
                json!({
                    "cwd": cwd.to_string_lossy(),
                    "mcpServers": [],
                    "_meta": { "antigravity": { "systemPrompt": { "append": system_append } } }
                }),
                timeout,
            )
            .await?;
        let sid = r["sessionId"].as_str().context("sessionId 없음")?.to_string();
        Ok((sid, r))
    }

    pub async fn set_model(&self, session: &str, model: &str, timeout: Duration) -> Result<()> {
        self.request("session/set_model", json!({ "sessionId": session, "modelId": model }), timeout).await?;
        Ok(())
    }

    /// 질문 → 모은 응답 텍스트
    pub async fn prompt(&self, session: &str, text: &str, timeout: Duration) -> Result<String> {
        self.chunks.lock().unwrap().insert(session.to_string(), String::new());
        let r = self.request("session/prompt", json!({ "sessionId": session, "prompt": [{ "type": "text", "text": text }] }), timeout).await;
        let out = self.chunks.lock().unwrap().remove(session).unwrap_or_default();
        let r = r?;
        let stop = r["stopReason"].as_str().unwrap_or("");
        if stop != "end_turn" && out.trim().is_empty() {
            bail!("응답 없이 종료 (stopReason={stop})");
        }
        Ok(out)
    }

    pub async fn close_session(&self, session: &str) {
        let _ = self.request("session/close", json!({ "sessionId": session }), Duration::from_secs(3)).await;
    }

    pub async fn kill(&self) {
        self.alive.store(false, Ordering::SeqCst);
        let _ = self.child.lock().await.kill().await;
    }
}
