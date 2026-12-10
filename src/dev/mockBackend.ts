// 브라우저 미리보기용 가짜 백엔드 (Tauri 밖에서 `npm run dev` 후 http://localhost:1420/?window=overlay 등).
// 데이터는 실제 백엔드가 만든 결과(src/dev/mock-data.json, e2e_online 테스트가 생성)를 그대로 쓴다.
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";

export async function setupMockBackend(label: string) {
  const data = (await import("./mock-data.json")).default as Record<string, any>;
  mockWindows(label, "dashboard", "overlay", "settings");
  const status = {
    appVersion: "0.1.0 (mock)",
    season: "poe2-1.0",
    configDir: "config",
    resourceRoot: ".",
    appData: "%APPDATA%/po2nforce",
    tradeLeague: data.economy?.league ?? "Standard",
    tradeLeagueHow: "fallback",
    ninjaLeague: data.economy?.league ?? "Standard",
    tradeLeagues: ["Standard", "Hardcore"],
    ninjaLeagues: ["Standard", "Hardcore"],
    stage: "mid",
    stageRecommendation: { stage: "starter", daysSinceStart: -1, reason: "리그 시작 1일 전 → Starter" },
    snapshotFetchedAt: data.economy?.fetchedAt ?? null,
    snapshotSource: data.economy?.source ?? null,
    snapshotItems: Object.keys(data.economy?.items ?? {}).length,
    snapshotStale: false,
    divineRate: data.economy?.rates?.divine ?? null,
    economyError: null,
    bases: 3898,
    stats: 2519,
    coeVersion: "1781640702",
    coeLeagues: ["Return of the Ancients"],
    metaSource: "none",
    metaSample: 0,
    metaGeneratedAt: "",
    dataErrors: [],
    hotkeyErrors: [],
    collectorLog: ["(mock) Craft of Exile: 변경 없음"],
    llm: { enabled: true, state: "ready", command: "agy", resolvedPath: null, model: "gemini-4-hydrogen-low", agentInfo: "mock", authMethods: ["oauth-personal"], availableModels: [], lastError: null, loginHint: "agy acp --login", callsToday: 3, dailyLimit: 300, lastLatencyMs: 2800 },
    offline: false,
  };
  const delay = (ms: number) => new Promise((r) => setTimeout(r, ms));
  mockIPC(async (cmd) => {
    switch (cmd) {
      case "get_app_status":
        return status;
      case "get_runtime_config":
        return data.runtimeConfig;
      case "get_config_status":
        return data.configStatus;
      case "get_settings":
        return data.settings;
      case "save_settings":
        return null;
      case "get_last_capture":
        return data.capture;
      case "analyze_item":
        return data.analyze;
      case "parse_item":
        return data.capture.item;
      case "price_check":
        await delay(600);
        return data.price;
      case "craft_guide":
        await delay(900);
        return data.craft;
      case "llm_explain":
        await delay(1200);
        return data.llm;
      case "get_economy":
        return data.economy;
      case "refresh_economy":
        return { ok: true, source: "poe.ninja", items: Object.keys(data.economy?.items ?? {}).length, fetchedAt: data.economy?.fetchedAt, error: null, cooldownSecs: null };
      case "get_price_history":
        return [0, 1, 2, 3, 4, 5].map((i) => ({ ts: new Date(Date.now() - (5 - i) * 3600e3).toISOString(), value: (data.economy?.rates?.divine ?? 300) * (1 + Math.sin(i) / 20) }));
      case "get_history":
        return data.history;
      case "set_stage":
        return "mid";
      case "reload_data":
        return [];
      case "run_collector":
        return "(mock) ok";
      case "llm_restart":
        return status.llm;
      case "show_manual_capture":
        return data.capture;
      default:
        return null;
    }
  });
}
