//! 리그 ID 자동 선택 (§17.4)
//!
//! league.resolve = "auto" 일 때
//!   1) 설정 ID 가 TBD 가 아니고 목록에 있으면 → 사용
//!   2) 목록에서 이름(text/name)이 league.display_name 과 일치 → 사용
//!   3) exclude_patterns 를 뺀 첫 리그 → 사용
//!   4) 없으면 league.fallback_id
//!
//! EE2 는 목록 순서에 의존하지만, 여기서는 이름 일치를 먼저 본다.

use regex::Regex;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::config::season::{is_tbd, LeagueCfg};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct LeagueInfo {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct ResolvedLeague {
    pub id: String,
    /// configured | name_match | first_non_excluded | fallback | fixed
    pub how: String,
}

pub fn resolve(cfg: &LeagueCfg, configured_id: &str, list: &[LeagueInfo]) -> ResolvedLeague {
    if cfg.resolve == "fixed" {
        return ResolvedLeague { id: configured_id.to_string(), how: "fixed".into() };
    }
    if !is_tbd(configured_id) && (list.is_empty() || list.iter().any(|l| l.id == configured_id)) {
        return ResolvedLeague { id: configured_id.to_string(), how: "configured".into() };
    }
    if !is_tbd(&cfg.display_name) {
        let want = cfg.display_name.to_lowercase();
        if let Some(l) = list.iter().find(|l| l.name.to_lowercase() == want || l.id.to_lowercase() == want) {
            return ResolvedLeague { id: l.id.clone(), how: "name_match".into() };
        }
    }
    let excl: Vec<Regex> = cfg.exclude_patterns.iter().filter_map(|p| Regex::new(p).ok()).collect();
    if let Some(l) = list.iter().find(|l| !excl.iter().any(|r| r.is_match(&l.id) || r.is_match(&l.name))) {
        return ResolvedLeague { id: l.id.clone(), how: "first_non_excluded".into() };
    }
    ResolvedLeague { id: cfg.fallback_id.clone(), how: "fallback".into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> LeagueCfg {
        LeagueCfg { display_name: "Conquerors of Wraeclast".into(), ..LeagueCfg::default() }
    }
    fn li(id: &str) -> LeagueInfo {
        LeagueInfo { id: id.into(), name: id.into() }
    }

    #[test]
    fn name_match_first() {
        let list = vec![li("Standard"), li("Hardcore"), li("Something Else"), li("Conquerors of Wraeclast")];
        let r = resolve(&cfg(), "TBD", &list);
        assert_eq!(r.id, "Conquerors of Wraeclast");
        assert_eq!(r.how, "name_match");
    }

    #[test]
    fn excludes_permanent_and_hc() {
        let list = vec![li("Standard"), li("Hardcore"), li("HC Runes of Aldur"), li("Runes of Aldur"), li("SSF Runes of Aldur")];
        let r = resolve(&cfg(), "TBD", &list);
        assert_eq!(r.id, "Runes of Aldur");
    }

    #[test]
    fn falls_back_to_standard() {
        let r = resolve(&cfg(), "TBD", &[li("Standard"), li("Hardcore")]);
        assert_eq!(r.id, "Standard");
        assert_eq!(r.how, "fallback");
    }

    #[test]
    fn configured_wins_when_present() {
        let r = resolve(&cfg(), "Runes of Aldur", &[li("Standard"), li("Runes of Aldur")]);
        assert_eq!(r.how, "configured");
    }
}
