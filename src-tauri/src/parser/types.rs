//! 파서 결과 타입 (docs/PLANNING.md §9). TS 타입은 ts-rs 로 `src/bindings/` 에 자동 생성된다.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "../../src/bindings/")]
pub enum Lang {
    En,
    Ko,
}

impl Lang {
    pub fn code(&self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ko => "ko",
        }
    }
    pub fn from_code(s: &str) -> Option<Lang> {
        match s {
            "en" => Some(Lang::En),
            "ko" => Some(Lang::Ko),
            _ => None,
        }
    }
    pub fn all() -> [Lang; 2] {
        [Lang::En, Lang::Ko]
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "../../src/bindings/")]
pub enum Rarity {
    Normal,
    Magic,
    Rare,
    Unique,
    Currency,
    Gem,
    DivinationCard,
    Quest,
    Unknown,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, TS)]
#[ts(export, export_to = "../../src/bindings/")]
pub enum ModKind {
    Implicit,
    Explicit,
    Enchant,
    Rune,
    Desecrated,
    Fractured,
    Crafted,
    Unique,
    /// 아직 드러나지 않은 훼손(Desecrated) 옵션 — "Desecrated Prefix/Suffix"
    Veiled,
}

impl ModKind {
    /// trade2 stat ID 접두어 (explicit.stat_xxx 등)
    pub fn trade_key(&self) -> &'static str {
        match self {
            ModKind::Implicit => "implicit",
            ModKind::Explicit | ModKind::Unique | ModKind::Veiled => "explicit",
            ModKind::Enchant => "enchant",
            ModKind::Rune => "rune",
            ModKind::Desecrated => "desecrated",
            ModKind::Fractured => "fractured",
            ModKind::Crafted => "crafted",
        }
    }
    /// 접두/접미 칸을 차지하는 옵션인가
    pub fn takes_affix_slot(&self) -> bool {
        matches!(self, ModKind::Explicit | ModKind::Desecrated | ModKind::Fractured | ModKind::Crafted | ModKind::Veiled)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "../../src/bindings/")]
pub enum Affix {
    Prefix,
    Suffix,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct Requirements {
    pub level: Option<u32>,
    pub str: Option<u32>,
    pub dex: Option<u32>,
    pub int: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct ItemProps {
    pub armour: Option<f64>,
    pub evasion: Option<f64>,
    pub energy_shield: Option<f64>,
    pub block: Option<f64>,
    pub spirit: Option<f64>,
    /// 물리 피해 평균 ((최소+최대)/2)
    pub physical_damage: Option<f64>,
    /// 원소 피해 평균 합
    pub elemental_damage: Option<f64>,
    pub chaos_damage: Option<f64>,
    pub crit_chance: Option<f64>,
    pub attacks_per_second: Option<f64>,
    pub reload_time: Option<f64>,
    pub physical_dps: Option<f64>,
    pub elemental_dps: Option<f64>,
    pub total_dps: Option<f64>,
    pub waystone_tier: Option<u32>,
    pub gem_level: Option<u32>,
    pub stack_size: Option<u32>,
    pub stack_max: Option<u32>,
    pub charm_slots: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct ItemFlags {
    pub corrupted: bool,
    pub fractured: bool,
    pub desecrated: bool,
    pub mirrored: bool,
    pub unidentified: bool,
    pub sanctified: bool,
    pub unmodifiable: bool,
    /// Ctrl+Alt+C 고급 설명(접두/접미·티어)이 들어 있는가
    pub has_advanced: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct StatValue {
    /// 범위 표기를 뺀 옵션 문장 (예: "+87 to maximum Life")
    pub text: String,
    /// 숫자를 #으로 바꾼 문장 (사전 매칭 키)
    pub template: String,
    /// EE2 내부 stat ID (예: base_maximum_life)
    pub stat_id: Option<String>,
    /// trade2 stat ID (예: explicit.stat_3299347043)
    pub trade_id: Option<String>,
    /// 영어 기준 문장 (예: "# to maximum Life")
    pub ref_text: Option<String>,
    pub values: Vec<f64>,
    /// 고급 설명의 수치 범위 (값마다)
    pub ranges: Vec<Option<(f64, f64)>>,
    /// "reduced" 처럼 부호가 뒤집힌 매처로 맞았는가
    pub negate: bool,
    /// 대표 값 (값이 2개면 평균, negate 면 음수)
    pub value: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct ModLine {
    pub kind: ModKind,
    pub generation: Option<Affix>,
    pub mod_name: Option<String>,
    pub tier: Option<u32>,
    pub tags: Vec<String>,
    pub stats: Vec<StatValue>,
    /// 사전에서 못 찾은 줄이 섞여 있는가
    pub unmatched: bool,
}

impl ModLine {
    pub fn first_trade_id(&self) -> Option<&str> {
        self.stats.iter().find_map(|s| s.trade_id.as_deref())
    }
    pub fn text(&self) -> String {
        self.stats.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" / ")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct ParsedItem {
    pub lang: Lang,
    /// 클립보드 원문 그대로의 아이템 종류 (예: "Boots", "장화")
    pub item_class: String,
    /// 정규화된 분류 (EE2 craftable.category, 예: "Boots")
    pub category: Option<String>,
    pub rarity: Rarity,
    pub name: Option<String>,
    /// 클립보드에 보인 베이스 이름
    pub base_type: String,
    /// 영어 기준 베이스 이름 (사전 refName)
    pub base_ref: Option<String>,
    pub base_tags: Vec<String>,
    /// trade2 type 필터에 넣을 이름 (클라이언트 언어 기준)
    pub trade_type: Option<String>,
    pub item_level: Option<u32>,
    pub quality: Option<u32>,
    pub requirements: Requirements,
    pub properties: ItemProps,
    pub sockets: Option<u32>,
    pub augments: Vec<String>,
    pub granted_skills: Vec<String>,
    pub mods: Vec<ModLine>,
    pub flags: ItemFlags,
    pub max_prefixes: u8,
    pub max_suffixes: u8,
    pub prefix_count: u8,
    pub suffix_count: u8,
    /// 고급 설명이 있을 때만 정확. 없으면 None
    pub open_prefixes: Option<u8>,
    pub open_suffixes: Option<u8>,
    /// 접두/접미 구분 없이 남은 칸 (고급 설명이 없을 때 추정)
    pub open_affixes: u8,
    pub note: Option<String>,
    pub unknown_lines: Vec<String>,
    pub raw_text: String,
    /// 같은 아이템 판별용 해시 (원문 정규화 후 sha256 앞 16자)
    pub hash: String,
}

impl ParsedItem {
    pub fn explicit_mods(&self) -> impl Iterator<Item = &ModLine> {
        self.mods.iter().filter(|m| m.kind.takes_affix_slot())
    }
    pub fn is_stackable(&self) -> bool {
        matches!(self.rarity, Rarity::Currency | Rarity::DivinationCard)
            || self.properties.stack_size.is_some()
            || matches!(
                self.category.as_deref(),
                Some("Currency" | "Omen" | "SoulCore" | "MapFragment" | "Breachstone" | "PinnacleKey" | "UncutSkillGem")
            )
    }
    pub fn is_equipment(&self) -> bool {
        matches!(
            self.category.as_deref(),
            Some(
                "Amulet" | "Belt" | "Body Armour" | "Boots" | "Bow" | "Buckler" | "Crossbow" | "Dagger" | "Flail"
                    | "Focus" | "Gloves" | "Helmet" | "Jewel" | "One Hand Axe" | "One Hand Mace" | "One Hand Sword"
                    | "Quiver" | "Ring" | "Sceptre" | "Shield" | "Spear" | "Staff" | "Talisman" | "Two Hand Axe"
                    | "Two Hand Mace" | "Two Hand Sword" | "Wand" | "Warstaff" | "Claw" | "Charm" | "Flask"
            )
        )
    }
}
