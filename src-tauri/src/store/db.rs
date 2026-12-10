//! SQLite 캐시 / 기록 (`%APPDATA%/po2nforce/cache.sqlite`)
//! - kv_cache: 거래소 응답·LLM 응답 캐시 (만료 시각 포함)
//! - history : 최근 분석한 아이템 (최근 200개, §11.2)
//! - counters: 하루 LLM 호출 수 등

use std::path::Path;
use std::sync::Mutex;

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::config::constants::HISTORY_LIMIT;

pub struct Db {
    conn: Mutex<Connection>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct HistoryEntry {
    #[ts(type = "number")]
    pub id: i64,
    pub ts: String,
    pub hash: String,
    pub title: String,
    pub summary: String,
    pub raw_text: String,
}

fn now_secs() -> i64 {
    chrono::Utc::now().timestamp()
}

impl Db {
    pub fn open(path: &Path) -> Result<Db> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Db> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Db> {
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS kv_cache (k TEXT PRIMARY KEY, v TEXT NOT NULL, expires_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS history (id INTEGER PRIMARY KEY AUTOINCREMENT, ts TEXT NOT NULL, hash TEXT NOT NULL,
                 title TEXT NOT NULL, summary TEXT NOT NULL, raw_text TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS counters (k TEXT PRIMARY KEY, n INTEGER NOT NULL);",
        )?;
        Ok(Db { conn: Mutex::new(conn) })
    }

    pub fn cache_get(&self, k: &str) -> Option<String> {
        let c = self.conn.lock().ok()?;
        c.query_row("SELECT v FROM kv_cache WHERE k = ?1 AND expires_at > ?2", params![k, now_secs()], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    pub fn cache_put(&self, k: &str, v: &str, ttl_secs: u64) {
        if let Ok(c) = self.conn.lock() {
            let _ = c.execute(
                "INSERT INTO kv_cache (k, v, expires_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(k) DO UPDATE SET v = excluded.v, expires_at = excluded.expires_at",
                params![k, v, now_secs() + ttl_secs as i64],
            );
        }
    }

    pub fn cache_purge_expired(&self) {
        if let Ok(c) = self.conn.lock() {
            let _ = c.execute("DELETE FROM kv_cache WHERE expires_at <= ?1", params![now_secs()]);
        }
    }

    pub fn history_add(&self, hash: &str, title: &str, summary: &str, raw: &str) {
        if let Ok(c) = self.conn.lock() {
            let _ = c.execute("DELETE FROM history WHERE hash = ?1", params![hash]);
            let _ = c.execute(
                "INSERT INTO history (ts, hash, title, summary, raw_text) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![chrono::Utc::now().to_rfc3339(), hash, title, summary, raw],
            );
            let _ = c.execute(
                "DELETE FROM history WHERE id NOT IN (SELECT id FROM history ORDER BY id DESC LIMIT ?1)",
                params![HISTORY_LIMIT as i64],
            );
        }
    }

    pub fn history_list(&self, limit: usize) -> Vec<HistoryEntry> {
        let Ok(c) = self.conn.lock() else { return vec![] };
        let Ok(mut st) = c.prepare("SELECT id, ts, hash, title, summary, raw_text FROM history ORDER BY id DESC LIMIT ?1") else {
            return vec![];
        };
        st.query_map(params![limit as i64], |r| {
            Ok(HistoryEntry { id: r.get(0)?, ts: r.get(1)?, hash: r.get(2)?, title: r.get(3)?, summary: r.get(4)?, raw_text: r.get(5)? })
        })
        .map(|it| it.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
    }

    /// 카운터 증가 후 새 값
    pub fn counter_incr(&self, k: &str) -> i64 {
        let Ok(c) = self.conn.lock() else { return 0 };
        let _ = c.execute("INSERT INTO counters (k, n) VALUES (?1, 1) ON CONFLICT(k) DO UPDATE SET n = n + 1", params![k]);
        c.query_row("SELECT n FROM counters WHERE k = ?1", params![k], |r| r.get(0)).unwrap_or(0)
    }

    pub fn counter_get(&self, k: &str) -> i64 {
        let Ok(c) = self.conn.lock() else { return 0 };
        c.query_row("SELECT n FROM counters WHERE k = ?1", params![k], |r| r.get(0)).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_and_history() {
        let db = Db::open_in_memory().unwrap();
        db.cache_put("a", "1", 60);
        assert_eq!(db.cache_get("a").as_deref(), Some("1"));
        db.cache_put("b", "2", 0);
        assert_eq!(db.cache_get("b"), None);
        for i in 0..(HISTORY_LIMIT + 5) {
            db.history_add(&format!("h{i}"), "t", "s", "r");
        }
        db.history_add("h3", "t", "s", "r");
        let l = db.history_list(1000);
        assert_eq!(l.len(), HISTORY_LIMIT);
        assert_eq!(l[0].hash, "h3");
        assert_eq!(db.counter_incr("x"), 1);
        assert_eq!(db.counter_incr("x"), 2);
    }
}
