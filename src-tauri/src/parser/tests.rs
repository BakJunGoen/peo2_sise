//! 파서 골든 테스트 (§8.4, M1 완료 기준: 샘플 95% 이상 정확 파싱 — 영어·한국어 각각)
//!
//! `src-tauri/tests/fixtures/{en,ko}/*.txt` 를 파싱해서 같은 폴더 `expected.json` 의 기대값과 부분 비교한다.

use std::path::PathBuf;

use serde_json::{json, Value};

use super::*;
use crate::gamedata::test_support::GAMEDATA;

fn fixtures_dir(lang: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(lang)
}

fn derived(item: &ParsedItem) -> Value {
    let mut v = serde_json::to_value(item).unwrap();
    let o = v.as_object_mut().unwrap();
    let slot: Vec<&ModLine> = item.mods.iter().filter(|m| m.kind.takes_affix_slot()).collect();
    o.insert("_modCount".into(), json!(slot.len()));
    o.insert("_implicitCount".into(), json!(item.mods.iter().filter(|m| m.kind == ModKind::Implicit).count()));
    o.insert("_uniqueCount".into(), json!(item.mods.iter().filter(|m| m.kind == ModKind::Unique).count()));
    o.insert("_runeCount".into(), json!(item.mods.iter().filter(|m| m.kind == ModKind::Rune).count()));
    o.insert("_enchantCount".into(), json!(item.mods.iter().filter(|m| m.kind == ModKind::Enchant).count()));
    o.insert("_tiers".into(), json!(slot.iter().map(|m| m.tier).collect::<Vec<_>>()));
    let ids: Vec<String> = item.mods.iter().flat_map(|m| m.stats.iter().filter_map(|s| s.trade_id.clone())).collect();
    o.insert("_tradeIds".into(), json!(ids));
    v
}

/// expected 가 actual 의 부분집합인지. 숫자는 1e-6 오차 허용. _tradeIds 는 포함 관계.
fn subset(path: &str, expected: &Value, actual: &Value, errs: &mut Vec<String>) {
    match (expected, actual) {
        (Value::Object(e), Value::Object(a)) => {
            for (k, ev) in e {
                if k.starts_with("_comment") {
                    continue;
                }
                let av = a.get(k).unwrap_or(&Value::Null);
                let p = format!("{path}.{k}");
                if k == "_tradeIds" {
                    for id in ev.as_array().unwrap() {
                        if !av.as_array().map(|x| x.contains(id)).unwrap_or(false) {
                            errs.push(format!("{p}: {id} 없음 (실제 {av})"));
                        }
                    }
                    continue;
                }
                subset(&p, ev, av, errs);
            }
        }
        (Value::Number(e), Value::Number(a)) => {
            if (e.as_f64().unwrap() - a.as_f64().unwrap()).abs() > 1e-6 {
                errs.push(format!("{path}: 기대 {e}, 실제 {a}"));
            }
        }
        (e, a) => {
            if e != a {
                errs.push(format!("{path}: 기대 {e}, 실제 {a}"));
            }
        }
    }
}

struct Report {
    total: usize,
    passed: usize,
    stat_lines: usize,
    stat_matched: usize,
    failures: Vec<String>,
}

fn run_lang(lang: &str) -> Report {
    let dir = fixtures_dir(lang);
    let expected: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("expected.json")).unwrap()).unwrap();
    let mut rep = Report { total: 0, passed: 0, stat_lines: 0, stat_matched: 0, failures: vec![] };
    for (name, exp) in expected.as_object().unwrap() {
        if name.starts_with('_') {
            continue;
        }
        rep.total += 1;
        let text = std::fs::read_to_string(dir.join(format!("{name}.txt"))).unwrap_or_else(|_| panic!("{name}.txt 없음"));
        let item = match parse(&GAMEDATA, &text) {
            Ok(i) => i,
            Err(e) => {
                rep.failures.push(format!("[{name}] 파싱 실패: {e}"));
                continue;
            }
        };
        for m in &item.mods {
            for s in &m.stats {
                rep.stat_lines += 1;
                if s.trade_id.is_some() {
                    rep.stat_matched += 1;
                }
            }
        }
        let actual = derived(&item);
        let mut errs = vec![];
        subset(name, exp, &actual, &mut errs);
        if errs.is_empty() {
            rep.passed += 1;
        } else {
            rep.failures.push(format!("[{name}]\n  {}", errs.join("\n  ")));
        }
    }
    rep
}

fn assert_report(lang: &str, rep: Report) {
    let pass_rate = rep.passed as f64 / rep.total.max(1) as f64;
    let match_rate = rep.stat_matched as f64 / rep.stat_lines.max(1) as f64;
    eprintln!(
        "[{lang}] 골든 {}/{} 통과 ({:.1}%), 옵션 줄 사전 매칭 {}/{} ({:.1}%)",
        rep.passed,
        rep.total,
        pass_rate * 100.0,
        rep.stat_matched,
        rep.stat_lines,
        match_rate * 100.0
    );
    for f in &rep.failures {
        eprintln!("{f}");
    }
    assert!(pass_rate >= 0.95, "[{lang}] 골든 테스트 통과율 95% 미만:\n{}", rep.failures.join("\n"));
    assert!(match_rate >= 0.95, "[{lang}] 옵션 줄 사전 매칭률 95% 미만 ({match_rate:.3})");
}

#[test]
fn golden_en() {
    assert_report("en", run_lang("en"));
}

#[test]
fn golden_ko() {
    assert_report("ko", run_lang("ko"));
}

#[test]
fn rejects_non_items() {
    assert_eq!(parse(&GAMEDATA, ""), Err(ParseError::Empty));
    assert_eq!(parse(&GAMEDATA, "hello world"), Err(ParseError::NotAnItem));
}

#[test]
fn advanced_ranges_are_attached() {
    let text = std::fs::read_to_string(fixtures_dir("en").join("RareItem.txt")).unwrap();
    let item = parse(&GAMEDATA, &text).unwrap();
    let light = &item.mods[0];
    assert_eq!(light.generation, Some(Affix::Prefix));
    assert_eq!(light.stats[0].values, vec![5.0, 82.0]);
    assert_eq!(light.stats[0].ranges, vec![Some((1.0, 5.0)), Some((62.0, 89.0))]);
    assert_eq!(light.stats[0].value, Some(43.5));
    // 하이브리드 접미: 한 머리줄에 2줄
    let suffix = item.mods.iter().find(|m| m.generation == Some(Affix::Suffix)).unwrap();
    assert_eq!(suffix.stats.len(), 2);
}

#[test]
fn hash_is_stable_and_ignores_note() {
    let a = parse(&GAMEDATA, "Item Class: Rings\nRarity: Normal\nIron Ring\n--------\nItem Level: 10\n").unwrap();
    let b = parse(&GAMEDATA, "Item Class: Rings\r\nRarity: Normal\r\nIron Ring\r\n--------\r\nItem Level: 10\r\n--------\r\nNote: ~price 1 exalted\r\n").unwrap();
    assert_eq!(a.hash, b.hash);
    assert_eq!(a.hash.len(), 16);
}
