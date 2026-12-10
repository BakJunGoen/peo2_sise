//! 거의 바뀌지 않는 앱 내부 상수 (docs/PLANNING.md §17.1).
//! 시즌/패치마다 바뀔 수 있는 값은 여기 두지 않는다 → config/seasons/*.toml

/// 앱 식별자 (폴더 이름 등에 사용)
pub const APP_ID: &str = "po2nforce";
pub const APP_NAME: &str = "PO2NFORCE";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// `%APPDATA%/po2nforce/` 아래 파일/폴더 이름
pub const SETTINGS_FILE: &str = "settings.json";
pub const DB_FILE: &str = "cache.sqlite";
pub const PRICES_DIR: &str = "prices";
pub const LOG_DIR: &str = "logs";

/// JSON 스키마 버전
pub const PRICES_SCHEMA: u32 = 1;
pub const SETTINGS_SCHEMA: u32 = 1;
pub const META_BASES_SCHEMA: u32 = 1;

/// 환경변수 이름
pub const ENV_SEASON: &str = "PO2N_SEASON";
pub const ENV_CONFIG_DIR: &str = "PO2N_CONFIG_DIR";
pub const ENV_DATA_DIR: &str = "PO2N_DATA_DIR";
pub const ENV_RESOURCE_DIR: &str = "PO2N_RESOURCE_DIR";
pub const ENV_LOG: &str = "PO2N_LOG";
pub const ENV_OFFLINE: &str = "PO2N_OFFLINE";
pub const ENV_OVERRIDE_PREFIX: &str = "PO2N__";

pub const DEFAULT_SEASON: &str = "poe2-1.0";

/// 기본 단축키 (사용자 설정에서 바꿀 수 있음, §4.0)
pub const DEFAULT_HOTKEY_PRICE: &str = "Ctrl+D";
pub const DEFAULT_HOTKEY_ANALYZE: &str = "Alt+D";
pub const DEFAULT_HOTKEY_CRAFT: &str = "Ctrl+Alt+D";
pub const DEFAULT_HOTKEY_DASHBOARD: &str = "Ctrl+Shift+Space";

/// "미확정 값" 표기
pub const TBD: &str = "TBD";

/// 최근 분석 기록 보관 개수 (§11.2)
pub const HISTORY_LIMIT: usize = 200;

/// PoE2 창 판별 (프로세스 이름 / 창 제목)
pub const POE2_PROCESS_NAMES: &[&str] = &[
    "PathOfExile.exe",
    "PathOfExile_x64.exe",
    "PathOfExileSteam.exe",
    "PathOfExile_x64Steam.exe",
    "PathOfExile_KG.exe",
    "PathOfExile_x64_KG.exe",
    "PathOfExile_x64EGS.exe",
];
pub const POE2_WINDOW_TITLES: &[&str] = &["Path of Exile 2", "Path of Exile"];
