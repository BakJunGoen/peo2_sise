//! 단계적 완화 검색 계획 (§F2)
//! 1. 옵션마다 가치 가중치(룰 엔진 프로필)를 매기고 가치 높은 옵션 위주로 최대 N개
//! 2. 저항은 pseudo 합산 필터로 묶는다
//! 3. 수치 하한 = 현재 값 × stat_min_ratio
//! 4. 결과가 적으면 가치가 가장 낮은 옵션을 빼고 하한을 relax_min_ratio 로 낮춰 다시 검색
//! 5. 한 번 누를 때 최대 max_requests_per_check 번

use super::query::*;
use crate::config::season::PriceCheckCfg;
use crate::parser::types::{ModKind, ParsedItem, Rarity, StatValue};

pub fn base_spec(item: &ParsedItem, online_only: bool) -> SearchSpec {
    let mut spec = SearchSpec { online_only, ..Default::default() };
    spec.category = item.category.as_deref().and_then(trade_category).map(String::from);
    match item.rarity {
        Rarity::Unique => {
            spec.name = item.name.clone();
            spec.type_name = item.trade_type.clone().or_else(|| Some(item.base_type.clone()));
            spec.rarity = Some("unique".into());
            spec.corrupted = Some(item.flags.corrupted);
        }
        Rarity::Normal => {
            spec.type_name = item.trade_type.clone();
            spec.rarity = Some("normal".into());
            if let Some(i) = item.item_level {
                if i >= 75 {
                    spec.ilvl_min = Some(i.min(82));
                }
            }
            if let Some(q) = item.quality {
                if q >= 10 {
                    spec.quality_min = Some(q);
                }
            }
        }
        _ => {
            spec.type_name = item.trade_type.clone();
            spec.rarity = Some("nonunique".into());
        }
    }
    spec
}

/// 검색에 쓸 옵션 필터 후보 (가중치 내림차순, 최대 N개)
pub fn plan_filters(item: &ParsedItem, weight: &dyn Fn(&StatValue) -> f64, cfg: &PriceCheckCfg) -> Vec<StatFilter> {
    let mut out: Vec<StatFilter> = vec![];
    let mut res_weight = 0.0;
    let mut has_chaos = false;
    for m in &item.mods {
        let usable = match item.rarity {
            Rarity::Unique => matches!(m.kind, ModKind::Unique | ModKind::Explicit),
            _ => matches!(m.kind, ModKind::Explicit | ModKind::Desecrated | ModKind::Fractured | ModKind::Crafted),
        };
        if !usable {
            continue;
        }
        for s in &m.stats {
            let (Some(tid), Some(v)) = (s.trade_id.as_deref(), s.value) else { continue };
            if item.rarity == Rarity::Unique {
                // 유니크: 수치가 고정이 아닌 옵션만 (범위가 있는 것)
                let rolling = s.ranges.iter().any(|r| r.map(|(a, b)| (b - a).abs() > 1e-9).unwrap_or(false));
                if !rolling {
                    continue;
                }
            }
            if let Some((_, ele)) = s.stat_id.as_deref().and_then(is_resist_stat) {
                if item.rarity != Rarity::Unique {
                    res_weight += weight(s).max(1.0);
                    if !ele {
                        has_chaos = true;
                    }
                    continue;
                }
            }
            let w = if item.rarity == Rarity::Unique { 1.0 + weight(s) } else { weight(s) };
            if w <= 0.0 || v <= 0.0 {
                continue;
            }
            // 같은 trade id 는 합친다 (하이브리드 등)
            if let Some(f) = out.iter_mut().find(|f| f.id == tid) {
                f.current += v;
                f.weight = f.weight.max(w);
                continue;
            }
            out.push(StatFilter { id: tid.to_string(), label: s.text.clone(), current: v, min: None, weight: w });
        }
    }
    if res_weight > 0.0 {
        let p = pseudo(item);
        let (id, total, label) = if has_chaos {
            (PSEUDO_ALL_RES, p.total_resistance, format!("+{}% 전체 저항 합", p.total_resistance))
        } else {
            (PSEUDO_ELE_RES, p.total_elemental_resistance, format!("+{}% 원소 저항 합", p.total_elemental_resistance))
        };
        if total > 0.0 {
            out.push(StatFilter { id: id.into(), label, current: total, min: None, weight: res_weight });
        }
    }
    out.sort_by(|a, b| b.weight.partial_cmp(&a.weight).unwrap_or(std::cmp::Ordering::Equal));
    out.truncate(cfg.max_stat_filters as usize);
    out
}

/// 완화 단계별 SearchSpec. step 0 = 원래 조건.
pub fn relax_steps(base: &SearchSpec, filters: &[StatFilter], cfg: &PriceCheckCfg, max_steps: usize) -> Vec<SearchSpec> {
    let mut steps = vec![];
    for step in 0..max_steps.max(1) {
        let ratio = if step == 0 { cfg.stat_min_ratio } else { cfg.relax_min_ratio };
        let keep = filters.len().saturating_sub(step);
        if step > 0 && (keep == 0 || keep == filters.len()) {
            // 더 풀 옵션이 없으면 비슷한 검색을 반복하지 않는다
            if filters.is_empty() || keep == 0 {
                break;
            }
        }
        let mut spec = base.clone();
        spec.stats = filters
            .iter()
            .take(keep.max(if filters.is_empty() { 0 } else { 1 }))
            .map(|f| StatFilter { min: Some(f.current * ratio), ..f.clone() })
            .collect();
        if steps.last() == Some(&spec) {
            break;
        }
        steps.push(spec);
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamedata::test_support::GAMEDATA;

    fn item(name: &str) -> ParsedItem {
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/en").join(format!("{name}.txt"));
        crate::parser::parse(&GAMEDATA, &std::fs::read_to_string(p).unwrap()).unwrap()
    }

    #[test]
    fn groups_resists_into_pseudo() {
        let it = item("PlanningBootsPlain");
        let cfg = PriceCheckCfg::default();
        let f = plan_filters(&it, &|s| if s.stat_id.as_deref() == Some("base_movement_velocity_+%") { 10.0 } else { 3.0 }, &cfg);
        assert!(f.iter().any(|x| x.id == PSEUDO_ELE_RES && (x.current - 79.0).abs() < 1e-9), "{f:?}");
        assert_eq!(f[0].id, "explicit.stat_2250533757");
        assert!(f.len() <= 4);
    }

    #[test]
    fn relaxes_by_dropping_lowest() {
        let it = item("RareItem");
        let cfg = PriceCheckCfg::default();
        let f = plan_filters(&it, &|_| 2.0, &cfg);
        let base = base_spec(&it, true);
        let steps = relax_steps(&base, &f, &cfg, 3);
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[0].stats.len(), f.len());
        assert_eq!(steps[1].stats.len(), f.len() - 1);
        let first = &steps[0].stats[0];
        assert!((first.min.unwrap() - first.current * 0.85).abs() < 1e-9);
        assert!((steps[1].stats[0].min.unwrap() - steps[1].stats[0].current * 0.80).abs() < 1e-9);
        assert_eq!(base.type_name.as_deref(), Some("Rider Bow"));
    }

    #[test]
    fn unique_uses_name_and_rolling_mods() {
        let it = item("UniqueItem");
        let cfg = PriceCheckCfg::default();
        let base = base_spec(&it, true);
        assert_eq!(base.name.as_deref(), Some("The Eternal Spark"));
        let f = plan_filters(&it, &|_| 0.0, &cfg);
        // 범위가 있는 옵션 2개 (ES%, 번개 저항)
        assert_eq!(f.len(), 2, "{f:?}");
    }
}
