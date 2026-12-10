//! 분석 (§F3): 룰 엔진, 단계 프로필, 메타 베이스, 잠재력 점수

pub mod meta_base;
pub mod profile;
pub mod rules;
pub mod score;

pub use meta_base::{MetaDb, MetaLookup};
pub use profile::{recommend_stage, Profile, ProfileSet, Stage, StageRecommendation};
pub use score::{score, AnalysisResult, ScoreInput};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::season::GradeThresholds;
    use crate::gamedata::test_support::GAMEDATA;
    use std::path::PathBuf;

    fn item(lang: &str, name: &str) -> crate::parser::types::ParsedItem {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(lang).join(format!("{name}.txt"));
        crate::parser::parse(&GAMEDATA, &std::fs::read_to_string(p).unwrap()).unwrap()
    }

    fn profiles() -> ProfileSet {
        ProfileSet::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../rules/profiles/poe2-1.0"))
    }

    fn run(it: &crate::parser::types::ParsedItem, st: Stage) -> AnalysisResult {
        let set = profiles();
        let none = MetaDb::default().lookup(None, None, 200);
        score(ScoreInput {
            item: it,
            profile: set.get(st).unwrap(),
            stage: st,
            meta: none,
            thresholds: &GradeThresholds::default(),
            top_tier_ilvl: None,
            top_tier_fallback: 82,
            max_tier_of: &|_| None,
        })
    }

    #[test]
    fn boots_score_higher_in_starter_than_end() {
        let it = item("en", "PlanningBootsPlain");
        let s = run(&it, Stage::Starter);
        let e = run(&it, Stage::End);
        assert!(s.score > e.score, "starter {} vs end {}", s.score, e.score);
        assert!(s.reasons.iter().any(|r| r.id == "ms_boots"), "{:?}", s.reasons);
        assert!(s.summary_lines.iter().any(|l| l.contains("ilvl 82")));
    }

    #[test]
    fn corrupted_gets_no_open_bonus() {
        let it = item("en", "BowThreeAugments");
        let r = run(&it, Stage::Mid);
        assert!(!r.reasons.iter().any(|x| x.kind == "open"));
        assert_ne!(r.recommendation, "craft");
    }

    #[test]
    fn grades_are_bounded() {
        for n in ["RareItem", "HighDamageRareItem", "WandRareItem", "RareWithImplicit", "NormalItem", "UniqueItem"] {
            let it = item("en", n);
            for st in Stage::all() {
                let r = run(&it, st);
                assert!((0.0..=100.0).contains(&r.score), "{n} {st:?} {}", r.score);
                assert!(["S", "A", "B", "C"].contains(&r.grade.as_str()));
            }
        }
        let hd = run(&item("en", "HighDamageRareItem"), Stage::End);
        let ring = run(&item("en", "RareWithImplicit"), Stage::End);
        assert!(hd.score > ring.score, "T1 물리 석궁({}) > 저티어 반지({})", hd.score, ring.score);
    }
}
