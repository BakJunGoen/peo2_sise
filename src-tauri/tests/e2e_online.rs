//! 온라인 종단 테스트 (실제 poe.ninja / 거래소 / Craft of Exile 호출) — 기본은 건너뜀.
//!   cargo test --test e2e_online -- --ignored --nocapture
//! 요청 수를 최소로 유지한다 (리그 목록 2회, 시세 몇 회, 거래소 검색 1~3회).

use std::path::PathBuf;

use po2nforce_lib::services;
use po2nforce_lib::state::AppState;

fn fixture(lang: &str, name: &str) -> String {
    std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(lang).join(format!("{name}.txt"))).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn online_end_to_end() {
    let tmp = tempfile::tempdir().unwrap();
    std::env::set_var("PO2N_DATA_DIR", tmp.path());
    // 1.0 출시 전에는 런칭 리그가 없으므로 Standard 로 고정해 검증
    std::env::set_var("PO2N__LLM__ENABLED", "false");
    let st = AppState::init(None);
    assert!(st.data_errors.read().unwrap().is_empty(), "{:?}", st.data_errors.read().unwrap());

    services::resolve_leagues(&st).await;
    let trade_league = st.trade_league();
    let ninja_league = st.ninja_league();
    eprintln!("trade league = {trade_league}, ninja league = {ninja_league}");
    assert!(!trade_league.is_empty());

    let r = services::refresh_economy(&st, false).await;
    eprintln!("economy: {r:?}");
    assert!(r.ok, "{:?}", r.error);
    let snap = st.snapshot().unwrap();
    eprintln!("1 div = {:?} ex, items = {}", snap.divine_rate(), snap.items.len());
    assert!(snap.divine_rate().unwrap_or(0.0) > 1.0);
    assert!(tmp.path().join("prices").exists());

    // 스택형: 로컬 시세
    let item = services::parse_text(&st, &fixture("ko", "KoCurrencyDivine")).unwrap();
    let stage = st.current_stage();
    let p = services::price_check(&st, &item, stage).await;
    eprintln!("divine local: {p:?}");
    assert_eq!(p.mode, "local");
    assert_eq!(p.requests_used, 0);

    // 장비: 거래소 단계적 완화 검색 (최대 3회)
    let item = services::parse_text(&st, &fixture("en", "RareWithImplicit")).unwrap();
    let a = services::analyze(&st, &item, stage).unwrap();
    eprintln!("analysis: {} {} {:?}", a.grade, a.score, a.summary_lines);
    let p = services::price_check(&st, &item, stage).await;
    eprintln!("trade: mode={} total={} step={} req={} display={} err={:?} url={:?}", p.mode, p.total, p.relax_step, p.requests_used, p.display, p.error, p.web_url);
    assert!(p.requests_used <= 3);
    assert!(p.mode == "trade" || p.rate_limited_secs.is_some() || p.error.is_some());

    // 강화 가이드 (목표가 검색 포함)
    let item = services::parse_text(&st, &fixture("en", "RareItem")).unwrap();
    let g = services::craft_guide(&st, &item, po2nforce_lib::analysis::Stage::Mid, Some(5.0), true).await;
    eprintln!("craft: available={} verdict={} plans={}", g.available, g.verdict_ko, g.plans.len());
    for pl in g.plans.iter().take(3) {
        eprintln!("  {} → {}", pl.title_ko, pl.summary_ko);
    }
    assert!(g.available, "{:?}", g.reason);

    // Craft of Exile 수집 (버전 확인)
    match services::collect_coe(&st, true).await {
        Ok(r) => eprintln!("coe: changed={:?} versions={:?} warnings={:?}", r.changed, r.versions, r.warnings),
        Err(e) => eprintln!("coe 실패: {e}"),
    }

    // 브라우저 미리보기(mock)용 데이터 저장: src/dev/mock-data.json
    if std::env::var("PO2N_DUMP_MOCK").is_ok() {
        let rare = fixture("en", "RareItem");
        let item = services::parse_text(&st, &rare).unwrap();
        let analyze = services::analyze_text(&st, &rare, Some("mid")).unwrap();
        let price = services::price_check(&st, &item, po2nforce_lib::analysis::Stage::Mid).await;
        let craft = services::craft_guide(&st, &item, po2nforce_lib::analysis::Stage::Mid, price.value_ex, true).await;
        let snap = st.snapshot().map(|s| (*s).clone());
        let cfg = st.cfg();
        let cfg_status = st.loaded.read().unwrap().status.clone();
        let settings = st.settings.read().unwrap().clone();
        let history = vec![serde_json::json!({ "id": 1, "ts": chrono::Utc::now().to_rfc3339(), "hash": item.hash, "title": "Oblivion Strike · Rider Bow", "summary": "[mid] 잠재력", "rawText": rare })];
        let out = serde_json::json!({
            "capture": { "id": 1, "mode": "analyze", "text": rare, "advanced": true, "at": chrono::Utc::now().to_rfc3339(), "item": item, "error": null, "elapsedMs": 120 },
            "analyze": analyze, "price": price, "craft": craft, "economy": snap, "runtimeConfig": cfg, "configStatus": cfg_status, "settings": settings,
            "history": history,
            "llm": { "ok": true, "advice": { "summary_ko": "(미리보기 예시) 물리·원소 부가 피해 활 — 접미 빈 칸 2개에 공격 속도/치명타를 노릴 만합니다.", "highlights": ["접두 3줄 모두 피해 옵션"], "concerns": ["T8 냉기 부가 피해는 약함"], "extra_opportunities": [{ "idea": "접미에 공격 속도", "confidence": "mid" }], "recommendation": "craft" }, "error": null, "cached": false, "model": "gemini-4-hydrogen-low", "latencyMs": 2800 },
        });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../src/dev/mock-data.json");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, serde_json::to_string_pretty(&out).unwrap()).unwrap();
        eprintln!("mock data → {}", p.display());
    }
}
