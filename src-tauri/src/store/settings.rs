//! 사용자 설정 `%APPDATA%/po2nforce/settings.json` (우선순위 2, §17.1)

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::config::constants::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct Hotkeys {
    pub price: String,
    pub analyze: String,
    pub craft: String,
    pub dashboard: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Hotkeys {
            price: DEFAULT_HOTKEY_PRICE.into(),
            analyze: DEFAULT_HOTKEY_ANALYZE.into(),
            craft: DEFAULT_HOTKEY_CRAFT.into(),
            dashboard: DEFAULT_HOTKEY_DASHBOARD.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct OverlaySettings {
    pub opacity: f64,
    pub width: u32,
    pub height: u32,
    /// 커서 기준 오프셋
    pub offset_x: i32,
    pub offset_y: i32,
    /// 창 밖으로 마우스가 나가면 닫기
    pub close_on_blur: bool,
}

impl Default for OverlaySettings {
    fn default() -> Self {
        OverlaySettings { opacity: 0.96, width: 460, height: 560, offset_x: 24, offset_y: 12, close_on_blur: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct UserSettings {
    pub schema: u32,
    pub hotkeys: Hotkeys,
    /// 결과 표시 언어: auto(클라이언트 따라감) | ko | en
    pub display_lang: String,
    /// 리그 직접 선택 (비우면 자동)
    pub league_override: String,
    /// 리그별 단계 선택: league → starter|mid|end (없으면 자동 추천)
    pub stage_by_league: BTreeMap<String, String>,
    pub overlay: OverlaySettings,
    /// 재화 즐겨찾기 (대시보드 상단 고정)
    pub favorites: Vec<String>,
    /// 첫 실행 안내를 봤는가
    pub onboarding_done: bool,
    /// 시즌 설정 키 덮어쓰기 (설정 화면에서 바꾸는 값: 시세 검색 비율, LLM 모델 등)
    #[ts(type = "Record<string, any>")]
    pub config_overrides: Value,
}

impl Default for UserSettings {
    fn default() -> Self {
        UserSettings {
            schema: SETTINGS_SCHEMA,
            hotkeys: Hotkeys::default(),
            display_lang: "auto".into(),
            league_override: String::new(),
            stage_by_league: BTreeMap::new(),
            overlay: OverlaySettings::default(),
            favorites: vec!["divine".into(), "exalted".into(), "chaos".into()],
            onboarding_done: false,
            config_overrides: Value::Object(Default::default()),
        }
    }
}

pub fn settings_path(app_data: &Path) -> PathBuf {
    app_data.join(SETTINGS_FILE)
}

pub fn load(app_data: &Path) -> UserSettings {
    let p = settings_path(app_data);
    match std::fs::read_to_string(&p) {
        Ok(t) => serde_json::from_str(&t).unwrap_or_else(|e| {
            tracing::warn!("settings.json 형식 오류 → 기본값 사용 (원본은 .bak 으로 보관): {e}");
            let _ = std::fs::copy(&p, p.with_extension("json.bak"));
            UserSettings::default()
        }),
        Err(_) => UserSettings::default(),
    }
}

pub fn save(app_data: &Path, s: &UserSettings) -> anyhow::Result<()> {
    std::fs::create_dir_all(app_data)?;
    let p = settings_path(app_data);
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(s)?)?;
    std::fs::rename(&tmp, &p)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = UserSettings::default();
        s.stage_by_league.insert("X".into(), "mid".into());
        save(dir.path(), &s).unwrap();
        assert_eq!(load(dir.path()), s);
    }

    #[test]
    fn partial_file_uses_defaults() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(settings_path(dir.path()), r#"{"displayLang":"ko"}"#).unwrap();
        let s = load(dir.path());
        assert_eq!(s.display_lang, "ko");
        assert_eq!(s.hotkeys.price, "Ctrl+D");
    }
}
