//! 클라이언트 고정 문구 (EE2 `renderer/public/data/{lang}/client_strings.js` 포팅, MIT).
//! 실제 1.0 클라이언트 샘플로 확인이 필요한 항목은 주석으로 표시한다 (§17.5 #7).

pub mod en;
pub mod ko;

use regex::Regex;

use super::types::{Lang, ModKind, Rarity};

pub struct ClientStrings {
    pub lang: Lang,
    pub item_class: &'static str,
    pub rarity: &'static str,
    pub rarity_names: &'static [(&'static str, Rarity)],
    pub item_level: &'static str,
    pub quality: &'static str,
    pub sockets: &'static str,
    pub stack_size: &'static str,
    pub armour: &'static str,
    pub evasion: &'static str,
    pub energy_shield: &'static str,
    pub block_chance: &'static str,
    pub spirit: &'static str,
    pub physical_damage: &'static str,
    pub elemental_damage: &'static str,
    pub lightning_damage: &'static str,
    pub cold_damage: &'static str,
    pub fire_damage: &'static str,
    pub chaos_damage: &'static str,
    pub crit_chance: &'static str,
    pub attack_speed: &'static str,
    pub reload_time: &'static str,
    pub waystone_tier: &'static str,
    pub gem_level: &'static str,
    pub charm_slots: &'static str,
    pub requires: &'static str,
    pub note: &'static str,
    pub grants_skill: &'static str,
    pub corrupted: &'static str,
    pub double_corrupted: &'static str,
    pub mirrored: &'static str,
    pub fractured_item: &'static str,
    pub sanctified: &'static str,
    pub unmodifiable: &'static str,
    pub unidentified: Regex,
    pub prefix_modifier: &'static str,
    pub suffix_modifier: &'static str,
    pub implicit_modifier: &'static str,
    pub enchant_modifier: &'static str,
    pub corrupted_modifier: &'static str,
    pub crafted_modifier: &'static str,
    pub fractured_modifier: &'static str,
    pub desecrated_modifier: &'static str,
    pub unique_modifier: &'static str,
    pub vaal_unique_modifier: &'static str,
    pub veiled_prefix: &'static str,
    pub veiled_suffix: &'static str,
    pub unscalable_value: &'static str,
    pub modifier_line: Regex,
    pub modifier_increased: Regex,
    pub item_superior: Regex,
    pub item_exceptional: Regex,
    /// 요구 능력치 키워드
    pub req_level: &'static [&'static str],
    pub req_str: &'static [&'static str],
    pub req_dex: &'static [&'static str],
    pub req_int: &'static [&'static str],
    /// 줄 끝 표시 "(rune)" 같은 것 → 옵션 종류
    pub line_markers: &'static [(&'static str, Marker)],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marker {
    Kind(ModKind),
    AddedRune,
    /// (augmented), (unmet) 처럼 무시하는 표시
    Ignore,
}

/// 첫 두 줄로 클라이언트 언어를 판별한다.
pub fn detect(text: &str) -> Option<&'static ClientStrings> {
    let head: Vec<&str> = text.lines().take(3).collect();
    [&*en::EN, &*ko::KO]
        .into_iter()
        .find(|cs| head.iter().any(|l| l.starts_with(cs.item_class) || l.starts_with(cs.rarity)))
}

pub fn for_lang(lang: Lang) -> &'static ClientStrings {
    match lang {
        Lang::En => &en::EN,
        Lang::Ko => &ko::KO,
    }
}

impl ClientStrings {
    pub fn rarity_from(&self, s: &str) -> Rarity {
        self.rarity_names.iter().find(|(n, _)| *n == s.trim()).map(|(_, r)| *r).unwrap_or(Rarity::Unknown)
    }

    pub fn marker(&self, word: &str) -> Option<Marker> {
        let w = word.trim();
        self.line_markers
            .iter()
            .chain(en::EN_MARKERS.iter())
            .find(|(m, _)| m.eq_ignore_ascii_case(w))
            .map(|(_, k)| *k)
    }
}
