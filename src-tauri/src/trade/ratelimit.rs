//! 거래소 요청 제한기 (§F2 요청 제한)
//!
//! 응답 헤더 `X-Rate-Limit-Rules`, `X-Rate-Limit-<rule>`, `X-Rate-Limit-<rule>-State`, `Retry-After` 를 읽어
//! **동적으로** 맞춘다. 헤더를 못 읽었을 때만 시즌 설정의 `fallback_rate_limit` ("요청수:초:페널티초") 를 쓴다.
//!
//! 헤더 형식 (GGG): `X-Rate-Limit-Ip: 8:10:60,15:60:120,60:300:1800`
//!                  `X-Rate-Limit-Ip-State: 1:10:0,1:60:0,1:300:0`

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rule {
    pub max_hits: u32,
    pub period_secs: u64,
    pub penalty_secs: u64,
}

/// "8:10:60" → Rule
pub fn parse_rule_triplet(s: &str) -> Option<Rule> {
    let p: Vec<&str> = s.trim().split(':').collect();
    if p.len() != 3 {
        return None;
    }
    Some(Rule { max_hits: p[0].parse().ok()?, period_secs: p[1].parse().ok()?, penalty_secs: p[2].parse().ok()? })
}

/// "8:10:60,15:60:120" → [Rule]
pub fn parse_rules(s: &str) -> Vec<Rule> {
    s.split(',').filter_map(parse_rule_triplet).collect()
}

/// State 헤더: "1:10:0" = (현재 횟수, 기간, 남은 제재 초)
pub fn parse_states(s: &str) -> Vec<(u32, u64, u64)> {
    s.split(',')
        .filter_map(|t| {
            let p: Vec<&str> = t.trim().split(':').collect();
            if p.len() != 3 {
                return None;
            }
            Some((p[0].parse().ok()?, p[1].parse().ok()?, p[2].parse().ok()?))
        })
        .collect()
}

#[derive(Debug)]
struct Window {
    rule: Rule,
    hits: VecDeque<Instant>,
}

/// 엔드포인트 그룹(search / fetch / data …)마다 하나씩 둔다.
#[derive(Debug)]
pub struct RateLimiter {
    windows: Vec<Window>,
    blocked_until: Option<Instant>,
    /// 서버 헤더로 규칙을 받은 적이 있는가
    pub from_server: bool,
}

impl RateLimiter {
    pub fn new(fallback: &str) -> RateLimiter {
        let rules = parse_rule_triplet(fallback).map(|r| vec![r]).unwrap_or_else(|| {
            vec![Rule { max_hits: 5, period_secs: 10, penalty_secs: 60 }]
        });
        RateLimiter {
            windows: rules.into_iter().map(|rule| Window { rule, hits: VecDeque::new() }).collect(),
            blocked_until: None,
            from_server: false,
        }
    }

    fn prune(&mut self, now: Instant) {
        for w in &mut self.windows {
            let period = Duration::from_secs(w.rule.period_secs);
            while let Some(&t) = w.hits.front() {
                if now.duration_since(t) >= period {
                    w.hits.pop_front();
                } else {
                    break;
                }
            }
        }
    }

    /// 지금 요청하면 몇 초 기다려야 하는가 (0 이면 바로 가능)
    pub fn wait_time(&mut self, now: Instant) -> Duration {
        self.prune(now);
        let mut wait = Duration::ZERO;
        if let Some(b) = self.blocked_until {
            if b > now {
                wait = b - now;
            } else {
                self.blocked_until = None;
            }
        }
        for w in &self.windows {
            // 안전 여유: 한도보다 1 적게 쓴다 (다른 앱/브라우저와 같이 쓸 때 대비)
            let cap = w.rule.max_hits.saturating_sub(1).max(1) as usize;
            if w.hits.len() >= cap {
                if let Some(&oldest) = w.hits.front() {
                    let free_at = oldest + Duration::from_secs(w.rule.period_secs);
                    if free_at > now {
                        wait = wait.max(free_at - now);
                    }
                }
            }
        }
        wait
    }

    pub fn record(&mut self, now: Instant) {
        for w in &mut self.windows {
            w.hits.push_back(now);
        }
    }

    /// 응답 헤더 반영. 헤더 이름은 소문자로 넘긴다.
    pub fn update_from_headers(&mut self, headers: &HashMap<String, String>, now: Instant) {
        if let Some(rules_hdr) = headers.get("x-rate-limit-rules") {
            let mut new_windows: Vec<Window> = vec![];
            for rule_name in rules_hdr.split(',').map(|s| s.trim().to_ascii_lowercase()) {
                let Some(r) = headers.get(&format!("x-rate-limit-{rule_name}")) else { continue };
                let states = headers.get(&format!("x-rate-limit-{rule_name}-state")).map(|s| parse_states(s)).unwrap_or_default();
                for rule in parse_rules(r) {
                    let mut hits = VecDeque::new();
                    if let Some(&(cur, _, restricted)) = states.iter().find(|(_, p, _)| *p == rule.period_secs) {
                        // 서버가 센 현재 횟수만큼 지금 시각으로 채운다 (보수적)
                        for _ in 0..cur {
                            hits.push_back(now);
                        }
                        if restricted > 0 {
                            let until = now + Duration::from_secs(restricted);
                            self.blocked_until = Some(self.blocked_until.map_or(until, |b| b.max(until)));
                        }
                    }
                    new_windows.push(Window { rule, hits });
                }
            }
            if !new_windows.is_empty() {
                self.windows = new_windows;
                self.from_server = true;
            }
        }
        if let Some(ra) = headers.get("retry-after").and_then(|s| s.trim().parse::<u64>().ok()) {
            let until = now + Duration::from_secs(ra);
            self.blocked_until = Some(self.blocked_until.map_or(until, |b| b.max(until)));
        }
    }

    pub fn block_for(&mut self, secs: u64, now: Instant) {
        let until = now + Duration::from_secs(secs);
        self.blocked_until = Some(self.blocked_until.map_or(until, |b| b.max(until)));
    }

    pub fn rules(&self) -> Vec<Rule> {
        self.windows.iter().map(|w| w.rule).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_triplets() {
        assert_eq!(parse_rule_triplet("5:10:60"), Some(Rule { max_hits: 5, period_secs: 10, penalty_secs: 60 }));
        assert_eq!(parse_rule_triplet("x"), None);
        assert_eq!(parse_rules("8:10:60,15:60:120").len(), 2);
    }

    #[test]
    fn waits_when_full() {
        let mut rl = RateLimiter::new("3:10:60");
        let t0 = Instant::now();
        assert_eq!(rl.wait_time(t0), Duration::ZERO);
        rl.record(t0);
        rl.record(t0);
        // 한도 3 - 여유 1 = 2 → 세 번째는 대기
        assert!(rl.wait_time(t0) > Duration::from_secs(9));
        assert_eq!(rl.wait_time(t0 + Duration::from_secs(11)), Duration::ZERO);
    }

    #[test]
    fn adopts_server_rules_and_retry_after() {
        let mut rl = RateLimiter::new("5:10:60");
        let now = Instant::now();
        let mut h = HashMap::new();
        h.insert("x-rate-limit-rules".into(), "Ip".into());
        h.insert("x-rate-limit-ip".into(), "8:10:60,15:60:120".into());
        h.insert("x-rate-limit-ip-state".into(), "7:10:0,3:60:0".into());
        rl.update_from_headers(&h, now);
        assert!(rl.from_server);
        assert_eq!(rl.rules().len(), 2);
        // 7/8 사용 → 여유 1 고려하면 대기
        assert!(rl.wait_time(now) > Duration::ZERO);

        let mut h2 = HashMap::new();
        h2.insert("retry-after".into(), "30".into());
        let mut rl2 = RateLimiter::new("5:10:60");
        rl2.update_from_headers(&h2, now);
        assert!(rl2.wait_time(now) >= Duration::from_secs(29));
    }
}
