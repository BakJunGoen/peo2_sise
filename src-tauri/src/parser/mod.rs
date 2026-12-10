//! 클립보드 아이템 텍스트 → `ParsedItem` (EE2 `Parser.ts` 를 단순화해 Rust 로 포팅, MIT)
//!
//! 지원: 영어/한국어, Ctrl+C / Ctrl+Alt+C(고급 설명), 장비·유니크·재화·젬·경로석.
//! 파싱하지 못한 줄은 버리지 않고 `unknown_lines` / `ModLine.unmatched` 로 남긴다 (§13 안정성).

pub mod advanced;
pub mod lang;
pub mod mods;
pub mod sections;
pub mod types;

use once_cell::sync::Lazy;
use regex::Regex;
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::gamedata::GameData;
use lang::{ClientStrings, Marker};
use mods::{clean_line, to_stat_value};
use types::*;

#[derive(Debug, Error, PartialEq)]
pub enum ParseError {
    #[error("빈 텍스트")]
    Empty,
    #[error("PoE2 아이템 텍스트가 아님 (Item Class / Rarity 줄 없음)")]
    NotAnItem,
}

static DAMAGE_PAIR: Lazy<Regex> = Lazy::new(|| Regex::new(r"(\d+(?:\.\d+)?)-(\d+(?:\.\d+)?)").unwrap());
static FIRST_NUM: Lazy<Regex> = Lazy::new(|| Regex::new(r"[+-]?\d+(?:\.\d+)?").unwrap());
static LEVEL_SUFFIX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s*\((?:Level|레벨) \d+\)$").unwrap());
static STACK: Lazy<Regex> = Lazy::new(|| Regex::new(r"([\d,]+)\s*/\s*([\d,]+)").unwrap());

fn num(s: &str) -> Option<f64> {
    let t = s.replace(',', "");
    FIRST_NUM.find(&t).and_then(|m| m.as_str().parse().ok())
}

/// 아이템 종류(영어 원문) → 분류. 베이스 사전에서 못 찾았을 때만 쓴다.
fn category_from_class(class: &str) -> Option<&'static str> {
    Some(match class {
        "Amulets" => "Amulet",
        "Belts" => "Belt",
        "Body Armours" => "Body Armour",
        "Boots" => "Boots",
        "Bows" => "Bow",
        "Bucklers" => "Buckler",
        "Crossbows" => "Crossbow",
        "Daggers" => "Dagger",
        "Flails" => "Flail",
        "Foci" => "Focus",
        "Gloves" => "Gloves",
        "Helmets" => "Helmet",
        "Jewels" => "Jewel",
        "One Hand Axes" => "One Hand Axe",
        "One Hand Maces" => "One Hand Mace",
        "One Hand Swords" => "One Hand Sword",
        "Quivers" => "Quiver",
        "Rings" => "Ring",
        "Sceptres" => "Sceptre",
        "Shields" => "Shield",
        "Spears" => "Spear",
        "Staves" => "Staff",
        "Talismans" => "Talisman",
        "Two Hand Axes" => "Two Hand Axe",
        "Two Hand Maces" => "Two Hand Mace",
        "Two Hand Swords" => "Two Hand Sword",
        "Wands" => "Wand",
        "Quarterstaves" => "Warstaff",
        "Claws" => "Claw",
        "Charms" => "Charm",
        "Life Flasks" | "Mana Flasks" => "Flask",
        "Waystones" => "Map",
        "Tablet" => "Tablet",
        "Stackable Currency" => "Currency",
        "Omen" => "Omen",
        "Socketable" => "SoulCore",
        _ => return None,
    })
}

pub fn parse(gd: &GameData, text: &str) -> Result<ParsedItem, ParseError> {
    if text.trim().is_empty() {
        return Err(ParseError::Empty);
    }
    let cs = lang::detect(text).ok_or(ParseError::NotAnItem)?;
    let sections = sections::split_sections(text);
    let header = sections.first().ok_or(ParseError::NotAnItem)?;

    // ---- 머리 구역: 아이템 종류 / 희귀도 / 이름 / 베이스 ----
    let mut item_class = String::new();
    let mut rarity = Rarity::Unknown;
    let mut name_lines: Vec<String> = vec![];
    let mut saw_rarity = false;
    for l in header {
        if let Some(v) = l.strip_prefix(cs.item_class) {
            item_class = v.trim().to_string();
        } else if let Some(v) = l.strip_prefix(cs.rarity) {
            rarity = cs.rarity_from(v);
            saw_rarity = true;
        } else if saw_rarity {
            name_lines.push(l.clone());
        }
    }
    if !saw_rarity {
        return Err(ParseError::NotAnItem);
    }

    let mut item = ParsedItem {
        lang: cs.lang,
        item_class: item_class.clone(),
        category: None,
        rarity,
        name: None,
        base_type: String::new(),
        base_ref: None,
        base_tags: vec![],
        trade_type: None,
        item_level: None,
        quality: None,
        requirements: Requirements::default(),
        properties: ItemProps::default(),
        sockets: None,
        augments: vec![],
        granted_skills: vec![],
        mods: vec![],
        flags: ItemFlags::default(),
        max_prefixes: 0,
        max_suffixes: 0,
        prefix_count: 0,
        suffix_count: 0,
        open_prefixes: None,
        open_suffixes: None,
        open_affixes: 0,
        note: None,
        unknown_lines: vec![],
        raw_text: text.to_string(),
        hash: String::new(),
    };

    resolve_names(gd, cs, &mut item, &name_lines);

    // ---- 나머지 구역 ----
    let mut seen_mods = false;
    for sec in sections.iter().skip(1) {
        if parse_simple_section(cs, &mut item, sec) {
            continue;
        }
        if advanced::is_mod_info_line(&sec[0]) {
            parse_advanced_section(gd, cs, &mut item, sec);
            seen_mods = true;
            continue;
        }
        if parse_plain_mod_section(gd, cs, &mut item, sec, seen_mods) {
            seen_mods = true;
            continue;
        }
        // 설명문(유니크 문구, 사용법 등)은 무시. 장비인데 모드처럼 보이는 줄은 기록.
    }

    finalize(cs, &mut item);
    Ok(item)
}

fn resolve_names(gd: &GameData, cs: &ClientStrings, item: &mut ParsedItem, name_lines: &[String]) {
    let lang = cs.lang;
    let (name, base_line) = match (item.rarity, name_lines.len()) {
        (Rarity::Rare | Rarity::Unique, n) if n >= 2 => (Some(name_lines[0].clone()), name_lines[1].clone()),
        (_, n) if n >= 1 => (None, name_lines[0].clone()),
        _ => (None, String::new()),
    };
    item.name = name;
    item.base_type = base_line.clone();

    let mut entry = gd.bases.find_base(lang, &base_line);
    if entry.is_none() {
        // "Superior Divine Crown", "Uncut Skill Gem (Level 19)"
        for re in [&cs.item_superior, &cs.item_exceptional] {
            if let Some(c) = re.captures(&base_line) {
                entry = gd.bases.find_base(lang, c.get(1).unwrap().as_str());
                if entry.is_some() {
                    break;
                }
            }
        }
    }
    if entry.is_none() {
        let stripped = LEVEL_SUFFIX.replace(&base_line, "").to_string();
        if stripped != base_line {
            entry = gd.bases.find_base(lang, &stripped);
        }
    }
    if entry.is_none() && item.rarity == Rarity::Magic {
        entry = gd.bases.find_in_text(lang, &base_line);
    }
    if entry.is_none() && item.rarity == Rarity::Unique {
        // 미확인 유니크: 이름 줄 하나가 베이스
        entry = gd.bases.find_base(lang, &base_line);
    }
    if let Some(e) = entry {
        item.base_ref = Some(e.ref_name.clone());
        item.base_tags = e.tags.clone();
        item.category = e.cat.clone();
        item.trade_type = Some(e.name(lang).to_string());
        if item.rarity == Rarity::Magic {
            item.base_type = e.name(lang).to_string();
        }
        if let Some(t) = e.map {
            item.properties.waystone_tier = Some(t);
        }
    }
    if item.rarity == Rarity::Unique {
        if let Some(n) = &item.name {
            if let Some(u) = gd.bases.find_unique(lang, n, item.base_ref.as_deref()) {
                if item.category.is_none() {
                    item.category = u.unique.as_deref().and_then(|b| gd.bases.find_by_ref(b)).and_then(|b| b.cat.clone());
                }
                item.base_tags = u.tags.clone();
            }
        }
    }
    if item.category.is_none() {
        item.category = category_from_class(&item.item_class).map(String::from);
    }
}

/// 한 줄짜리/속성 구역 처리. 처리했으면 true.
fn parse_simple_section(cs: &ClientStrings, item: &mut ParsedItem, sec: &[String]) -> bool {
    let first = sec[0].as_str();
    if let Some(v) = first.strip_prefix(cs.note) {
        item.note = Some(v.trim().to_string());
        return true;
    }
    if let Some(v) = first.strip_prefix(cs.item_level) {
        item.item_level = num(v).map(|x| x as u32);
        return true;
    }
    if let Some(v) = first.strip_prefix(cs.sockets) {
        item.sockets = Some(v.split_whitespace().filter(|t| !t.is_empty()).count() as u32);
        return true;
    }
    if first.starts_with(cs.requires) {
        for l in sec {
            if let Some(v) = l.strip_prefix(cs.requires) {
                parse_requirements(cs, &mut item.requirements, v);
            }
        }
        return true;
    }
    if first.starts_with(cs.grants_skill) {
        for l in sec {
            if let Some(v) = l.strip_prefix(cs.grants_skill) {
                item.granted_skills.push(v.trim().to_string());
            }
        }
        return true;
    }
    // 단독 표시 줄 (여러 개가 한 구역에 있을 수 있음)
    let mut all_flags = true;
    for l in sec {
        let t = l.trim();
        if t == cs.corrupted || t == cs.double_corrupted {
            item.flags.corrupted = true;
        } else if t == cs.mirrored {
            item.flags.mirrored = true;
        } else if t == cs.fractured_item {
            item.flags.fractured = true;
        } else if t == cs.sanctified {
            item.flags.sanctified = true;
        } else if t == cs.unmodifiable {
            item.flags.unmodifiable = true;
        } else if cs.unidentified.is_match(t) {
            item.flags.unidentified = true;
        } else {
            all_flags = false;
        }
    }
    if all_flags {
        return true;
    }
    // 속성 구역: "키: 값" 줄이 하나 이상 알려진 속성이고, 모든 줄이 "키: 값" 형태
    let known = sec.iter().filter(|l| parse_property(cs, item, l, true)).count();
    let first_known = parse_property(cs, item, first, true);
    if known > 0 && (first_known || sec.iter().filter(|l| l.contains(": ")).count() * 2 >= sec.len()) && !advanced::is_mod_info_line(first) {
        for l in sec {
            parse_property(cs, item, l, false);
        }
        return true;
    }
    false
}

/// 속성 한 줄. dry_run 이면 알려진 속성인지만 본다.
fn parse_property(cs: &ClientStrings, item: &mut ParsedItem, line: &str, dry_run: bool) -> bool {
    let checks: [(&str, u8); 17] = [
        (cs.quality, 0),
        (cs.armour, 1),
        (cs.evasion, 2),
        (cs.energy_shield, 3),
        (cs.block_chance, 4),
        (cs.spirit, 5),
        (cs.physical_damage, 6),
        (cs.elemental_damage, 7),
        (cs.lightning_damage, 7),
        (cs.cold_damage, 7),
        (cs.fire_damage, 7),
        (cs.chaos_damage, 8),
        (cs.crit_chance, 9),
        (cs.attack_speed, 10),
        (cs.reload_time, 11),
        (cs.stack_size, 12),
        (cs.waystone_tier, 13),
    ];
    let extra: [(&str, u8); 2] = [(cs.gem_level, 14), (cs.charm_slots, 15)];
    for (prefix, code) in checks.iter().chain(extra.iter()) {
        let Some(v) = line.strip_prefix(prefix) else { continue };
        if dry_run {
            return true;
        }
        if *code == 0 {
            item.quality = num(v).map(|x| x.abs() as u32);
            return true;
        }
        let p = &mut item.properties;
        match code {
            1 => p.armour = num(v),
            2 => p.evasion = num(v),
            3 => p.energy_shield = num(v),
            4 => p.block = num(v),
            5 => p.spirit = num(v),
            6 => p.physical_damage = avg_pairs(v),
            7 => p.elemental_damage = Some(p.elemental_damage.unwrap_or(0.0) + avg_pairs(v).unwrap_or(0.0)),
            8 => p.chaos_damage = avg_pairs(v),
            9 => p.crit_chance = num(v),
            10 => p.attacks_per_second = num(v),
            11 => p.reload_time = num(v),
            12 => {
                if let Some(c) = STACK.captures(v) {
                    p.stack_size = c[1].replace(',', "").parse().ok();
                    p.stack_max = c[2].replace(',', "").parse().ok();
                } else {
                    p.stack_size = num(v).map(|x| x as u32);
                }
            }
            13 => p.waystone_tier = num(v).map(|x| x as u32),
            14 => p.gem_level = num(v).map(|x| x as u32),
            15 => p.charm_slots = num(v).map(|x| x as u32),
            _ => {}
        }
        return true;
    }
    false
}

/// "27-36 (fire), 9-13 (cold)" → 각 쌍의 평균 합
fn avg_pairs(v: &str) -> Option<f64> {
    let t = v.replace(',', "");
    let mut sum = 0.0;
    let mut any = false;
    for c in DAMAGE_PAIR.captures_iter(&t) {
        let a: f64 = c[1].parse().unwrap_or(0.0);
        let b: f64 = c[2].parse().unwrap_or(0.0);
        sum += (a + b) / 2.0;
        any = true;
    }
    any.then_some(sum)
}

/// "Level 75, 67 (augmented) Str, 67 Int" / "레벨 75, 힘 67" — 순서와 상관없이 처리
fn parse_requirements(cs: &ClientStrings, req: &mut Requirements, v: &str) {
    for part in v.split(',') {
        let p = part.trim();
        let Some(n) = num(p).map(|x| x as u32) else { continue };
        let words: Vec<&str> = p.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
        let has = |keys: &[&str]| words.iter().any(|w| keys.contains(w));
        if has(cs.req_level) {
            req.level = Some(n);
        } else if has(cs.req_str) {
            req.str = Some(n);
        } else if has(cs.req_dex) {
            req.dex = Some(n);
        } else if has(cs.req_int) {
            req.int = Some(n);
        }
    }
}

fn parse_advanced_section(gd: &GameData, cs: &ClientStrings, item: &mut ParsedItem, sec: &[String]) {
    item.flags.has_advanced = true;
    for (head, lines) in advanced::group_lines_by_mod(sec) {
        let Some(info) = advanced::parse_mod_info_line(cs, &head) else {
            item.unknown_lines.push(head.clone());
            item.unknown_lines.extend(lines);
            continue;
        };
        let mut kind = if item.rarity == Rarity::Unique && info.kind == ModKind::Explicit && info.generation.is_none() {
            ModKind::Unique
        } else {
            info.kind
        };
        let mut stats = vec![];
        let mut unmatched = false;
        let mut i = 0;
        while i < lines.len() {
            let c = clean_line(cs, &lines[i]);
            if let Some(Marker::Kind(k)) = c.marker {
                if matches!(k, ModKind::Fractured | ModKind::Desecrated | ModKind::Crafted) {
                    kind = k;
                }
            }
            let mut sv = to_stat_value(gd, cs, &c, kind);
            // 두 줄짜리 옵션
            if sv.stat_id.is_none() && sv.trade_id.is_none() && i + 1 < lines.len() {
                let c2 = clean_line(cs, &format!("{}\n{}", c.text, lines[i + 1]));
                let sv2 = to_stat_value(gd, cs, &c2, kind);
                if sv2.trade_id.is_some() {
                    sv = sv2;
                    i += 1;
                }
            }
            if sv.trade_id.is_none() {
                unmatched = true;
            }
            stats.push(sv);
            i += 1;
        }
        item.mods.push(ModLine {
            kind,
            generation: info.generation,
            mod_name: info.name,
            tier: info.tier,
            tags: info.tags,
            stats,
            unmatched,
        });
    }
}

/// 고급 설명 없는 옵션 구역 (Ctrl+C). 옵션 구역으로 판단했으면 true.
fn parse_plain_mod_section(gd: &GameData, cs: &ClientStrings, item: &mut ParsedItem, sec: &[String], _seen_mods: bool) -> bool {
    let default_kind = if item.rarity == Rarity::Unique { ModKind::Unique } else { ModKind::Explicit };
    let mut parsed: Vec<(ModLine, Option<Marker>)> = vec![];
    let mut matched = 0usize;
    let mut markers = 0usize;
    let mut i = 0;
    while i < sec.len() {
        let line = sec[i].trim();
        if line == cs.veiled_prefix || line == cs.veiled_suffix {
            let generation = if line == cs.veiled_prefix { Affix::Prefix } else { Affix::Suffix };
            parsed.push((
                ModLine { kind: ModKind::Veiled, generation: Some(generation), mod_name: None, tier: None, tags: vec![], stats: vec![], unmatched: false },
                None,
            ));
            matched += 1;
            i += 1;
            continue;
        }
        let c = clean_line(cs, line);
        let kind = match c.marker {
            Some(Marker::Kind(k)) => k,
            Some(Marker::AddedRune) => ModKind::Rune,
            _ => default_kind,
        };
        if c.marker.is_some() {
            markers += 1;
        }
        let mut sv = to_stat_value(gd, cs, &c, kind);
        if sv.trade_id.is_none() && i + 1 < sec.len() {
            let c2 = clean_line(cs, &format!("{}\n{}", c.text, sec[i + 1].trim()));
            let sv2 = to_stat_value(gd, cs, &c2, kind);
            if sv2.trade_id.is_some() {
                sv = sv2;
                i += 1;
            }
        }
        if sv.trade_id.is_some() {
            matched += 1;
        }
        let unmatched = sv.trade_id.is_none();
        parsed.push((ModLine { kind, generation: None, mod_name: None, tier: None, tags: vec![], stats: vec![sv], unmatched }, c.marker));
        i += 1;
    }
    let is_mod_section = markers > 0 || matched * 2 >= parsed.len().max(1);
    if !is_mod_section {
        return false;
    }
    for (m, marker) in parsed {
        if matches!(m.kind, ModKind::Rune) || matches!(marker, Some(Marker::AddedRune)) {
            item.augments.push(m.text());
        }
        if m.unmatched {
            item.unknown_lines.push(m.text());
        }
        item.mods.push(m);
    }
    true
}

fn finalize(cs: &ClientStrings, item: &mut ParsedItem) {
    // 최대 접두/접미 칸
    let (mp, ms) = match item.rarity {
        Rarity::Rare if item.category.as_deref() == Some("Jewel") => (2, 2),
        Rarity::Rare => (3, 3),
        Rarity::Magic => (1, 1),
        _ => (0, 0),
    };
    item.max_prefixes = mp;
    item.max_suffixes = ms;

    let slot_mods: Vec<&ModLine> = item.mods.iter().filter(|m| m.kind.takes_affix_slot()).collect();
    item.prefix_count = slot_mods.iter().filter(|m| m.generation == Some(Affix::Prefix)).count() as u8;
    item.suffix_count = slot_mods.iter().filter(|m| m.generation == Some(Affix::Suffix)).count() as u8;
    if item.mods.iter().any(|m| m.kind == ModKind::Fractured) {
        item.flags.fractured = true;
    }
    if item.mods.iter().any(|m| matches!(m.kind, ModKind::Desecrated | ModKind::Veiled)) {
        item.flags.desecrated = true;
    }
    let total = mp + ms;
    if item.flags.has_advanced {
        let op = mp.saturating_sub(item.prefix_count);
        let os = ms.saturating_sub(item.suffix_count);
        item.open_prefixes = Some(op);
        item.open_suffixes = Some(os);
        item.open_affixes = op + os;
    } else {
        // 접두/접미 구분 불가: 줄 수로 추정 (하이브리드 옵션은 과다 계산될 수 있음)
        let used = slot_mods.len() as u8;
        item.open_affixes = total.saturating_sub(used);
    }
    if item.flags.unidentified {
        item.open_affixes = 0;
        item.open_prefixes = None;
        item.open_suffixes = None;
    }

    // DPS
    let p = &mut item.properties;
    if let Some(aps) = p.attacks_per_second {
        p.physical_dps = p.physical_damage.map(|d| round1(d * aps));
        p.elemental_dps = p.elemental_damage.map(|d| round1(d * aps));
        let chaos = p.chaos_damage.unwrap_or(0.0) * aps;
        let total = p.physical_dps.unwrap_or(0.0) + p.elemental_dps.unwrap_or(0.0) + chaos;
        if total > 0.0 {
            p.total_dps = Some(round1(total));
        }
    }

    let norm = sections::normalize_for_hash(&item.raw_text, cs.note);
    let digest = Sha256::digest(norm.as_bytes());
    item.hash = hex::encode(&digest[..8]);
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests;
