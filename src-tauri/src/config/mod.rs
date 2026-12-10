//! 설정 로더 (§17).
//!
//! 우선순위 (높은 것이 이김)
//!   1. 환경변수 `PO2N__<섹션>__<키>` (빈 값 무시)
//!   2. 사용자 설정 `settings.json` 의 `configOverrides`
//!   3. 시즌 설정 파일 `config/seasons/<PO2N_SEASON>.toml` (바뀌면 자동으로 다시 읽음)
//!   4. 코드 기본값 (`defaults.rs`)

pub mod constants;
pub mod defaults;
pub mod env;
pub mod season;
pub mod validate;

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::Value;

pub use season::RuntimeConfig;
pub use validate::ConfigStatus;

use constants::*;

/// 앱이 쓰는 폴더들
#[derive(Debug, Clone)]
pub struct AppPaths {
    /// config/, data/, rules/, meta/, craft/, tools/ 가 있는 폴더 (개발: 저장소 루트, 배포: 리소스 폴더)
    pub resource_root: PathBuf,
    pub config_dir: PathBuf,
    /// `%APPDATA%/po2nforce`
    pub app_data: PathBuf,
}

impl AppPaths {
    /// 리소스 경로 (시즌 설정의 상대 경로를 리소스 루트 기준으로 푼다)
    pub fn resource(&self, rel: &str) -> PathBuf {
        let p = Path::new(rel);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.resource_root.join(p)
        }
    }

    /// 사용자 데이터 경로 (`%APPDATA%/po2nforce/<rel>`)
    pub fn data(&self, rel: &str) -> PathBuf {
        self.app_data.join(rel)
    }

    /// 사용자 데이터 쪽에 같은 파일이 있으면 그것을, 없으면 리소스 쪽 파일을 쓴다.
    /// (예: 빌드 수집기가 만든 meta/bases.<season>.json 이 번들 파일보다 우선)
    pub fn prefer_data(&self, rel: &str) -> PathBuf {
        let d = self.data(rel);
        if d.exists() {
            d
        } else {
            self.resource(rel)
        }
    }

    pub fn resolve(tauri_resource_dir: Option<PathBuf>) -> AppPaths {
        let resource_root = resolve_resource_root(tauri_resource_dir);
        let config_dir = std::env::var(ENV_CONFIG_DIR)
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(|s| {
                let p = PathBuf::from(s);
                if p.is_absolute() {
                    p
                } else {
                    // 상대 경로는 리소스 루트 기준 (.env.example 의 ./config)
                    resource_root.join(p)
                }
            })
            .unwrap_or_else(|| resource_root.join("config"));
        AppPaths { resource_root, config_dir, app_data: resolve_app_data() }
    }
}

fn has_seasons(dir: &Path) -> bool {
    dir.join("config").join("seasons").is_dir()
}

/// 리소스 루트를 찾는다: PO2N_RESOURCE_DIR → tauri 리소스 폴더 → cwd/exe 에서 위로 올라가며 config/seasons 가 있는 폴더
pub fn resolve_resource_root(tauri_resource_dir: Option<PathBuf>) -> PathBuf {
    if let Ok(p) = std::env::var(ENV_RESOURCE_DIR) {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    let mut candidates: Vec<PathBuf> = vec![];
    if let Ok(cwd) = std::env::current_dir() {
        candidates.extend(cwd.ancestors().take(4).map(|p| p.to_path_buf()));
    }
    if let Some(r) = tauri_resource_dir {
        candidates.push(r);
    }
    if let Ok(exe) = std::env::current_exe() {
        candidates.extend(exe.ancestors().skip(1).take(5).map(|p| p.to_path_buf()));
    }
    // 개발 중 cargo test: CARGO_MANIFEST_DIR(src-tauri) 의 상위
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."));
    candidates
        .into_iter()
        .find(|c| has_seasons(c))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

pub fn resolve_app_data() -> PathBuf {
    if let Ok(p) = std::env::var(ENV_DATA_DIR) {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .or_else(|_| std::env::var("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join(APP_ID)
}

pub fn season_id_from_env() -> String {
    std::env::var(ENV_SEASON).ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| DEFAULT_SEASON.to_string())
}

pub fn season_file(config_dir: &Path, season: &str) -> PathBuf {
    config_dir.join("seasons").join(format!("{season}.toml"))
}

/// 읽어 들인 설정과 상태
#[derive(Debug, Clone)]
pub struct LoadedConfig {
    pub cfg: RuntimeConfig,
    pub merged: Value,
    pub status: ConfigStatus,
    pub season_file: PathBuf,
}

/// 객체끼리는 키 단위로 합치고, 나머지(배열/스칼라)는 통째로 바꾼다.
pub fn deep_merge(base: &mut Value, over: &Value) {
    match (base, over) {
        (Value::Object(b), Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(k) {
                    Some(bv) => deep_merge(bv, v),
                    None => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (b, o) => *b = o.clone(),
    }
}

fn list_leaf_keys(v: &Value, prefix: &str, out: &mut Vec<String>) {
    if let Value::Object(m) = v {
        for (k, c) in m {
            let p = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
            if c.is_object() {
                list_leaf_keys(c, &p, out);
            } else {
                out.push(p);
            }
        }
    }
}

/// 설정을 읽는다. 시즌 파일이 없거나 깨졌으면 코드 기본값으로 동작하고 오류를 상태에 남긴다.
pub fn load_config(
    config_dir: &Path,
    season: &str,
    user_overrides: &Value,
    env_overrides: &[env::EnvOverride],
) -> LoadedConfig {
    let file = season_file(config_dir, season);
    let mut merged = serde_json::to_value(RuntimeConfig::default()).expect("defaults serialize");
    let mut errors = vec![];

    match read_toml_as_json(&file) {
        Ok(v) => deep_merge(&mut merged, &v),
        Err(e) => errors.push(format!("시즌 설정을 읽지 못함 ({}): {e:#}", file.display())),
    }

    let mut user_keys = vec![];
    if user_overrides.is_object() {
        list_leaf_keys(user_overrides, "", &mut user_keys);
        deep_merge(&mut merged, user_overrides);
    }

    let env_keys = env::apply_overrides(&mut merged, env_overrides);

    let cfg: RuntimeConfig = match serde_json::from_value(merged.clone()) {
        Ok(c) => c,
        Err(e) => {
            errors.push(format!("설정 값 형식 오류 → 코드 기본값 사용: {e}"));
            RuntimeConfig::default()
        }
    };

    let mut status = validate::validate(&cfg, &merged);
    status.config_file = file.display().to_string();
    status.loaded_at = chrono::Utc::now().to_rfc3339();
    status.env_overrides = env_keys;
    status.user_overrides = user_keys;
    status.errors.splice(0..0, errors);
    LoadedConfig { cfg, merged, status, season_file: file }
}

fn read_toml_as_json(path: &Path) -> Result<Value> {
    let text = std::fs::read_to_string(path).with_context(|| format!("{} 없음", path.display()))?;
    let t: toml::Value = toml::from_str(&text).context("TOML 파싱 실패")?;
    Ok(serde_json::to_value(t)?)
}

/// 시즌 설정 파일 변경 감지 → 콜백 호출 (짧은 시간 안의 여러 이벤트는 하나로 묶음)
pub fn spawn_watcher<F>(file: PathBuf, on_change: F) -> Result<()>
where
    F: Fn() + Send + 'static,
{
    use notify::{RecursiveMode, Watcher};
    let dir = file.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    let (tx, rx) = mpsc::channel::<notify::Result<notify::Event>>();
    let mut watcher = notify::recommended_watcher(tx)?;
    watcher.watch(&dir, RecursiveMode::NonRecursive)?;
    std::thread::Builder::new().name("config-watcher".into()).spawn(move || {
        let _keep = watcher;
        let fname = file.file_name().map(|s| s.to_os_string());
        while let Ok(ev) = rx.recv() {
            let hit = match &ev {
                Ok(e) => e.paths.iter().any(|p| p.file_name().map(|s| s.to_os_string()) == fname),
                Err(_) => false,
            };
            if !hit {
                continue;
            }
            // 디바운스: 300ms 동안 들어온 이벤트는 버린다
            std::thread::sleep(Duration::from_millis(300));
            while rx.try_recv().is_ok() {}
            tracing::info!("시즌 설정 변경 감지 → 다시 읽기: {}", file.display());
            on_change();
        }
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn repo_config_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("config")
    }

    #[test]
    fn loads_repo_season_file() {
        let lc = load_config(&repo_config_dir(), "poe2-1.0", &json!({}), &[]);
        assert!(lc.status.errors.is_empty(), "{:?}", lc.status.errors);
        assert_eq!(lc.cfg.meta.season_id, "poe2-1.0");
        assert_eq!(lc.cfg.league.display_name, "Conquerors of Wraeclast");
        assert_eq!(lc.cfg.trade.hosts.get("ko").unwrap(), "https://poe.kakaogames.com");
        assert!(lc.cfg.economy.types.is_tbd());
        assert_eq!(lc.cfg.economy.effective_types()[0], "Currency");
        assert!(lc.cfg.economy.effective_types().contains(&"Ritual".to_string()));
        assert_eq!(lc.cfg.llm.model, "gemini-4-hydrogen-low");
        // TBD 7개는 meta.tbd 와 일치해야 함
        let keys: Vec<_> = lc.status.tbd.iter().map(|t| t.key.clone()).collect();
        for k in &lc.cfg.meta.tbd {
            assert!(keys.contains(k), "{k} 가 TBD 로 감지되지 않음: {keys:?}");
        }
        assert!(lc.status.tbd_undeclared.is_empty(), "{:?}", lc.status.tbd_undeclared);
        assert_eq!(lc.status.provisional.len(), 7);
    }

    #[test]
    fn priority_env_over_user_over_toml() {
        let user = json!({"trade": {"limits": {"max_requests_per_check": 2}}, "league": {"trade_id": "UserLeague"}});
        let env = env::collect_overrides(vec![("PO2N__LEAGUE__TRADE_ID".into(), "EnvLeague".into())]);
        let lc = load_config(&repo_config_dir(), "poe2-1.0", &user, &env);
        assert_eq!(lc.cfg.trade.limits.max_requests_per_check, 2);
        assert_eq!(lc.cfg.league.trade_id, "EnvLeague");
        assert!(lc.status.env_overrides.contains(&"league.trade_id".to_string()));
        assert!(lc.status.tbd_declared_but_filled.contains(&"league.trade_id".to_string()));
    }

    #[test]
    fn missing_file_falls_back_to_defaults() {
        let lc = load_config(Path::new("/nonexistent"), "nope", &json!({}), &[]);
        assert!(!lc.status.errors.is_empty());
        assert_eq!(lc.cfg.trade.limits.max_requests_per_check, 3);
    }
}
