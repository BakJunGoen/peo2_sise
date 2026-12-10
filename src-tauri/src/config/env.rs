//! 환경변수 오버라이드 (우선순위 1, §17.2).
//!
//! - `PO2N__<섹션>__<키>` 형식. 중첩 키는 `__` 로 구분하고 대소문자는 무시한다 (소문자로 정규화).
//! - 빈 값은 무시한다.
//! - `.env` 는 debug 빌드에서만 읽는다 (`dotenvy`).
//! - 값은 시즌 설정에서 같은 키의 기존 타입(숫자/불리언/배열/문자열)에 맞춰 변환한다.
//!   (figment 의 단순 문자열 파싱 대신 "타입 인지 변환"을 쓰는 이유: `trade_id = "123"` 처럼
//!   숫자처럼 보이는 문자열 값을 숫자로 잘못 바꾸지 않기 위해서)

use serde_json::{Map, Value};

use super::constants::ENV_OVERRIDE_PREFIX;

/// debug 빌드면 `.env` 를 읽는다. (이미 설정된 OS 환경변수는 덮어쓰지 않는다)
pub fn load_dotenv() {
    #[cfg(debug_assertions)]
    {
        // 현재 폴더와 상위 폴더를 차례로 찾는다 (tauri dev 는 src-tauri 에서 실행됨)
        let _ = dotenvy::dotenv();
        if let Ok(cwd) = std::env::current_dir() {
            if let Some(parent) = cwd.parent() {
                let _ = dotenvy::from_path(parent.join(".env"));
            }
        }
    }
}

/// 환경변수 하나 (경로 + 원문 값)
#[derive(Debug, Clone, PartialEq)]
pub struct EnvOverride {
    pub var: String,
    pub path: Vec<String>,
    pub raw: String,
}

/// 주어진 (이름, 값) 목록에서 PO2N__ 오버라이드를 뽑는다. 빈 값은 건너뛴다.
pub fn collect_overrides<I: IntoIterator<Item = (String, String)>>(vars: I) -> Vec<EnvOverride> {
    let mut out: Vec<EnvOverride> = vars
        .into_iter()
        .filter_map(|(k, v)| {
            let upper = k.to_ascii_uppercase();
            let rest = upper.strip_prefix(ENV_OVERRIDE_PREFIX)?;
            if v.trim().is_empty() {
                return None;
            }
            let path: Vec<String> = rest
                .split("__")
                .filter(|p| !p.is_empty())
                .map(|p| p.to_ascii_lowercase())
                .collect();
            if path.is_empty() {
                return None;
            }
            Some(EnvOverride { var: k, path, raw: v })
        })
        .collect();
    out.sort_by(|a, b| a.var.cmp(&b.var));
    out
}

pub fn collect_process_overrides() -> Vec<EnvOverride> {
    collect_overrides(std::env::vars())
}

/// 기존 값의 타입에 맞춰 문자열을 JSON 값으로 바꾼다.
pub fn coerce(raw: &str, existing: Option<&Value>) -> Value {
    let t = raw.trim();
    match existing {
        Some(Value::Bool(_)) => match t.to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Value::Bool(true),
            "0" | "false" | "no" | "off" => Value::Bool(false),
            _ => Value::String(t.to_string()),
        },
        Some(Value::Number(n)) => {
            if n.is_f64() {
                t.parse::<f64>().ok().and_then(serde_json::Number::from_f64).map(Value::Number)
            } else {
                t.parse::<i64>()
                    .map(|i| Value::Number(i.into()))
                    .ok()
                    .or_else(|| t.parse::<f64>().ok().and_then(serde_json::Number::from_f64).map(Value::Number))
            }
            .unwrap_or_else(|| Value::String(t.to_string()))
        }
        Some(Value::Array(_)) => parse_list(t),
        Some(Value::String(_)) => {
            // 문자열 자리에 배열(JSON)을 넣는 경우 (예: economy.types = "TBD" → ["Currency", ...])
            if t.starts_with('[') {
                serde_json::from_str::<Value>(t).unwrap_or_else(|_| Value::String(t.to_string()))
            } else {
                Value::String(t.to_string())
            }
        }
        Some(Value::Object(_)) => serde_json::from_str::<Value>(t).unwrap_or_else(|_| Value::String(t.to_string())),
        _ => guess(t),
    }
}

fn parse_list(t: &str) -> Value {
    if t.starts_with('[') {
        if let Ok(v) = serde_json::from_str::<Value>(t) {
            return v;
        }
    }
    Value::Array(
        t.split(',')
            .map(|x| x.trim())
            .filter(|x| !x.is_empty())
            .map(|x| Value::String(x.to_string()))
            .collect(),
    )
}

fn guess(t: &str) -> Value {
    if let Ok(b) = t.parse::<bool>() {
        return Value::Bool(b);
    }
    if let Ok(i) = t.parse::<i64>() {
        return Value::Number(i.into());
    }
    if let Ok(f) = t.parse::<f64>() {
        if let Some(n) = serde_json::Number::from_f64(f) {
            return Value::Number(n);
        }
    }
    if t.starts_with('[') || t.starts_with('{') {
        if let Ok(v) = serde_json::from_str::<Value>(t) {
            return v;
        }
    }
    Value::String(t.to_string())
}

/// JSON 트리에 오버라이드를 적용한다. 적용한 키 목록(점 표기)을 돌려준다.
pub fn apply_overrides(root: &mut Value, overrides: &[EnvOverride]) -> Vec<String> {
    let mut applied = vec![];
    for ov in overrides {
        let existing = get_path(root, &ov.path).cloned();
        let val = coerce(&ov.raw, existing.as_ref());
        set_path(root, &ov.path, val);
        applied.push(ov.path.join("."));
    }
    applied
}

pub fn get_path<'a>(root: &'a Value, path: &[String]) -> Option<&'a Value> {
    let mut cur = root;
    for p in path {
        cur = cur.as_object()?.get(p)?;
    }
    Some(cur)
}

pub fn set_path(root: &mut Value, path: &[String], val: Value) {
    let mut cur = root;
    for (i, p) in path.iter().enumerate() {
        if !cur.is_object() {
            *cur = Value::Object(Map::new());
        }
        let obj = cur.as_object_mut().unwrap();
        if i == path.len() - 1 {
            obj.insert(p.clone(), val);
            return;
        }
        cur = obj.entry(p.clone()).or_insert_with(|| Value::Object(Map::new()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn collects_only_prefixed_non_empty() {
        let v = collect_overrides(vec![
            ("PO2N__TRADE__LIMITS__MAX_REQUESTS_PER_CHECK".into(), "2".into()),
            ("PO2N__LEAGUE__TRADE_ID".into(), "".into()),
            ("PO2N_SEASON".into(), "poe2-1.0".into()),
            ("OTHER".into(), "x".into()),
        ]);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].path, vec!["trade", "limits", "max_requests_per_check"]);
    }

    #[test]
    fn coerces_by_existing_type() {
        let mut root = json!({
            "trade": {"limits": {"max_requests_per_check": 3}},
            "league": {"trade_id": "TBD"},
            "llm": {"enabled": true, "args": ["acp"]},
            "price_check": {"stat_min_ratio": 0.85},
            "economy": {"types": "TBD"}
        });
        let ovs = collect_overrides(vec![
            ("PO2N__TRADE__LIMITS__MAX_REQUESTS_PER_CHECK".into(), "2".into()),
            ("PO2N__LEAGUE__TRADE_ID".into(), "12345".into()),
            ("PO2N__LLM__ENABLED".into(), "false".into()),
            ("PO2N__LLM__ARGS".into(), "acp, --login".into()),
            ("PO2N__PRICE_CHECK__STAT_MIN_RATIO".into(), "0.9".into()),
            ("PO2N__ECONOMY__TYPES".into(), "[\"Currency\",\"Omens\"]".into()),
        ]);
        let applied = apply_overrides(&mut root, &ovs);
        assert_eq!(applied.len(), 6);
        assert_eq!(root["trade"]["limits"]["max_requests_per_check"], json!(2));
        assert_eq!(root["league"]["trade_id"], json!("12345"));
        assert_eq!(root["llm"]["enabled"], json!(false));
        assert_eq!(root["llm"]["args"], json!(["acp", "--login"]));
        assert_eq!(root["price_check"]["stat_min_ratio"], json!(0.9));
        assert_eq!(root["economy"]["types"], json!(["Currency", "Omens"]));
    }
}
