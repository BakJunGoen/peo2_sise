//! trade2 HTTP 클라이언트: 요청 제한기(엔드포인트 그룹별) + 429/Retry-After 처리
//! 제한에 걸리면 자동 재시도하지 않고 남은 대기 시간을 돌려준다 (§F2).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

use serde::Deserialize;
use serde_json::Value;
use thiserror::Error;

use super::league::LeagueInfo;
use super::ratelimit::RateLimiter;
use super::stats::Listing;

#[derive(Debug, Error)]
pub enum TradeError {
    #[error("요청 제한: {wait_secs}초 후 다시 시도")]
    RateLimited { wait_secs: u64 },
    #[error("오프라인 모드")]
    Offline,
    #[error("거래소 오류: {0}")]
    Http(String),
    #[error("응답 형식 오류: {0}")]
    Format(String),
}

pub struct TradeClient {
    http: reqwest::Client,
    limiters: Mutex<HashMap<String, RateLimiter>>,
    fallback_rule: String,
}

#[derive(Debug, Deserialize)]
pub struct SearchResponse {
    pub id: String,
    #[serde(default)]
    pub result: Vec<String>,
    #[serde(default)]
    pub total: u32,
}

impl TradeClient {
    pub fn new(http: reqwest::Client, fallback_rule: &str) -> TradeClient {
        TradeClient { http, limiters: Mutex::new(HashMap::new()), fallback_rule: fallback_rule.to_string() }
    }

    fn key(host: &str, group: &str) -> String {
        format!("{host}|{group}")
    }

    /// 지금 요청 가능한가 (불가능하면 대기 초)
    pub fn wait_secs(&self, host: &str, group: &str) -> u64 {
        let mut l = self.limiters.lock().unwrap();
        let rl = l.entry(Self::key(host, group)).or_insert_with(|| RateLimiter::new(&self.fallback_rule));
        let w = rl.wait_time(Instant::now());
        if w.is_zero() {
            0
        } else {
            w.as_secs().max(1)
        }
    }

    async fn send(&self, host: &str, group: &str, req: reqwest::RequestBuilder) -> Result<Value, TradeError> {
        if crate::net::is_offline() {
            return Err(TradeError::Offline);
        }
        let wait = self.wait_secs(host, group);
        if wait > 0 {
            return Err(TradeError::RateLimited { wait_secs: wait });
        }
        {
            let mut l = self.limiters.lock().unwrap();
            if let Some(rl) = l.get_mut(&Self::key(host, group)) {
                rl.record(Instant::now());
            }
        }
        let res = req.send().await.map_err(|e| TradeError::Http(e.to_string()))?;
        let status = res.status();
        let headers: HashMap<String, String> = res
            .headers()
            .iter()
            .filter_map(|(k, v)| v.to_str().ok().map(|s| (k.as_str().to_ascii_lowercase(), s.to_string())))
            .collect();
        {
            let mut l = self.limiters.lock().unwrap();
            if let Some(rl) = l.get_mut(&Self::key(host, group)) {
                rl.update_from_headers(&headers, Instant::now());
                if status.as_u16() == 429 && !headers.contains_key("retry-after") {
                    rl.block_for(60, Instant::now());
                }
            }
        }
        if status.as_u16() == 429 {
            let wait = headers.get("retry-after").and_then(|s| s.parse().ok()).unwrap_or(60);
            return Err(TradeError::RateLimited { wait_secs: wait });
        }
        let text = res.text().await.map_err(|e| TradeError::Http(e.to_string()))?;
        if !status.is_success() {
            let msg = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v["error"]["message"].as_str().map(String::from))
                .unwrap_or_else(|| text.chars().take(200).collect());
            return Err(TradeError::Http(format!("HTTP {status}: {msg}")));
        }
        serde_json::from_str(&text).map_err(|e| TradeError::Format(e.to_string()))
    }

    pub async fn leagues(&self, host: &str, path: &str, realm: &str) -> Result<Vec<LeagueInfo>, TradeError> {
        let v = self.send(host, "data", self.http.get(format!("{host}{path}"))).await?;
        let arr = v["result"].as_array().ok_or_else(|| TradeError::Format("result 없음".into()))?;
        Ok(arr
            .iter()
            .filter(|l| l["realm"].as_str().map(|r| r == realm).unwrap_or(true))
            .filter_map(|l| {
                let id = l["id"].as_str()?.to_string();
                Some(LeagueInfo { name: l["text"].as_str().unwrap_or(&id).to_string(), id })
            })
            .collect())
    }

    pub async fn search(&self, host: &str, path_tpl: &str, league: &str, query: &Value) -> Result<SearchResponse, TradeError> {
        let url = format!("{host}{}", path_tpl.replace("{league}", &urlencoding::encode(league)));
        let v = self.send(host, "search", self.http.post(url).json(query)).await?;
        serde_json::from_value(v).map_err(|e| TradeError::Format(e.to_string()))
    }

    /// ids 를 batch 크기로 나눠 fetch (최대 max 건)
    pub async fn fetch(&self, host: &str, path_tpl: &str, ids: &[String], query_id: &str, batch: usize, max: usize) -> Result<Vec<Listing>, TradeError> {
        let mut out = vec![];
        for chunk in ids.iter().take(max).collect::<Vec<_>>().chunks(batch.max(1)) {
            let joined = chunk.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(",");
            let url = format!("{host}{}", path_tpl.replace("{ids}", &joined).replace("{query_id}", query_id));
            let v = self.send(host, "fetch", self.http.get(url)).await?;
            out.extend(parse_fetch(&v));
        }
        Ok(out)
    }
}

/// fetch 응답 → Listing (환산 전)
pub fn parse_fetch(v: &Value) -> Vec<Listing> {
    v["result"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|r| {
                    let price = &r["listing"]["price"];
                    let amount = price["amount"].as_f64()?;
                    let currency = price["currency"].as_str()?.to_string();
                    let account = r["listing"]["account"]["name"].as_str().unwrap_or("").to_string();
                    Some(Listing { amount, currency, price_ex: None, account })
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_fetch() {
        let v = json!({"result": [
            {"id": "a", "listing": {"price": {"amount": 3, "currency": "divine"}, "account": {"name": "x"}}},
            {"id": "b", "listing": {"price": null, "account": {"name": "y"}}}
        ]});
        let l = parse_fetch(&v);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].currency, "divine");
    }
}
