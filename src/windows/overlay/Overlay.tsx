// 오버레이 창 (§11.1): 단축키 결과. 요약 3줄(시세/잠재력/강화) + 탭으로 세부.
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api } from "../../lib/api";
import type { CaptureEvent } from "../../bindings/CaptureEvent";
import type { RuntimeConfig } from "../../bindings/RuntimeConfig";
import type { Stage } from "../../bindings/Stage";
import type { UserSettings } from "../../bindings/UserSettings";
import { useItemWorkflow } from "../../lib/useItemWorkflow";
import { STAGES } from "../../lib/format";
import { Button, Spinner, Tabs } from "../../components/ui";
import { ItemHeader, ModList } from "../../features/item/ItemHeader";
import { PricePanel, PriceSummary } from "../../features/price/PricePanel";
import { AnalysisPanel, AnalysisSummary } from "../../features/analysis/AnalysisPanel";
import { CraftPanel, CraftSummary } from "../../features/craft/CraftPanel";
import { LlmPanel } from "../../features/llm/LlmPanel";

type Tab = "price" | "analyze" | "craft";

export function Overlay() {
  const [cap, setCap] = useState<CaptureEvent | null>(null);
  const [stage, setStage] = useState<Stage | null>(null);
  const [tab, setTab] = useState<Tab>("analyze");
  const [pinned, setPinned] = useState(false);
  const [cfg, setCfg] = useState<RuntimeConfig | null>(null);
  const [settings, setSettings] = useState<UserSettings | null>(null);
  const [divineRate, setDivineRate] = useState<number | null>(null);

  const refreshMeta = useCallback(async () => {
    try {
      const [c, s, st] = await Promise.all([api.runtimeConfig(), api.settings(), api.appStatus()]);
      setCfg(c);
      setSettings(s);
      setDivineRate(st.divineRate);
      setStage((old) => old ?? st.stage);
    } catch {
      /* 브라우저 미리보기 */
    }
  }, []);

  useEffect(() => {
    refreshMeta();
    api.lastCapture().then((c) => c && onCapture(c)).catch(() => {});
    const un: Promise<() => void>[] = [
      listen<CaptureEvent>("capture", (e) => onCapture(e.payload)),
      listen("settings-changed", refreshMeta),
      listen("economy-updated", refreshMeta),
      listen<Stage>("stage-changed", (e) => setStage(e.payload)),
    ];
    return () => {
      un.forEach((p) => p.then((f) => f()));
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  function onCapture(c: CaptureEvent) {
    setCap(c);
    setTab(c.mode === "price" ? "price" : c.mode === "craft" ? "craft" : "analyze");
    api.appStatus().then((s) => setStage(s.stage)).catch(() => {});
  }

  const hide = useCallback(() => {
    if (!pinned) api.hideOverlay().catch(() => getCurrentWindow().hide());
  }, [pinned]);

  // Esc 닫기, 1/2/3 단계 전환
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") api.hideOverlay();
      const idx = ["1", "2", "3"].indexOf(e.key);
      if (idx >= 0) {
        const s = STAGES[idx].key;
        setStage(s);
        api.setStage(s).catch(() => {});
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // 포커스를 잃으면 닫기 (핀 고정 안 했을 때)
  useEffect(() => {
    const w = (() => {
      try {
        return getCurrentWindow();
      } catch {
        return null;
      }
    })();
    if (!w) return;
    const un = w.onFocusChanged(({ payload: focused }) => {
      if (!focused && settings?.overlay.closeOnBlur !== false) hide();
    });
    return () => {
      un.then((f) => f());
    };
  }, [hide, settings]);

  const item = cap?.item ?? null;
  const llmEnabled = cfg?.llm.enabled ?? false;
  const wf = useItemWorkflow(item ? cap!.text : null, stage, {
    autoPrice: true,
    autoCraft: cap?.mode === "craft",
    autoLlm: llmEnabled,
  });

  const opacity = settings?.overlay.opacity ?? 0.96;

  return (
    <div className="h-full p-1.5" style={{ opacity }}>
      <div className="flex h-full flex-col overflow-hidden rounded-lg border border-ink-600 bg-ink-950/95 shadow-2xl">
        {/* 상단: 단계 탭 + 아이템 + 핀/닫기 */}
        <div className="flex items-start gap-2 border-b border-ink-700 px-2.5 py-2" data-tauri-drag-region>
          <div className="flex shrink-0 gap-0.5">
            {STAGES.map((s, i) => (
              <button
                key={s.key}
                type="button"
                title={`${s.label} (키 ${i + 1}) — 캐릭터 진행도가 아니라 시장 상황 기준`}
                onClick={() => {
                  setStage(s.key);
                  api.setStage(s.key).catch(() => {});
                }}
                className={`rounded px-1.5 py-0.5 text-[11px] ${stage === s.key ? "bg-gold-500/25 text-gold-400" : "text-gray-500 hover:text-gray-200"}`}
              >
                {s.short}
              </button>
            ))}
          </div>
          <div className="min-w-0 flex-1" data-tauri-drag-region>
            {item ? <ItemHeader item={item} /> : <div className="text-xs text-gray-400">{cap?.error ?? "아이템 위에서 단축키를 누르세요"}</div>}
          </div>
          <button type="button" title="고정 (창 밖 클릭해도 유지)" onClick={() => setPinned(!pinned)} className={`text-sm ${pinned ? "text-gold-400" : "text-gray-500 hover:text-gray-200"}`}>
            📌
          </button>
          <button type="button" title="닫기 (Esc)" onClick={() => api.hideOverlay()} className="text-sm text-gray-500 hover:text-gray-200">
            ✕
          </button>
        </div>

        {item && (
          <>
            {/* 요약 3줄 */}
            <div className="space-y-1 border-b border-ink-700 px-2.5 py-2 text-xs">
              <Row label="시세">
                <PriceSummary price={wf.price} loading={wf.priceLoading} />
              </Row>
              <Row label="잠재력">{wf.analysis?.analysis ? <AnalysisSummary a={wf.analysis.analysis} /> : wf.analysisError ? <span className="text-rose-300">{wf.analysisError}</span> : <Spinner />}</Row>
              <Row label="강화">
                <CraftSummary g={wf.craft} loading={wf.craftLoading} divineRate={divineRate} />
              </Row>
            </div>

            <div className="px-2.5 pt-1">
              <Tabs<Tab>
                value={tab}
                onChange={(t) => {
                  setTab(t);
                  if (t === "craft" && !wf.craft && !wf.craftLoading) wf.loadCraft(wf.price?.valueEx ?? null);
                }}
                items={[
                  { key: "price", label: "시세" },
                  { key: "analyze", label: "분석" },
                  { key: "craft", label: "강화" },
                ]}
              />
            </div>
            <div className="min-h-0 flex-1 space-y-2 overflow-y-auto px-2.5 py-2">
              {tab === "price" && <PricePanel price={wf.price} loading={wf.priceLoading} onRetry={wf.reloadPrice} />}
              {tab === "analyze" && (
                <>
                  {wf.analysis?.analysis && <AnalysisPanel a={wf.analysis.analysis} />}
                  <details>
                    <summary className="cursor-pointer text-[11px] text-gray-500">옵션 {item.mods.length}줄</summary>
                    <div className="mt-1">
                      <ModList item={item} />
                    </div>
                  </details>
                </>
              )}
              {tab === "craft" && <CraftPanel g={wf.craft} loading={wf.craftLoading} divineRate={divineRate} onLoad={() => wf.loadCraft(wf.price?.valueEx ?? null)} />}
              <LlmPanel r={wf.llm} loading={wf.llmLoading} enabled={llmEnabled} />
            </div>

            <div className="flex justify-end gap-1.5 border-t border-ink-700 px-2.5 py-1.5">
              {wf.price?.webUrl && (
                <Button variant="primary" onClick={() => openUrl(wf.price!.webUrl!)}>
                  거래소에서 열기
                </Button>
              )}
              <Button onClick={() => navigator.clipboard.writeText(cap!.text)}>복사</Button>
              <Button variant="ghost" onClick={() => api.showWindow("dashboard")}>
                대시보드
              </Button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex items-baseline gap-2">
      <span className="w-10 shrink-0 text-[11px] text-gray-500">{label}</span>
      <div className="min-w-0 flex-1">{children}</div>
    </div>
  );
}
