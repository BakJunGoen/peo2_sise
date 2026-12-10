//! 정적 게임 데이터 로딩 (data-builder 산출물, §10)

pub mod bases;
pub mod stats;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::Value;

pub use bases::{BaseDb, BaseEntry};
pub use stats::{StatDb, StatEntry, StatMatch};

#[derive(Debug, Default)]
pub struct GameData {
    pub dir: PathBuf,
    pub bases: BaseDb,
    pub stats: StatDb,
    pub manifest: Value,
}

impl GameData {
    pub fn load(dir: &Path) -> Result<GameData> {
        let read = |name: &str| -> Result<String> {
            let p = dir.join(name);
            std::fs::read_to_string(&p).with_context(|| format!("{} 를 읽지 못함 (data-builder 를 먼저 실행: npm run data:build)", p.display()))
        };
        let bases = BaseDb::from_json(&read("bases.json")?).context("bases.json 형식 오류")?;
        let stats = StatDb::from_json(&read("stats.json")?).context("stats.json 형식 오류")?;
        let manifest = read("manifest.json").ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        tracing::info!("게임 데이터 로딩: 베이스 {}개, stat {}개 ({})", bases.len(), stats.len(), dir.display());
        Ok(GameData { dir: dir.to_path_buf(), bases, stats, manifest })
    }

    /// 빈 데이터 (데이터 파일이 없을 때도 앱이 죽지 않게)
    pub fn empty() -> GameData {
        GameData::default()
    }

    pub fn is_loaded(&self) -> bool {
        !self.bases.is_empty() && !self.stats.is_empty()
    }
}

#[cfg(test)]
pub mod test_support {
    use super::*;
    use once_cell::sync::Lazy;
    use std::sync::Arc;

    /// 테스트용: 저장소의 data/poe2-1.0 을 한 번만 읽는다.
    pub static GAMEDATA: Lazy<Arc<GameData>> = Lazy::new(|| {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("data").join("poe2-1.0");
        Arc::new(GameData::load(&dir).expect("data/poe2-1.0 이 필요합니다 (npm run data:build)"))
    });
}
