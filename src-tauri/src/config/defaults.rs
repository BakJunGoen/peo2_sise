//! 코드 기본값 (우선순위 4, §17.2). 시즌 설정 파일에 키가 없을 때만 쓰인다.
//! 값 자체는 `config/seasons/poe2-1.0.toml` 과 같게 맞춰 두되, 미확정 값은 "TBD" 로 둔다.

use std::collections::BTreeMap;

use super::constants::{APP_NAME, DEFAULT_SEASON, TBD};
use super::season::*;

fn s(v: &str) -> String {
    v.to_string()
}

fn vs(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        let mut currency_ids = BTreeMap::new();
        for id in ["exalted", "divine", "chaos", "regal", "alch", "annul", "transmute", "aug", "vaal"] {
            currency_ids.insert(id.to_string(), CurrencyIdCfg { trade: s(id), ninja: s(id) });
        }
        RuntimeConfig {
            meta: MetaCfg::default(),
            league: LeagueCfg::default(),
            stage: StageCfg::default(),
            http: HttpCfg::default(),
            trade: TradeCfg::default(),
            price_check: PriceCheckCfg::default(),
            economy: EconomyCfg::default(),
            currency_ids,
            gamedata: GamedataCfg::default(),
            analysis: AnalysisCfg::default(),
            craft: CraftCfg::default(),
            features: FeaturesCfg::default(),
            craftofexile: CraftOfExileCfg::default(),
            ninja_builds: NinjaBuildsCfg::default(),
            llm: LlmCfg::default(),
        }
    }
}

impl Default for MetaCfg {
    fn default() -> Self {
        MetaCfg {
            schema: 1,
            season_id: s(DEFAULT_SEASON),
            game: s("poe2"),
            game_version: s(TBD),
            updated_at: s(""),
            usage: s("personal"),
            tbd: vec![],
            provisional: vec![],
        }
    }
}

impl Default for LeagueCfg {
    fn default() -> Self {
        LeagueCfg {
            display_name: s(TBD),
            trade_id: s(TBD),
            hardcore_trade_id: s(TBD),
            ninja_id: s(TBD),
            resolve: s("auto"),
            exclude_patterns: vs(&["^Standard$", "^Hardcore$", "^HC ", "Hardcore", "Ruthless", "SSF", r"\(PL\d+\)$"]),
            fallback_id: s("Standard"),
            start_at: s(TBD),
        }
    }
}

impl Default for StageCfg {
    fn default() -> Self {
        StageCfg { starter_until_day: 7, mid_until_day: 30, default: s("auto") }
    }
}

impl Default for HttpCfg {
    fn default() -> Self {
        HttpCfg {
            app_name: s(APP_NAME),
            user_agent_template: s("{app_name}/{app_version} (contact: {contact})"),
            user_agent_contact: s(""),
            timeout_ms: 8000,
        }
    }
}

impl Default for TradeCfg {
    fn default() -> Self {
        let mut hosts = BTreeMap::new();
        hosts.insert(s("default"), s("https://www.pathofexile.com"));
        hosts.insert(s("en"), s("https://www.pathofexile.com"));
        hosts.insert(s("ko"), s("https://poe.kakaogames.com"));
        TradeCfg { realm: s("poe2"), hosts, paths: TradePathsCfg::default(), limits: TradeLimitsCfg::default() }
    }
}

impl Default for TradePathsCfg {
    fn default() -> Self {
        TradePathsCfg {
            search: s("/api/trade2/search/{league}"),
            fetch: s("/api/trade2/fetch/{ids}?query={query_id}"),
            exchange: s("/api/trade2/exchange/{league}"),
            data_leagues: s("/api/trade2/data/leagues"),
            data_stats: s("/api/trade2/data/stats"),
            data_items: s("/api/trade2/data/items"),
            data_static: s("/api/trade2/data/static"),
            data_filters: s("/api/trade2/data/filters"),
            web_search: s("/trade2/search/{realm}/{league}/{query_id}"),
        }
    }
}

impl Default for TradeLimitsCfg {
    fn default() -> Self {
        TradeLimitsCfg {
            max_requests_per_check: 3,
            fetch_batch_size: 10,
            max_listings: 20,
            cache_ttl_secs: 300,
            data_cache_ttl_secs: 86400,
            fallback_rate_limit: s("5:10:60"),
        }
    }
}

impl Default for PriceCheckCfg {
    fn default() -> Self {
        PriceCheckCfg {
            stat_min_ratio: 0.85,
            relax_min_ratio: 0.80,
            max_stat_filters: 4,
            min_results_before_relax: 10,
            low_percentile: 0.25,
            outlier_method: s("iqr"),
            dedupe_by_account: true,
            online_only: true,
            divine_display_threshold: 1.0,
        }
    }
}

impl Default for EconomyCfg {
    fn default() -> Self {
        EconomyCfg {
            provider: s("poe.ninja"),
            base_url: s("https://poe.ninja"),
            leagues_path: s("/poe2/api/economy/leagues"),
            overview_path: s("/poe2/api/economy/exchange/current/overview?league={league}&type={type}"),
            types: StringOrList::One(s(TBD)),
            types_fallback: vs(&["Currency", "Fragments", "Essences", "Ritual", "Runes", "SoulCores"]),
            poll_interval_min: 30,
            manual_refresh_cooldown_min: 5,
            stale_after_min: 120,
            history_retention_days: 14,
            base_currency: s("exalted"),
            fallback_provider: s("craftofexile"),
        }
    }
}

impl Default for GamedataCfg {
    fn default() -> Self {
        GamedataCfg {
            data_dir: format!("data/{DEFAULT_SEASON}"),
            languages: vs(&["en", "ko"]),
            ee2_repo: s("Kvan7/Exiled-Exchange-2"),
            ee2_ref: s(TBD),
            ee2_data_path: s("renderer/public/data/{lang}"),
            mod_weights_source: s("craftofexile"),
            max_tier_ilvl_fallback: 82,
        }
    }
}

impl Default for AnalysisCfg {
    fn default() -> Self {
        AnalysisCfg {
            profiles_dir: format!("rules/profiles/{DEFAULT_SEASON}"),
            meta_bases_file: format!("meta/bases.{DEFAULT_SEASON}.json"),
            meta_bases_override_file: format!("meta/bases.override.{DEFAULT_SEASON}.yaml"),
            grade_thresholds: GradeThresholds::default(),
            tier1_is_best: true,
        }
    }
}

impl Default for GradeThresholds {
    fn default() -> Self {
        GradeThresholds { s: 85.0, a: 70.0, b: 50.0 }
    }
}

impl Default for CraftCfg {
    fn default() -> Self {
        CraftCfg {
            methods_file: format!("craft/methods.{DEFAULT_SEASON}.json"),
            sim_iterations: 20000,
            target_price_percentile: 0.25,
            budget_cap_div: BudgetCap::default(),
        }
    }
}

impl Default for BudgetCap {
    fn default() -> Self {
        BudgetCap { starter: 1.0, mid: 10.0, end: 200.0 }
    }
}

impl Default for FeaturesCfg {
    fn default() -> Self {
        FeaturesCfg {
            craft_essence: true,
            craft_omen: true,
            craft_greater_perfect_orbs: true,
            craft_fracture: true,
            craft_desecration: true,
            craft_vaal: true,
        }
    }
}

impl Default for CraftOfExileCfg {
    fn default() -> Self {
        let mut files = BTreeMap::new();
        let f = |p: &str, v: &str| CoeFileCfg { path: s(p), var: s(v) };
        files.insert(s("data"), f("/json/poe2/main/poec_data.json", "poecd"));
        files.insert(s("common"), f("/json/poe2/poec_common.json", "poecc"));
        files.insert(s("prices"), f("/json/poe2/prices/poec_prices.json", "poecp"));
        files.insert(s("lang_en"), f("/json/poe2/lang/poec_lang.us.json", "poecl"));
        files.insert(s("lang_ko"), f("/json/poe2/lang/poec_lang.kr.json", "poecl"));
        CraftOfExileCfg {
            enabled: true,
            base_url: s("https://www.craftofexile.com"),
            page_path: s("/?game=poe2"),
            check_interval_hours: 24,
            cache_dir: s("coe"),
            expected_league: s(TBD),
            files,
        }
    }
}

impl Default for NinjaBuildsCfg {
    fn default() -> Self {
        let mut paths = BTreeMap::new();
        paths.insert(s("index_state"), s("/poe2/api/data/index-state"));
        paths.insert(s("build_index_state"), s("/poe2/api/data/build-index-state"));
        paths.insert(s("builds_page"), s("/poe2/builds/{league_url}"));
        paths.insert(s("search"), s("/api/protected/poe2/builds/{version}/search?overview={league_url}"));
        paths.insert(s("dictionary"), s("/api/lookup/poe2/builds/dictionary/{hash}"));
        paths.insert(
            s("character"),
            s("/api/protected/characters/poe2/builds/{version}/character?account={account}&name={name}&overview={league_url}&timeMachine="),
        );
        paths.insert(s("version_pattern"), s("/api/protected/poe2/builds/([0-9a-f]{64})/search"));
        NinjaBuildsCfg {
            enabled: true,
            base_url: s("https://poe.ninja"),
            league_url: s(TBD),
            collector: s("ego-lite"),
            ego_browser_command: s("ego-browser"),
            collector_script: s("tools/collectors/ninja-builds.mjs"),
            refresh_hours: 24,
            max_characters: 200,
            min_level: 90,
            request_delay_ms: 1500,
            min_sample_for_confidence: 200,
            cache_dir: s("ninja"),
            grade_rule: GradeRule::default(),
            paths,
        }
    }
}

impl Default for GradeRule {
    fn default() -> Self {
        GradeRule { s_top_n: 3, s_min_pct: 10.0, a_min_pct: 3.0 }
    }
}

impl Default for LlmCfg {
    fn default() -> Self {
        LlmCfg {
            enabled: true,
            provider: s("acp"),
            command: s("agy"),
            args: vs(&["acp", "--disable-telemetry", "--sandbox"]),
            sandbox_dir: s("llm-sandbox"),
            model: s("gemini-4-hydrogen-low"),
            model_deep: s("gemini-4-hydrogen-medium"),
            allowed_models: vs(&["gemini-4-hydrogen-low", "gemini-4-hydrogen-medium"]),
            session_strategy: s("prewarm_per_request"),
            permission_policy: s("deny_all"),
            timeout_ms: 10000,
            json_retry: 1,
            daily_call_limit: 300,
            cache_ttl_hours: 24,
            login_hint: s("agy acp --login"),
        }
    }
}
