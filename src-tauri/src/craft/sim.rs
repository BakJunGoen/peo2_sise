//! 강화 확률 계산 + 몬테카를로 시뮬레이션 (§6.2)
//!
//! ① 무작위 옵션 추가 1회: P(목표) = Σ w(목표 모드 티어) / Σ w(대상 후보 전체)
//!    대상 후보 = 아이템 종류에 맞고, ilvl ≥ 티어 최소 레벨(Greater/Perfect 면 최소 모드 레벨 조건 추가),
//!    이미 있는 옵션과 같은 모드 그룹이 아니며, 빈 접두/접미 칸에 들어갈 수 있고, Omen 조건을 만족하는 모드
//! ② 여러 단계 경로: 실패 분기(망한 뒤 Annul, 다시 시도 등)를 다루려고 몬테카를로 (기본 20,000회, rayon 병렬)

use std::collections::HashMap;
use std::time::Instant;

use rand::{Rng, SeedableRng};
use rand_xoshiro::Xoshiro256PlusPlus;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::pool::ModPool;
use crate::parser::types::Affix;

/// 아이템 위의 옵션 하나 (시뮬레이션용)
#[derive(Debug, Clone, PartialEq)]
pub struct SimMod {
    /// 풀 인덱스 (풀에 없는 옵션이면 None)
    pub pool_idx: Option<usize>,
    pub affix: Affix,
    pub group_ids: Vec<u16>,
    pub tier_num: Option<u32>,
    pub fractured: bool,
    pub good: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimRarity {
    Normal,
    Magic,
    Rare,
}

impl SimRarity {
    pub fn limits(&self) -> (usize, usize) {
        match self {
            SimRarity::Normal => (0, 0),
            SimRarity::Magic => (1, 1),
            SimRarity::Rare => (3, 3),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SimState {
    pub rarity: SimRarity,
    pub mods: Vec<SimMod>,
    /// 레어 최대 칸 (주얼 2/2 등)
    pub rare_limits: (usize, usize),
}

impl SimState {
    fn limits(&self) -> (usize, usize) {
        if self.rarity == SimRarity::Rare {
            self.rare_limits
        } else {
            self.rarity.limits()
        }
    }
    pub fn count(&self, a: Affix) -> usize {
        self.mods.iter().filter(|m| m.affix == a).count()
    }
    pub fn open(&self, a: Affix) -> usize {
        let (p, s) = self.limits();
        let max = if a == Affix::Prefix { p } else { s };
        max.saturating_sub(self.count(a))
    }
    pub fn good_count(&self) -> usize {
        self.mods.iter().filter(|m| m.good).count()
    }
}

/// 목표: "좋은 옵션"(모드 → 허용 최저 티어 번호) 이 required 개 이상
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub desired: HashMap<usize, u32>,
    pub required: usize,
    /// 특정 칸에서만 세기 (None = 모두)
    pub affix: Option<Affix>,
}

impl Target {
    pub fn is_good(&self, pool_idx: usize, tier_num: u32, affix: Affix) -> bool {
        if let Some(a) = self.affix {
            if a != affix {
                return false;
            }
        }
        self.desired.get(&pool_idx).map(|max| tier_num <= *max).unwrap_or(false)
    }
    pub fn satisfied(&self, s: &SimState) -> bool {
        s.good_count() >= self.required
    }
}

/// 풀 모드별로 (ilvl, 최소 모드 레벨) 조건을 미리 적용한 굴림 표
#[derive(Debug, Clone)]
pub struct RollTable {
    entries: Vec<RollEntry>,
}

#[derive(Debug, Clone)]
struct RollEntry {
    pool_idx: usize,
    affix: Affix,
    group_ids: Vec<u16>,
    total: u64,
    /// (tier_idx, 게임 티어 번호, 누적 가중치)
    tiers: Vec<(usize, u32, u64)>,
}

/// 모드 그룹 이름 → 번호
pub fn group_index(pool: &ModPool) -> HashMap<String, u16> {
    let mut m = HashMap::new();
    for pm in &pool.mods {
        for g in &pm.groups {
            let n = m.len() as u16;
            m.entry(g.clone()).or_insert(n);
        }
    }
    m
}

impl RollTable {
    pub fn build(pool: &ModPool, groups: &HashMap<String, u16>, ilvl: u32, min_mod_level: u32) -> RollTable {
        let mut entries = vec![];
        for (i, m) in pool.mods.iter().enumerate() {
            let mut cum = 0u64;
            let mut tiers = vec![];
            for (ti, t) in m.tiers.iter().enumerate() {
                if t.ilvl <= ilvl && t.ilvl >= min_mod_level && t.weight > 0 {
                    cum += t.weight as u64;
                    tiers.push((ti, m.tier_number(ti), cum));
                }
            }
            if cum == 0 {
                continue;
            }
            entries.push(RollEntry {
                pool_idx: i,
                affix: m.affix,
                group_ids: m.groups.iter().filter_map(|g| groups.get(g).copied()).collect(),
                total: cum,
                tiers,
            });
        }
        RollTable { entries }
    }

    fn eligible<'a>(&'a self, s: &'a SimState, force: Option<Affix>) -> impl Iterator<Item = &'a RollEntry> + 'a {
        let open_p = s.open(Affix::Prefix) > 0;
        let open_s = s.open(Affix::Suffix) > 0;
        self.entries.iter().filter(move |e| {
            if let Some(f) = force {
                if e.affix != f {
                    return false;
                }
            }
            let open = if e.affix == Affix::Prefix { open_p } else { open_s };
            open && !s.mods.iter().any(|m| m.pool_idx == Some(e.pool_idx) || m.group_ids.iter().any(|g| e.group_ids.contains(g)))
        })
    }

    /// ① 한 번 굴렸을 때 목표 옵션이 붙을 확률
    pub fn p_hit(&self, s: &SimState, force: Option<Affix>, target: &Target) -> f64 {
        let mut total = 0u64;
        let mut hit = 0u64;
        for e in self.eligible(s, force) {
            total += e.total;
            let mut prev = 0;
            for &(_, tn, cum) in &e.tiers {
                if target.is_good(e.pool_idx, tn, e.affix) {
                    hit += cum - prev;
                }
                prev = cum;
            }
        }
        if total == 0 {
            0.0
        } else {
            hit as f64 / total as f64
        }
    }

    /// 무작위 옵션 하나 추가. 붙일 곳이 없으면 false
    pub fn roll_add<R: Rng>(&self, s: &mut SimState, force: Option<Affix>, target: &Target, rng: &mut R) -> bool {
        let total: u64 = self.eligible(s, force).map(|e| e.total).sum();
        if total == 0 {
            return false;
        }
        let mut r = rng.gen_range(0..total);
        let mut chosen: Option<&RollEntry> = None;
        for e in self.eligible(s, force) {
            if r < e.total {
                chosen = Some(e);
                break;
            }
            r -= e.total;
        }
        let Some(e) = chosen else { return false };
        let (_, tn, _) = *e.tiers.iter().find(|(_, _, cum)| r < *cum).unwrap_or(e.tiers.last().unwrap());
        s.mods.push(SimMod {
            pool_idx: Some(e.pool_idx),
            affix: e.affix,
            group_ids: e.group_ids.clone(),
            tier_num: Some(tn),
            fractured: false,
            good: target.is_good(e.pool_idx, tn, e.affix),
        });
        true
    }
}

/// 무작위 옵션 하나 제거 (fractured 제외, force 면 그 칸만)
pub fn remove_random<R: Rng>(s: &mut SimState, force: Option<Affix>, rng: &mut R) -> bool {
    let idx: Vec<usize> = s.mods.iter().enumerate().filter(|(_, m)| !m.fractured && force.map(|f| f == m.affix).unwrap_or(true)).map(|(i, _)| i).collect();
    if idx.is_empty() {
        return false;
    }
    let i = idx[rng.gen_range(0..idx.len())];
    s.mods.remove(i);
    true
}

/// 시작 단계 (한 번만)
#[derive(Debug, Clone, PartialEq)]
pub enum InitAction {
    /// 일반 → 마법 + n개
    ToMagic { add: u32 },
    /// 마법 → 희귀 + n개 (일반 → 희귀 연금술 포함)
    ToRare { add: u32 },
    /// 마법 → 희귀 + 보장 옵션 (에센스)
    Essence { pool_idx: usize, tier_num: u32 },
    /// 마법에 옵션 추가
    Augment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/bindings/")]
pub enum PathKind {
    /// 빈 칸이 찰 때까지 추가
    SlamToFull,
    /// 추가 → 칸이 다 찼는데 목표 미달이면 제거 후 다시 추가
    SlamAnnulLoop,
    /// 1개 제거 + 1개 추가 반복
    ChaosSpam,
}

#[derive(Debug, Clone)]
pub struct PathSim {
    pub kind: PathKind,
    pub init: Vec<(InitAction, f64)>,
    /// 반복 단계의 재화 비용 (ex)
    pub step_cost: f64,
    /// 반복 단계 굴림 표 (exalt/chaos 의 최소 모드 레벨 반영)
    pub table: RollTable,
    /// Omen 등으로 강제한 칸
    pub force_affix: Option<Affix>,
    /// 한 번에 추가하는 옵션 수 (Omen of Greater Exaltation = 2)
    pub adds_per_step: u32,
    pub annul_cost: f64,
    pub annul_force: Option<Affix>,
    /// 시작 단계 굴림 표 (일반 오브)
    pub init_table: RollTable,
    pub max_steps: u32,
    pub max_cost: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct SimResult {
    pub iterations: u32,
    pub success_rate: f64,
    pub cost_mean: f64,
    pub cost_p50: f64,
    pub cost_p90: f64,
    pub steps_mean: f64,
    /// 예산 상한에 걸려 멈춘 비율
    pub budget_stop_rate: f64,
    /// 첫 반복 단계 1회의 목표 적중 확률 (해석적)
    pub first_step_hit: f64,
    pub elapsed_ms: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct Trial {
    pub success: bool,
    pub cost: f64,
}

fn run_trial<R: Rng>(p: &PathSim, start: &SimState, target: &Target, rng: &mut R) -> (Trial, u32, bool) {
    let mut s = start.clone();
    let mut cost = 0.0;
    for (a, c) in &p.init {
        cost += c;
        match a {
            InitAction::ToMagic { add } => {
                s.rarity = SimRarity::Magic;
                for _ in 0..*add {
                    p.init_table.roll_add(&mut s, None, target, rng);
                }
            }
            InitAction::ToRare { add } => {
                s.rarity = SimRarity::Rare;
                for _ in 0..*add {
                    p.init_table.roll_add(&mut s, None, target, rng);
                }
            }
            InitAction::Essence { pool_idx, tier_num } => {
                s.rarity = SimRarity::Rare;
                let pm = p.init_table.entries.iter().find(|e| e.pool_idx == *pool_idx);
                if let Some(e) = pm {
                    // 같은 그룹 옵션이 있으면 에센스가 대체한다고 보고 제거
                    s.mods.retain(|m| !m.group_ids.iter().any(|g| e.group_ids.contains(g)));
                    let affix = e.affix;
                    if s.open(affix) == 0 {
                        remove_random(&mut s, Some(affix), rng);
                    }
                    s.mods.push(SimMod {
                        pool_idx: Some(*pool_idx),
                        affix,
                        group_ids: e.group_ids.clone(),
                        tier_num: Some(*tier_num),
                        fractured: false,
                        good: target.is_good(*pool_idx, *tier_num, affix),
                    });
                }
            }
            InitAction::Augment => {
                p.init_table.roll_add(&mut s, None, target, rng);
            }
        }
    }
    let mut steps = 0;
    let mut budget_stop = false;
    while steps < p.max_steps {
        if target.satisfied(&s) {
            break;
        }
        if cost + p.step_cost > p.max_cost {
            budget_stop = true;
            break;
        }
        match p.kind {
            PathKind::SlamToFull => {
                let open = match p.force_affix {
                    Some(a) => s.open(a),
                    None => s.open(Affix::Prefix) + s.open(Affix::Suffix),
                };
                if open == 0 {
                    break;
                }
                cost += p.step_cost;
                for _ in 0..p.adds_per_step.max(1) {
                    p.table.roll_add(&mut s, p.force_affix, target, rng);
                }
            }
            PathKind::SlamAnnulLoop => {
                let open = match p.force_affix {
                    Some(a) => s.open(a),
                    None => s.open(Affix::Prefix) + s.open(Affix::Suffix),
                };
                if open > 0 {
                    cost += p.step_cost;
                    for _ in 0..p.adds_per_step.max(1) {
                        p.table.roll_add(&mut s, p.force_affix, target, rng);
                    }
                } else {
                    if cost + p.annul_cost > p.max_cost {
                        budget_stop = true;
                        break;
                    }
                    cost += p.annul_cost;
                    if !remove_random(&mut s, p.annul_force.or(p.force_affix), rng) {
                        break;
                    }
                }
            }
            PathKind::ChaosSpam => {
                cost += p.step_cost;
                if !remove_random(&mut s, None, rng) {
                    break;
                }
                p.table.roll_add(&mut s, None, target, rng);
            }
        }
        steps += 1;
    }
    (Trial { success: target.satisfied(&s), cost }, steps, budget_stop)
}

/// ② 몬테카를로. seed 고정 → 같은 입력이면 같은 결과
pub fn simulate(p: &PathSim, start: &SimState, target: &Target, iterations: u32, seed: u64) -> (SimResult, Vec<Trial>) {
    let t0 = Instant::now();
    let n = iterations.max(1) as usize;
    let chunk = 1000usize;
    let chunks = n.div_ceil(chunk);
    let results: Vec<(Trial, u32, bool)> = (0..chunks)
        .into_par_iter()
        .flat_map_iter(|c| {
            let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed ^ (c as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let count = chunk.min(n - c * chunk);
            (0..count).map(move |_| run_trial(p, start, target, &mut rng)).collect::<Vec<_>>()
        })
        .collect();
    let trials: Vec<Trial> = results.iter().map(|r| r.0).collect();
    let mut costs: Vec<f64> = trials.iter().map(|t| t.cost).collect();
    costs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let nn = trials.len() as f64;
    let first_force = p.force_affix;
    let res = SimResult {
        iterations: trials.len() as u32,
        success_rate: trials.iter().filter(|t| t.success).count() as f64 / nn,
        cost_mean: costs.iter().sum::<f64>() / nn,
        cost_p50: crate::trade::stats::percentile(&costs, 0.5),
        cost_p90: crate::trade::stats::percentile(&costs, 0.9),
        steps_mean: results.iter().map(|r| r.1 as f64).sum::<f64>() / nn,
        budget_stop_rate: results.iter().filter(|r| r.2).count() as f64 / nn,
        first_step_hit: if p.init.is_empty() { p.table.p_hit(start, first_force, target) } else { 0.0 },
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
    };
    (res, trials)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::pool::{PoolMod, Tier};

    /// 손으로 계산 가능한 작은 풀: 접두 A(가중치 100), B(300) / 접미 C(400)
    fn tiny_pool() -> ModPool {
        let t = |w| vec![Tier { ilvl: 1, weight: w, values: vec![] }];
        ModPool {
            base_id: "x".into(),
            mods: vec![
                PoolMod { mod_id: "A".into(), affix: Affix::Prefix, groups: vec!["gA".into()], tags: vec![], name: "A".into(), name_ko: None, tiers: t(100) },
                PoolMod { mod_id: "B".into(), affix: Affix::Prefix, groups: vec!["gB".into()], tags: vec![], name: "B".into(), name_ko: None, tiers: t(300) },
                PoolMod { mod_id: "C".into(), affix: Affix::Suffix, groups: vec!["gC".into()], tags: vec![], name: "C".into(), name_ko: None, tiers: t(400) },
            ],
        }
    }

    fn empty_rare() -> SimState {
        SimState { rarity: SimRarity::Rare, mods: vec![], rare_limits: (3, 3) }
    }

    #[test]
    fn single_exalt_probability_matches_hand_calc() {
        let pool = tiny_pool();
        let g = group_index(&pool);
        let table = RollTable::build(&pool, &g, 82, 0);
        let target = Target { desired: [(0usize, 1u32)].into_iter().collect(), required: 1, affix: None };
        // A = 100 / (100+300+400) = 0.125
        assert!((table.p_hit(&empty_rare(), None, &target) - 0.125).abs() < 1e-12);
        // 접두만 (Sinistral Omen): 100/400 = 0.25
        assert!((table.p_hit(&empty_rare(), Some(Affix::Prefix), &target) - 0.25).abs() < 1e-12);
        // B 가 이미 있으면 (같은 모드는 다시 안 붙음)
        let mut s = empty_rare();
        s.mods.push(SimMod { pool_idx: Some(1), affix: Affix::Prefix, group_ids: vec![g["gB"]], tier_num: Some(1), fractured: false, good: false });
        // B 가 있으면 A = 100/(100+400) = 0.2
        assert!((table.p_hit(&s, None, &target) - 0.2).abs() < 1e-12);
    }

    #[test]
    fn monte_carlo_converges_to_analytic() {
        let pool = tiny_pool();
        let g = group_index(&pool);
        let table = RollTable::build(&pool, &g, 82, 0);
        let target = Target { desired: [(0usize, 1u32)].into_iter().collect(), required: 1, affix: None };
        let path = PathSim {
            kind: PathKind::SlamToFull,
            init: vec![],
            step_cost: 1.0,
            table: table.clone(),
            force_affix: None,
            adds_per_step: 1,
            annul_cost: 0.0,
            annul_force: None,
            init_table: table.clone(),
            max_steps: 1,
            max_cost: 1e9,
        };
        let (r, trials) = simulate(&path, &empty_rare(), &target, 20000, 42);
        assert_eq!(trials.len(), 20000);
        assert!((r.success_rate - 0.125).abs() < 0.01, "{}", r.success_rate);
        assert!((r.cost_mean - 1.0).abs() < 1e-9);
        // 재현성
        let (r2, _) = simulate(&path, &empty_rare(), &target, 20000, 42);
        assert_eq!(r.success_rate, r2.success_rate);
    }

    #[test]
    fn slam_to_full_two_prefix_slots() {
        // 접두 2칸만 열려 있고 접미는 꽉 찬 상태에서 A 를 얻을 확률:
        // 첫 굴림 접두 A 1/2(=100/(100+300+0)... 접미 닫힘 → A 0.25, B 0.75), B 가 붙으면 다음 A 확률 1 → 0.25 + 0.75 = 1.0
        let pool = tiny_pool();
        let g = group_index(&pool);
        let table = RollTable::build(&pool, &g, 82, 0);
        let target = Target { desired: [(0usize, 1u32)].into_iter().collect(), required: 1, affix: None };
        let mut s = empty_rare();
        s.rare_limits = (2, 1);
        s.mods.push(SimMod { pool_idx: Some(2), affix: Affix::Suffix, group_ids: vec![g["gC"]], tier_num: Some(1), fractured: false, good: false });
        let path = PathSim {
            kind: PathKind::SlamToFull,
            init: vec![],
            step_cost: 1.0,
            table: table.clone(),
            force_affix: None,
            adds_per_step: 1,
            annul_cost: 0.0,
            annul_force: None,
            init_table: table.clone(),
            max_steps: 10,
            max_cost: 1e9,
        };
        let (r, _) = simulate(&path, &s, &target, 5000, 1);
        assert!((r.success_rate - 1.0).abs() < 1e-9);
        // 기대 비용 = 1 + 0.75 = 1.75
        assert!((r.cost_mean - 1.75).abs() < 0.05, "{}", r.cost_mean);
    }

    #[test]
    fn twenty_thousand_runs_are_fast_enough() {
        // 실제 데이터 풀로 성능 확인 (release 목표 200ms, debug 빌드는 여유 있게)
        let coe = &*crate::craft::pool::tests::COE;
        let bid = coe.base_id_for("Rider Bow").unwrap();
        let pool = coe.pool_for(bid);
        let g = group_index(&pool);
        let table = RollTable::build(&pool, &g, 82, 0);
        let desired: HashMap<usize, u32> = (0..pool.mods.len()).filter(|i| pool.mods[*i].affix == Affix::Prefix).map(|i| (i, 2)).collect();
        let target = Target { desired, required: 1, affix: None };
        let path = PathSim {
            kind: PathKind::SlamAnnulLoop,
            init: vec![],
            step_cost: 1.0,
            table: table.clone(),
            force_affix: None,
            adds_per_step: 1,
            annul_cost: 30.0,
            annul_force: None,
            init_table: table,
            max_steps: 30,
            max_cost: 500.0,
        };
        let (r, _) = simulate(&path, &empty_rare(), &target, 20000, 7);
        assert!(r.success_rate > 0.0 && r.success_rate <= 1.0);
        let limit = if cfg!(debug_assertions) { 5000.0 } else { 200.0 };
        assert!(r.elapsed_ms < limit, "{}ms", r.elapsed_ms);
    }
}
