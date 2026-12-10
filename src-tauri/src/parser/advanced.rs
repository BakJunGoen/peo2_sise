//! Ctrl+Alt+C 고급 설명 파싱 (EE2 `advanced-mod-desc.ts` 포팅, MIT)
//! `{ Prefix Modifier "Hale" (Tier: 2) — Life }` 같은 머리줄과 그 아래 옵션 줄을 묶는다.

use super::lang::ClientStrings;
use super::types::{Affix, ModKind};

#[derive(Debug, Clone, PartialEq)]
pub struct ModInfo {
    pub kind: ModKind,
    pub generation: Option<Affix>,
    pub name: Option<String>,
    pub tier: Option<u32>,
    pub rank: Option<u32>,
    pub tags: Vec<String>,
    pub roll_incr: Option<f64>,
}

pub fn is_mod_info_line(line: &str) -> bool {
    let l = line.trim();
    l.starts_with('{') && l.ends_with('}')
}

/// 머리줄 하나를 해석한다. 형식이 다르면 None.
pub fn parse_mod_info_line(cs: &ClientStrings, line: &str) -> Option<ModInfo> {
    let inner = line.trim().strip_prefix('{')?.strip_suffix('}')?.trim();
    let parts: Vec<&str> = inner.split('\u{2014}').map(str::trim).collect();
    let mod_text = parts.first().copied().unwrap_or("");
    let caps = cs.modifier_line.captures(mod_text)?;
    let mut ty = caps.name("type").map(|m| m.as_str().trim().to_string()).unwrap_or_default();
    let mut kind = ModKind::Explicit;

    if let Some(rest) = ty.strip_prefix(cs.fractured_modifier) {
        ty = rest.trim().to_string();
        kind = ModKind::Fractured;
    }
    if let Some(rest) = ty.strip_prefix(cs.desecrated_modifier) {
        ty = rest.trim().to_string();
        if kind != ModKind::Fractured {
            kind = ModKind::Desecrated;
        }
    } else if let Some(rest) = ty.strip_prefix(cs.crafted_modifier) {
        ty = rest.trim().to_string();
        if kind != ModKind::Fractured {
            kind = ModKind::Crafted;
        }
    }

    let mut generation = None;
    if ty == cs.prefix_modifier {
        generation = Some(Affix::Prefix);
    } else if ty == cs.suffix_modifier {
        generation = Some(Affix::Suffix);
    } else if ty == cs.corrupted_modifier {
        kind = ModKind::Enchant;
    } else if ty == cs.implicit_modifier {
        kind = ModKind::Implicit;
    } else if ty == cs.enchant_modifier {
        kind = ModKind::Enchant;
    } else if ty == cs.unique_modifier || ty == cs.vaal_unique_modifier {
        kind = ModKind::Unique;
    }

    let name = caps.name("name").map(|m| m.as_str().to_string()).filter(|s| !s.is_empty());
    let tier = caps.name("tier").and_then(|m| m.as_str().parse().ok());
    let rank = caps.name("rank").and_then(|m| m.as_str().parse().ok());

    // 두 번째/세 번째 조각: 태그, "x% Increased"
    let x2 = parts.get(1).copied();
    let x3 = parts.get(2).copied();
    let incr_text = x3.or(x2.filter(|t| cs.modifier_increased.is_match(t)));
    let tags_text = x2.filter(|t| Some(*t) != incr_text);
    let tags = tags_text
        .map(|t| t.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    let roll_incr = incr_text.and_then(|t| cs.modifier_increased.captures(t)).and_then(|c| c[1].trim().parse().ok());

    Some(ModInfo { kind, generation, name, tier, rank, tags, roll_incr })
}

/// 머리줄 기준으로 묶는다. 첫 줄이 머리줄이 아니면 빈 목록.
pub fn group_lines_by_mod(lines: &[String]) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = vec![];
    if lines.is_empty() || !is_mod_info_line(&lines[0]) {
        return out;
    }
    for l in lines {
        if is_mod_info_line(l) {
            out.push((l.clone(), vec![]));
        } else if let Some(last) = out.last_mut() {
            last.1.push(l.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::lang::en::EN;
    use crate::parser::lang::ko::KO;

    #[test]
    fn parses_prefix_with_tier_and_tags() {
        let i = parse_mod_info_line(&EN, "{ Prefix Modifier \"Shocking\" (Tier: 4) — Damage, Elemental, Lightning, Attack }").unwrap();
        assert_eq!(i.generation, Some(Affix::Prefix));
        assert_eq!(i.name.as_deref(), Some("Shocking"));
        assert_eq!(i.tier, Some(4));
        assert_eq!(i.tags, vec!["Damage", "Elemental", "Lightning", "Attack"]);
        assert_eq!(i.kind, ModKind::Explicit);
    }

    #[test]
    fn parses_without_tier() {
        let i = parse_mod_info_line(&EN, "{ Suffix Modifier \"of Infamy\" — Attack, Speed }").unwrap();
        assert_eq!(i.generation, Some(Affix::Suffix));
        assert_eq!(i.tier, None);
        let i = parse_mod_info_line(&EN, "{ Implicit Modifier }").unwrap();
        assert_eq!(i.kind, ModKind::Implicit);
        let i = parse_mod_info_line(&EN, "{ Unique Modifier — Mana }").unwrap();
        assert_eq!(i.kind, ModKind::Unique);
        let i = parse_mod_info_line(&EN, "{ Desecrated Prefix Modifier \"Flaring\" (Tier: 1) — Damage }").unwrap();
        assert_eq!(i.kind, ModKind::Desecrated);
        assert_eq!(i.generation, Some(Affix::Prefix));
        let i = parse_mod_info_line(&EN, "{ Fractured Suffix Modifier \"of Infamy\" (Tier: 1) }").unwrap();
        assert_eq!(i.kind, ModKind::Fractured);
    }

    #[test]
    fn parses_korean() {
        let i = parse_mod_info_line(&KO, "{ 접두어 속성 부여 \"건강한\" (등급: 2) — 생명력 }").unwrap();
        assert_eq!(i.generation, Some(Affix::Prefix));
        assert_eq!(i.tier, Some(2));
        assert_eq!(i.tags, vec!["생명력"]);
    }
}
