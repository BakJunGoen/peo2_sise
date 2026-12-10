// Rust 명령 호출 래퍼. 타입은 ts-rs 가 Rust 구조체에서 자동 생성한 src/bindings/* 를 쓴다.
import { invoke } from "@tauri-apps/api/core";
import type { AnalyzeResponse } from "../bindings/AnalyzeResponse";
import type { AppStatus } from "../bindings/AppStatus";
import type { CaptureEvent } from "../bindings/CaptureEvent";
import type { ConfigStatus } from "../bindings/ConfigStatus";
import type { CraftGuide } from "../bindings/CraftGuide";
import type { EconomyRefresh } from "../bindings/EconomyRefresh";
import type { HistoryEntry } from "../bindings/HistoryEntry";
import type { HistoryPoint } from "../bindings/HistoryPoint";
import type { LlmResponse } from "../bindings/LlmResponse";
import type { LlmStatus } from "../bindings/LlmStatus";
import type { ParsedItem } from "../bindings/ParsedItem";
import type { PriceCheckResult } from "../bindings/PriceCheckResult";
import type { PriceSnapshot } from "../bindings/PriceSnapshot";
import type { RuntimeConfig } from "../bindings/RuntimeConfig";
import type { Stage } from "../bindings/Stage";
import type { UserSettings } from "../bindings/UserSettings";

export const api = {
  runtimeConfig: () => invoke<RuntimeConfig>("get_runtime_config"),
  configStatus: () => invoke<ConfigStatus>("get_config_status"),
  appStatus: () => invoke<AppStatus>("get_app_status"),
  settings: () => invoke<UserSettings>("get_settings"),
  saveSettings: (settings: UserSettings) => invoke<void>("save_settings", { settings }),
  parse: (text: string) => invoke<ParsedItem>("parse_item", { text }),
  analyze: (text: string, stage?: Stage) => invoke<AnalyzeResponse>("analyze_item", { text, stage }),
  priceCheck: (text: string, stage?: Stage) => invoke<PriceCheckResult>("price_check", { text, stage }),
  craftGuide: (text: string, stage?: Stage, currentPrice?: number | null, searchTargets = true) =>
    invoke<CraftGuide>("craft_guide", { text, stage, currentPrice: currentPrice ?? null, searchTargets }),
  llmExplain: (text: string, stage?: Stage, price?: PriceCheckResult | null) => invoke<LlmResponse>("llm_explain", { text, stage, price: price ?? null }),
  llmRestart: () => invoke<LlmStatus>("llm_restart"),
  economy: () => invoke<PriceSnapshot | null>("get_economy"),
  refreshEconomy: (manual = true) => invoke<EconomyRefresh>("refresh_economy", { manual }),
  priceHistory: (itemId: string) => invoke<HistoryPoint[]>("get_price_history", { itemId }),
  history: (limit = 200) => invoke<HistoryEntry[]>("get_history", { limit }),
  setStage: (stage: Stage | null) => invoke<Stage>("set_stage", { stage }),
  reloadData: () => invoke<string[]>("reload_data"),
  runCollector: (which: "coe" | "ninja" | "leagues") => invoke<string>("run_collector", { which }),
  lastCapture: () => invoke<CaptureEvent | null>("get_last_capture"),
  showManualCapture: (text: string, mode = "analyze") => invoke<CaptureEvent>("show_manual_capture", { text, mode }),
  hideOverlay: () => invoke<void>("hide_overlay"),
  showWindow: (label: "dashboard" | "settings" | "overlay") => invoke<void>("show_window", { label }),
};

export type { Stage };
