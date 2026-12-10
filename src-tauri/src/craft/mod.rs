//! 강화 가이드 + 투자 대비 회수 예측 (§F4)
//!
//! 흐름: prepare(아이템 → 모드 풀, 현재 상태, 목표 후보) → (목표 아이템 시세 조회: trade2) → finish(경로별 시뮬레이션 + ROI)

pub mod catalog;
pub mod pool;
pub mod roi;
pub mod sim;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::analysis::{Profile, Stage};
use crate::config::season::FeaturesCfg;
use crate::economy::ninja::slug_id;
use crate::economy::snapshot::{format_price, PriceSnapshot};
use crate::gamedata::StatDb;
use crate::parser::types::{Affix, ParsedItem, Rarity};
use crate::trade::query::{CountGroup, SearchSpec, StatFilter};
use catalog::{Catalog, Method};
use pool::{CoeData, ModPool};
use roi::RoiResult;
use sim::*;

pub use catalog::Catalog as MethodCatalog;
pub use pool::CoeData as CraftData;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct TargetView {
    pub id: String,
    pub label_ko: String,
    /// 좋은 옵션 총 몇 개가 되면 성공인가
    pub required_total: u32,
    pub current_good: u32,
    pub affix: Option<String>,
    /// 노릴 만한 옵션 예시 (가중치 높은 순)
    pub desired_examples: Vec<String>,
    pub desired_count: u32,
    pub price_ex: Option<f64>,
    pub price_estimated: bool,
    /// 목표 스펙 시세 검색용 쿼리
    pub price_spec: Option<SearchSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct CraftStepView {
    pub method_ids: Vec<String>,
    pub label_ko: String,
    pub detail_ko: String,
    pub cost_ex: f64,
    pub cost_estimated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct CraftPlanView {
    pub id: String,
    pub title_ko: String,
    pub target_id: String,
    pub kind: PathKind,
    pub steps: Vec<CraftStepView>,
    pub sim: SimResult,
    pub roi: Option<RoiResult>,
    pub budget_cap_ex: f64,
    pub summary_ko: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct CraftGuide {
    pub stage: Stage,
    pub available: bool,
    pub reason: Option<String>,
    pub coe_base: Option<String>,
    pub data_version: String,
    pub data_season_warning: Option<String>,
    pub targets: Vec<TargetView>,
    pub plans: Vec<CraftPlanView>,
    pub best_plan: Option<String>,
    /// craft | sell_now | unknown
    pub verdict: String,
    pub verdict_ko: String,
    pub current_price_ex: Option<f64>,
    pub notes: Vec<String>,
}

impl CraftGuide {
    pub fn unavailable(stage: Stage, reason: &str) -> CraftGuide {
        CraftGuide {
            stage,
            available: false,
            reason: Some(reason.to_string()),
            coe_base: None,
            data_version: String::new(),
            data_season_warning: None,
            targets: vec![],
            plans: vec![],
            best_plan: None,
            verdict: "unknown".into(),
            verdict_ko: reason.to_string(),
            current_price_ex: None,
            notes: vec![],
        }
    }
}

pub struct CraftInputs<'a> {
    pub item: &'a ParsedItem,
    pub profile: &'a Profile,
    pub stage: Stage,
    pub coe: &'a CoeData,
    pub catalog: &'a Catalog,
    pub features: &'a FeaturesCfg,
    pub snapshot: Option<&'a PriceSnapshot>,
    pub stats: &'a StatDb,
    pub iterations: u32,
    pub budget_div: f64,
    pub expected_league: Option<String>,
    pub divine_display_threshold: f64,
}

/// 준비 단계 결과 (목표 가격 조회 전)
pub struct CraftPrep {
    pub base_id: String,
    pub pool: ModPool,
    pub groups: HashMap<String, u16>,
    pub start: SimState,
    pub targets: Vec<(TargetView, Target)>,
    pub ilvl: u32,
    pub notes: Vec<String>,
    pub season_warning: Option<String>,
}

/// 좋은 옵션으로 칠 최소 가중치
const DESIRED_MIN_WEIGHT: f64 = 4.0;

fn mod_weight(inp: &CraftInputs, pm: &pool::PoolMod) -> (f64, Option<String>) {
    let mut best = (0.0, None);
    for part in pm.name.split('\n') {
        if let Some(e) = inp.stats.lookup_template(crate::parser::types::Lang::En, part.trim()) {
            let tid = e.trade_id("explicit").map(String::from);
            let w = inp.profile.weight_for(inp.item.category.as_deref(), e.id.as_deref(), tid.as_deref());
            if w > best.0 {
                best = (w, tid);
            }
        }
    }
    best
}

pub fn prepare(inp: &CraftInputs) -> Result<CraftPrep, String> {
    let item = inp.item;
    if item.flags.corrupted {
        return Err("타락한 아이템은 강화할 수 없음".into());
    }
    if item.flags.unidentified {
        return Err("미확인 아이템 — 먼저 감정 필요".into());
    }
    if item.flags.unmodifiable || item.flags.mirrored {
        return Err("수정할 수 없는 아이템".into());
    }
    let rarity = match item.rarity {
        Rarity::Normal => SimRarity::Normal,
        Rarity::Magic => SimRarity::Magic,
        Rarity::Rare => SimRarity::Rare,
        _ => return Err("일반/마법/희귀 장비만 강화 가이드를 지원".into()),
    };
    if rarity == SimRarity::Rare && !item.flags.has_advanced {
        return Err("접두/접미 정보가 없음 (Ctrl+Alt+C 고급 설명 필요)".into());
    }
    let base_ref = item.base_ref.as_deref().ok_or("베이스를 사전에서 찾지 못함")?;
    let base_id = inp.coe.base_id_for(base_ref).ok_or_else(|| format!("Craft of Exile 데이터에 베이스 없음: {base_ref}"))?.to_string();
    let pool = inp.coe.pool_for(&base_id);
    if pool.mods.is_empty() {
        return Err("이 베이스의 모드 풀이 비어 있음".into());
    }
    let groups = group_index(&pool);
    let ilvl = item.item_level.unwrap_or(1);
    let max_tier = inp.profile.craft.target_max_tier.max(1);
    let mut notes = vec![];
    let season_warning = inp.expected_league.as_ref().and_then(|l| {
        if inp.coe.leagues.iter().any(|x| x == l) {
            None
        } else {
            Some(format!("Craft of Exile 데이터에 '{l}' 리그가 아직 없음 → 이전 시즌 데이터로 계산"))
        }
    });

    // 좋은 옵션 (모드 → 허용 최저 티어)
    let mut weighted: Vec<(usize, f64)> = pool.mods.iter().enumerate().map(|(i, m)| (i, mod_weight(inp, m).0)).filter(|(_, w)| *w >= DESIRED_MIN_WEIGHT).collect();
    weighted.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let desired_all: HashMap<usize, u32> = weighted.iter().map(|(i, _)| (*i, max_tier)).collect();

    // 현재 상태
    let mut start = SimState { rarity, mods: vec![], rare_limits: (item.max_prefixes.max(1) as usize, item.max_suffixes.max(1) as usize) };
    if rarity == SimRarity::Rare {
        start.rare_limits = (item.max_prefixes as usize, item.max_suffixes as usize);
    }
    let mut unmatched = 0;
    for m in item.mods.iter().filter(|m| m.kind.takes_affix_slot()) {
        let affix = match m.generation {
            Some(a) => a,
            None => {
                unmatched += 1;
                continue;
            }
        };
        let matched = inp.coe.match_mod(&base_id, m);
        let (pool_idx, tier) = match &matched {
            Some((mid, t)) => (pool.index_of(mid), t.or(m.tier)),
            None => (None, m.tier),
        };
        let group_ids = matched
            .as_ref()
            .and_then(|(mid, _)| inp.coe.mods.get(mid))
            .map(|cm| cm.groups.iter().filter_map(|g| groups.get(g).copied()).collect())
            .unwrap_or_default();
        if matched.is_none() {
            unmatched += 1;
        }
        let good = pool_idx.map(|i| desired_all.get(&i).map(|mx| tier.map(|t| t <= *mx).unwrap_or(false)).unwrap_or(false)).unwrap_or(false);
        start.mods.push(SimMod { pool_idx, affix, group_ids, tier_num: tier, fractured: m.kind == crate::parser::types::ModKind::Fractured, good });
    }
    if unmatched > 0 {
        notes.push(format!("모드 데이터와 연결하지 못한 옵션 {unmatched}개 (확률 계산에서 빠짐)"));
    }
    let current_good = start.good_count();

    // 목표 후보
    let mut targets = vec![];
    let examples = |affix: Option<Affix>| -> (Vec<String>, u32) {
        let list: Vec<&(usize, f64)> = weighted.iter().filter(|(i, _)| affix.map(|a| pool.mods[*i].affix == a).unwrap_or(true)).collect();
        let ex = list.iter().take(5).map(|(i, _)| pool.mods[*i].name_ko.clone().unwrap_or_else(|| pool.mods[*i].name.clone()).replace('\n', " / ")).collect();
        (ex, list.len() as u32)
    };
    let open_after_upgrade = |a: Affix| -> usize {
        let mut s = start.clone();
        s.rarity = SimRarity::Rare;
        s.open(a)
    };
    for affix in [Affix::Prefix, Affix::Suffix] {
        let open = if rarity == SimRarity::Rare { start.open(affix) } else { open_after_upgrade(affix) };
        if open == 0 {
            continue;
        }
        let (ex, cnt) = examples(Some(affix));
        if cnt == 0 {
            continue;
        }
        let name = if affix == Affix::Prefix { "접두" } else { "접미" };
        let t = Target { desired: desired_all.clone(), required: current_good + 1, affix: None };
        // 칸 지정 목표: 해당 칸의 좋은 옵션만 센다 (기존 좋은 옵션 수는 그대로 더함)
        let t = Target { desired: t.desired.into_iter().filter(|(i, _)| pool.mods[*i].affix == affix).collect(), ..t };
        let view = TargetView {
            id: format!("open_{}", if affix == Affix::Prefix { "prefix" } else { "suffix" }),
            label_ko: format!("{name} 빈 칸에 좋은 옵션 1개 (T{max_tier} 이상)"),
            required_total: (current_good + 1) as u32,
            current_good: current_good as u32,
            affix: Some(format!("{affix:?}").to_lowercase()),
            desired_examples: ex,
            desired_count: cnt,
            price_ex: None,
            price_estimated: true,
            price_spec: None,
        };
        // 기존 좋은 옵션은 desired 에 다른 칸 모드도 있으므로 good 플래그는 시작 상태 기준 유지
        targets.push((view, t));
    }
    let total_open = if rarity == SimRarity::Rare {
        start.open(Affix::Prefix) + start.open(Affix::Suffix)
    } else {
        open_after_upgrade(Affix::Prefix) + open_after_upgrade(Affix::Suffix)
    };
    if total_open >= 2 && !weighted.is_empty() {
        let (ex, cnt) = examples(None);
        targets.push((
            TargetView {
                id: "two_good".into(),
                label_ko: format!("좋은 옵션 2개 추가 (T{max_tier} 이상)"),
                required_total: (current_good + 2) as u32,
                current_good: current_good as u32,
                affix: None,
                desired_examples: ex,
                desired_count: cnt,
                price_ex: None,
                price_estimated: true,
                price_spec: None,
            },
            Target { desired: desired_all.clone(), required: current_good + 2, affix: None },
        ));
    }
    if targets.is_empty() {
        return Err(if total_open == 0 { "빈 칸이 없음 → 강화보다 판매 추천".into() } else { "프로필 기준으로 노릴 만한 옵션이 없음".into() });
    }

    // 목표 스펙 시세 검색 쿼리: 기존 좋은 옵션(and) + 좋은 옵션 count 그룹
    for (view, t) in targets.iter_mut() {
        let mut spec = crate::trade::relax::base_spec(item, true);
        spec.rarity = Some("nonunique".into());
        let mut have: Vec<StatFilter> = vec![];
        for m in item.mods.iter().filter(|m| m.kind.takes_affix_slot()) {
            for s in &m.stats {
                if let (Some(tid), Some(v)) = (&s.trade_id, s.value) {
                    let w = inp.profile.weight_for(item.category.as_deref(), s.stat_id.as_deref(), Some(tid));
                    if w >= DESIRED_MIN_WEIGHT && v > 0.0 {
                        have.push(StatFilter { id: tid.clone(), label: s.text.clone(), current: v, min: Some(v * 0.85), weight: w });
                    }
                }
            }
        }
        have.truncate(3);
        let mut group = vec![];
        for (i, max_t) in t.desired.iter() {
            let pm = &pool.mods[*i];
            let (_, tid) = mod_weight(inp, pm);
            let Some(tid) = tid else { continue };
            if have.iter().any(|h| h.id == tid) {
                continue;
            }
            // 허용 최저 티어의 최솟값
            let idx = pm.tiers.len().saturating_sub(*max_t as usize);
            let min = pm.tiers.get(idx).and_then(|t| t.values.first()).map(|(a, b)| a.min(*b));
            group.push(StatFilter { id: tid, label: pm.name.clone(), current: 0.0, min, weight: 1.0 });
        }
        group.sort_by(|a, b| a.id.cmp(&b.id));
        group.dedup_by(|a, b| a.id == b.id);
        group.truncate(12);
        let need_new = (t.required - current_good) as u32;
        spec.stats = have;
        if !group.is_empty() {
            spec.count_groups = vec![CountGroup { min: need_new, filters: group }];
        }
        view.price_spec = Some(spec);
    }

    Ok(CraftPrep { base_id, pool, groups, start, targets, ilvl, notes, season_warning })
}

fn method_cost(m: &Method, snap: Option<&PriceSnapshot>) -> (f64, bool) {
    m.price_ex(snap)
}

/// 목표 가격이 없을 때의 추정: 현재가 × (1 + 0.8 × 추가 좋은 옵션 수), 현재가도 없으면 None
pub fn estimate_target_price(current: Option<f64>, added_good: u32) -> Option<f64> {
    current.map(|c| c.max(1.0) * (1.0 + 0.8 * added_good as f64))
}

pub struct TargetPrice {
    pub price_ex: Option<f64>,
    pub estimated: bool,
}

pub fn finish(inp: &CraftInputs, mut prep: CraftPrep, target_prices: &[TargetPrice], current_price: Option<f64>) -> CraftGuide {
    let snap = inp.snapshot;
    let allowed = inp.catalog.allowed(&inp.profile.craft.methods, inp.features);
    let has = |id: &str| allowed.iter().find(|m| m.id == id).copied();
    let div_rate = snap.and_then(|s| s.divine_rate()).or_else(|| inp.catalog.get("divine").map(|d| d.fallback_price_ex)).unwrap_or(300.0);
    let budget = inp.budget_div * div_rate;
    let fmt = |v: f64| format_price(v, snap.and_then(|s| s.divine_rate()), inp.divine_display_threshold);
    let mut plans: Vec<CraftPlanView> = vec![];
    let mut notes = prep.notes.clone();
    let base_table = RollTable::build(&prep.pool, &prep.groups, prep.ilvl, 0);
    let mut any_estimated_cost = false;

    let mut targets = std::mem::take(&mut prep.targets);
    for (ti, (view, target)) in targets.iter_mut().enumerate() {
        let tp = target_prices.get(ti);
        let (tprice, test) = match tp.and_then(|t| t.price_ex) {
            Some(p) => (Some(p), tp.map(|t| t.estimated).unwrap_or(true)),
            None => (estimate_target_price(current_price, view.required_total - view.current_good), true),
        };
        view.price_ex = tprice;
        view.price_estimated = test;
        let force = view.affix.as_deref().map(|a| if a == "prefix" { Affix::Prefix } else { Affix::Suffix });

        // 경로 후보 만들기
        let mut candidates: Vec<(String, String, PathSim, Vec<CraftStepView>)> = vec![];
        let exalts: Vec<&Method> = ["exalted", "greater_exalted", "perfect_exalted"].iter().filter_map(|id| has(id)).collect();
        let mk_step = |ms: &[&Method], label: &str, detail: &str| -> CraftStepView {
            let mut cost = 0.0;
            let mut est = false;
            for m in ms {
                let (c, e) = method_cost(m, snap);
                cost += c;
                est |= e;
            }
            CraftStepView { method_ids: ms.iter().map(|m| m.id.clone()).collect(), label_ko: label.into(), detail_ko: detail.into(), cost_ex: cost, cost_estimated: est }
        };
        let base_path = |kind: PathKind, step_cost: f64, table: RollTable, force_affix: Option<Affix>| PathSim {
            kind,
            init: vec![],
            step_cost,
            table,
            force_affix,
            adds_per_step: 1,
            annul_cost: 0.0,
            annul_force: None,
            init_table: base_table.clone(),
            max_steps: 60,
            max_cost: budget,
        };

        // 시작 단계 (일반/마법)
        let mut init: Vec<(InitAction, f64)> = vec![];
        let mut init_steps: Vec<CraftStepView> = vec![];
        match prep.start.rarity {
            SimRarity::Normal => {
                if let Some(alch) = has("alchemy") {
                    let s = mk_step(&[alch], "연금술", "일반 → 희귀 (무작위 옵션 4개)");
                    init.push((InitAction::ToRare { add: alch.add_mods.max(1) }, s.cost_ex));
                    init_steps.push(s);
                } else if let (Some(tr), Some(rg)) = (has("transmute"), has("regal")) {
                    let s1 = mk_step(&[tr], "변환", "일반 → 마법 (옵션 1개)");
                    init.push((InitAction::ToMagic { add: 1 }, s1.cost_ex));
                    init_steps.push(s1);
                    if let Some(au) = has("augment") {
                        let s2 = mk_step(&[au], "확장", "마법에 옵션 1개 추가");
                        init.push((InitAction::Augment, s2.cost_ex));
                        init_steps.push(s2);
                    }
                    let s3 = mk_step(&[rg], "제왕", "마법 → 희귀 (+1)");
                    init.push((InitAction::ToRare { add: 1 }, s3.cost_ex));
                    init_steps.push(s3);
                } else {
                    continue;
                }
            }
            SimRarity::Magic => {
                if let Some(au) = has("augment") {
                    if prep.start.open(Affix::Prefix) + prep.start.open(Affix::Suffix) > 0 {
                        let s = mk_step(&[au], "확장", "마법에 옵션 1개 추가");
                        init.push((InitAction::Augment, s.cost_ex));
                        init_steps.push(s);
                    }
                }
                if let Some(rg) = has("regal") {
                    let s = mk_step(&[rg], "제왕", "마법 → 희귀 (+1)");
                    init.push((InitAction::ToRare { add: 1 }, s.cost_ex));
                    init_steps.push(s);
                } else {
                    continue;
                }
            }
            SimRarity::Rare => {}
        }

        for ex in &exalts {
            let table = RollTable::build(&prep.pool, &prep.groups, prep.ilvl, ex.min_mod_level);
            let (c, _) = method_cost(ex, snap);
            let mut p = base_path(PathKind::SlamToFull, c, table.clone(), None);
            p.init = init.clone();
            p.max_steps = 6;
            let mut steps = init_steps.clone();
            steps.push(mk_step(&[ex], &format!("{} 반복", ex.name_ko()), "빈 칸이 찰 때까지 (목표 달성 시 중단)"));
            candidates.push((format!("t{ti}_slam_{}", ex.id), format!("{} 반복으로 채우기", ex.name_ko()), p, steps));

            // Omen 으로 칸 지정
            if let Some(f) = force {
                let omen_id = if f == Affix::Prefix { "omen_sinistral_exaltation" } else { "omen_dextral_exaltation" };
                if let Some(om) = has(omen_id) {
                    let (oc, _) = method_cost(om, snap);
                    let mut p = base_path(PathKind::SlamToFull, c + oc, table.clone(), Some(f));
                    p.init = init.clone();
                    p.max_steps = 3;
                    let mut steps = init_steps.clone();
                    steps.push(mk_step(&[om, ex], &format!("{} + {}", om.name_ko(), ex.name_ko()), "지정한 칸에만 옵션 추가"));
                    candidates.push((format!("t{ti}_omen_{}", ex.id), format!("{} + {}", om.name_ko(), ex.name_ko()), p, steps));
                }
            }
        }
        // 추가 + 소멸 반복
        if let (Some(ex), Some(an)) = (exalts.first(), has("annulment")) {
            let table = RollTable::build(&prep.pool, &prep.groups, prep.ilvl, ex.min_mod_level);
            let (c, _) = method_cost(ex, snap);
            let (ac, _) = method_cost(an, snap);
            let mut p = base_path(PathKind::SlamAnnulLoop, c, table, None);
            p.annul_cost = ac;
            p.init = init.clone();
            p.max_steps = 40;
            let mut steps = init_steps.clone();
            steps.push(mk_step(&[ex], &format!("{} 추가", ex.name_ko()), "빈 칸에 옵션 추가"));
            steps.push(mk_step(&[an], &format!("실패 시 {}", an.name_ko()), "칸이 찼는데 목표 미달이면 무작위 제거 후 다시 추가 (좋은 옵션이 지워질 수 있음)"));
            candidates.push((format!("t{ti}_annul"), format!("{} + {} 반복", ex.name_ko(), an.name_ko()), p, steps));
        }
        // 카오스 반복 (희귀, 옵션이 있을 때)
        if prep.start.rarity == SimRarity::Rare && !prep.start.mods.is_empty() {
            for cid in ["chaos", "greater_chaos", "perfect_chaos"] {
                if let Some(ch) = has(cid) {
                    let table = RollTable::build(&prep.pool, &prep.groups, prep.ilvl, ch.min_mod_level);
                    let (c, _) = method_cost(ch, snap);
                    let mut p = base_path(PathKind::ChaosSpam, c, table, None);
                    p.max_steps = 40;
                    let steps = vec![mk_step(&[ch], &format!("{} 반복", ch.name_ko()), "옵션 1개 제거 + 1개 추가 (좋은 옵션이 지워질 수 있음)")];
                    candidates.push((format!("t{ti}_{cid}"), format!("{} 반복", ch.name_ko()), p, steps));
                    break;
                }
            }
        }
        // 에센스 (마법 → 희귀 + 보장 옵션)
        if prep.start.rarity == SimRarity::Magic {
            if let Some(es) = has("essence") {
                if let Some((ename, pidx, tnum, price, est)) = best_essence(inp, &prep, target, snap, es) {
                    let mut p = base_path(PathKind::SlamToFull, 0.0, base_table.clone(), None);
                    p.init = vec![(InitAction::Essence { pool_idx: pidx, tier_num: tnum }, price)];
                    let mut steps = vec![CraftStepView { method_ids: vec![es.id.clone()], label_ko: ename.clone(), detail_ko: "마법 → 희귀 + 보장 옵션".into(), cost_ex: price, cost_estimated: est }];
                    if let Some(ex) = exalts.first() {
                        let (c, _) = method_cost(ex, snap);
                        p.step_cost = c;
                        p.max_steps = 6;
                        steps.push(mk_step(&[ex], &format!("{} 반복", ex.name_ko()), "빈 칸 채우기"));
                    } else {
                        p.max_steps = 0;
                    }
                    candidates.push((format!("t{ti}_essence"), format!("{ename} → 채우기"), p, steps));
                }
            }
        }

        for (id, title, path, steps) in candidates {
            let title = format!("{title} — {}", view.label_ko);
            any_estimated_cost |= steps.iter().any(|s| s.cost_estimated);
            let seed = 0x5EED ^ (ti as u64) << 8 ^ id.len() as u64;
            let (sim, trials) = simulate(&path, &prep.start, target, inp.iterations, seed);
            let roi = tprice.map(|tp| {
                let cur = current_price.unwrap_or(0.0);
                let fail = cur * 0.7;
                roi::compute(&trials, cur, tp, fail, test, inp.profile.craft.max_loss_probability)
            });
            let summary = match &roi {
                Some(r) => format!(
                    "투자 {} → 예상 회수 {} (기대 이익 {}{}) · 성공 {} · 손실 확률 {:.0}%",
                    fmt(r.expected_cost_ex),
                    fmt(r.expected_return_ex),
                    if r.expected_profit_ex >= 0.0 { "+" } else { "-" },
                    fmt(r.expected_profit_ex.abs()),
                    pct_ko(sim.success_rate),
                    r.loss_probability * 100.0
                ),
                None => format!("평균 비용 {} · 성공 {} (목표가 정보 없음)", fmt(sim.cost_mean), pct_ko(sim.success_rate)),
            };
            plans.push(CraftPlanView { id, title_ko: title, target_id: view.id.clone(), kind: path.kind, steps, sim, roi, budget_cap_ex: budget, summary_ko: summary });
        }
    }
    if any_estimated_cost {
        notes.push("일부 재화 가격은 시세 JSON 에 없어 기본값으로 계산 (methods.json fallbackPriceEx)".into());
    }
    if current_price.is_none() {
        notes.push("현재 아이템 시세를 몰라 기회비용 0 으로 계산".into());
    }
    if snap.map(|s| s.is_stale(chrono::Utc::now(), 120)).unwrap_or(true) {
        notes.push("재화 시세 오래됨 → 비용이 부정확할 수 있음".into());
    }

    // 정렬: 기대 이익(없으면 성공률/비용)
    plans.sort_by(|a, b| {
        let ka = a.roi.as_ref().map(|r| r.expected_profit_ex).unwrap_or(a.sim.success_rate * 1000.0 - a.sim.cost_mean);
        let kb = b.roi.as_ref().map(|r| r.expected_profit_ex).unwrap_or(b.sim.success_rate * 1000.0 - b.sim.cost_mean);
        kb.partial_cmp(&ka).unwrap_or(std::cmp::Ordering::Equal)
    });
    plans.truncate(8);
    let best = plans.first();
    let (verdict, verdict_ko) = match best.and_then(|p| p.roi.as_ref().map(|r| (p, r))) {
        Some((p, r)) => {
            let threshold = inp.profile.craft.sell_bias * current_price.unwrap_or(0.0).max(1.0);
            if r.expected_profit_ex > threshold && r.loss_probability <= inp.profile.craft.max_loss_probability.max(0.0) + 0.2 {
                ("craft", format!("강화 후 판매 추천: {} (기대 이익 +{}, 위험 {})", p.title_ko, fmt(r.expected_profit_ex), risk_ko(&r.risk)))
            } else {
                ("sell_now", format!("지금 그대로 팔기 추천 (최선 경로 기대 이익 {}{})", if r.expected_profit_ex >= 0.0 { "+" } else { "-" }, fmt(r.expected_profit_ex.abs())))
            }
        }
        None => ("unknown", "가격 정보가 없어 확률·비용만 표시".to_string()),
    };
    CraftGuide {
        stage: inp.stage,
        available: true,
        reason: None,
        coe_base: inp.coe.base_names.get(&prep.base_id).cloned(),
        data_version: inp.coe.version.clone(),
        data_season_warning: prep.season_warning.clone(),
        best_plan: best.map(|p| p.id.clone()),
        targets: targets.into_iter().map(|(v, _)| v).collect(),
        plans,
        verdict: verdict.into(),
        verdict_ko,
        current_price_ex: current_price,
        notes,
    }
}

fn risk_ko(r: &str) -> &'static str {
    match r {
        "low" => "낮음",
        "mid" => "보통",
        _ => "높음",
    }
}

/// 10% 미만은 소수점 한 자리
fn pct_ko(p: f64) -> String {
    if p > 0.0 && p < 0.1 {
        format!("{:.1}%", p * 100.0)
    } else {
        format!("{:.0}%", p * 100.0)
    }
}

/// 목표에 맞는 옵션을 보장하는 가장 싼 에센스
fn best_essence(inp: &CraftInputs, prep: &CraftPrep, target: &Target, snap: Option<&PriceSnapshot>, es: &Method) -> Option<(String, usize, u32, f64, bool)> {
    let mut best: Option<(String, usize, u32, f64, bool)> = None;
    for e in &inp.coe.essences {
        let Some(list) = e.mods_by_base.get(&prep.base_id) else { continue };
        for (mid, lvl) in list {
            if *lvl > prep.ilvl {
                continue;
            }
            let Some(pidx) = prep.pool.index_of(mid) else { continue };
            let pm = &prep.pool.mods[pidx];
            let tnum = pm.tiers.iter().position(|t| t.ilvl == *lvl).map(|i| pm.tier_number(i)).unwrap_or(pm.tier_count());
            if !target.is_good(pidx, tnum, pm.affix) {
                continue;
            }
            let (price, est) = snap.and_then(|s| s.value_of(&slug_id(&e.name))).map(|v| (v, false)).unwrap_or((es.fallback_price_ex, true));
            if best.as_ref().map(|b| price < b.3).unwrap_or(true) {
                best = Some((e.name.clone(), pidx, tnum, price, est));
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::ProfileSet;
    use crate::gamedata::test_support::GAMEDATA;
    use std::path::PathBuf;

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
    }

    fn item(lang: &str, name: &str) -> ParsedItem {
        crate::parser::parse(&GAMEDATA, &std::fs::read_to_string(root().join("src-tauri/tests/fixtures").join(lang).join(format!("{name}.txt"))).unwrap()).unwrap()
    }

    fn run(it: &ParsedItem, st: Stage, current: Option<f64>) -> CraftGuide {
        let profiles = ProfileSet::load(&root().join("rules/profiles/poe2-1.0"));
        let catalog = Catalog::load(&root().join("craft/methods.poe2-1.0.json")).unwrap();
        let coe = &*pool::tests::COE;
        let features = FeaturesCfg::default();
        let inp = CraftInputs {
            item: it,
            profile: profiles.get(st).unwrap(),
            stage: st,
            coe,
            catalog: &catalog,
            features: &features,
            snapshot: None,
            stats: &GAMEDATA.stats,
            iterations: 2000,
            budget_div: 10.0,
            expected_league: None,
            divine_display_threshold: 1.0,
        };
        match prepare(&inp) {
            Ok(prep) => {
                let n = prep.targets.len();
                let prices: Vec<TargetPrice> = (0..n).map(|_| TargetPrice { price_ex: None, estimated: true }).collect();
                finish(&inp, prep, &prices, current)
            }
            Err(e) => CraftGuide::unavailable(st, &e),
        }
    }

    #[test]
    fn rare_with_open_slots_gets_plans() {
        // RareItem: 접두 3/3, 접미 1/3 → 접미 목표
        let it = item("en", "RareItem");
        let g = run(&it, Stage::Mid, Some(50.0));
        assert!(g.available, "{:?}", g.reason);
        assert!(!g.plans.is_empty());
        assert!(g.targets.iter().any(|t| t.id == "open_suffix"));
        let p = &g.plans[0];
        assert!(p.sim.success_rate >= 0.0 && p.sim.success_rate <= 1.0);
        assert!(p.roi.is_some());
        assert!(g.targets[0].price_spec.is_some());
        // 추정 목표가 = 50 × 1.8
        assert!((g.targets[0].price_ex.unwrap() - 90.0).abs() < 1e-9);
    }

    #[test]
    fn corrupted_and_full_items_are_rejected() {
        let g = run(&item("en", "BowThreeAugments"), Stage::End, None);
        assert!(!g.available);
        assert!(g.reason.unwrap().contains("타락"));
        let g2 = run(&item("en", "HighDamageRareItem"), Stage::End, None);
        assert!(!g2.available);
    }

    #[test]
    fn plain_rare_needs_advanced() {
        let g = run(&item("en", "PlanningBootsPlain"), Stage::Starter, None);
        assert!(!g.available);
    }

    #[test]
    fn magic_item_uses_regal_path() {
        let it = item("en", "UnidentifiedTier");
        // 미확인 → 거절
        assert!(!run(&it, Stage::Starter, None).available);
        let it2 = item("en", "MagicItem");
        let g = run(&it2, Stage::Starter, Some(1.0));
        if g.available {
            assert!(g.plans.iter().all(|p| p.steps.iter().any(|s| s.method_ids.iter().any(|m| m == "regal" || m == "essence"))));
        }
    }
}
