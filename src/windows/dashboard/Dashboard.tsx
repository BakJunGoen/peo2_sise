// 대시보드 창 (§11.2): 재화 시세 표 + 추이, 수동 분석, 최근 분석 기록, 데이터/연결 상태
import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../../lib/api";
import type { AppStatus } from "../../bindings/AppStatus";
import type { ConfigStatus } from "../../bindings/ConfigStatus";
import type { HistoryEntry } from "../../bindings/HistoryEntry";
import type { PriceSnapshot } from "../../bindings/PriceSnapshot";
import type { RuntimeConfig } from "../../bindings/RuntimeConfig";
import type { Stage } from "../../bindings/Stage";
import type { UserSettings } from "../../bindings/UserSettings";
import { Button, Card, Empty, Pill, Tabs } from "../../components/ui";
import { STAGES, timeAgo, trimNum } from "../../lib/format";
import { EconomyView } from "./EconomyView";
import { ManualAnalyze } from "./ManualAnalyze";
import { StatusView } from "./StatusView";

type Tab = "economy" | "manual" | "history" | "status";

export function Dashboard() {
  const [tab, setTab] = useState<Tab>("economy");
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [cfgStatus, setCfgStatus] = useState<ConfigStatus | null>(null);
  const [cfg, setCfg] = useState<RuntimeConfig | null>(null);
  const [snap, setSnap] = useState<PriceSnapshot | null>(null);
  const [settings, setSettings] = useState<UserSettings | null>(null);
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  const [refreshMsg, setRefreshMsg] = useState<string | null>(null);
  const [manualText, setManualText] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const [s, c, r, e, u] = await Promise.all([api.appStatus(), api.configStatus(), api.runtimeConfig(), api.economy(), api.settings()]);
      setStatus(s);
      setCfgStatus(c);
      setCfg(r);
      setSnap(e);
      setSettings(u);
      setErr(null);
    } catch (e) {
      setErr(`백엔드에 연결하지 못함 (Tauri 앱으로 실행해야 함): ${e}`);
    }
  }, []);

  useEffect(() => {
    load();
    const un = ["economy-updated", "status-changed", "config-reloaded", "settings-changed", "stage-changed"].map((ev) => listen(ev, load));
    const t = setInterval(load, 60_000);
    return () => {
      clearInterval(t);
      un.forEach((p) => p.then((f) => f()));
    };
  }, [load]);

  useEffect(() => {
    if (tab === "history") api.history().then(setHistory).catch(() => {});
  }, [tab]);

  const refresh = async () => {
    setRefreshMsg("갱신 중…");
    const r = await api.refreshEconomy(true).catch((e) => ({ ok: false, error: String(e), cooldownSecs: null, items: 0, source: "", fetchedAt: "" }));
    setRefreshMsg(r.ok ? `${r.items}종 갱신 (${r.source})` : r.error ?? "실패");
    load();
  };

  const setStage = async (s: Stage | null) => {
    await api.setStage(s);
    load();
  };

  const lang: "ko" | "en" = settings?.displayLang === "en" ? "en" : "ko";
  const stage = status?.stage ?? "starter";
  const userStage = settings && status ? settings.stageByLeague[status.tradeLeague] : undefined;

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center gap-3 border-b border-ink-700 bg-ink-900 px-4 py-2">
        <div className="text-sm font-bold tracking-wide text-gold-400">PO2NFORCE</div>
        <div className="flex items-center gap-1 text-xs">
          <span className="text-gray-500">리그</span>
          <span className="text-gray-200">{status?.tradeLeague ?? "…"}</span>
        </div>
        <div className="flex items-center gap-1 text-xs">
          <span className="text-gray-500">1 div =</span>
          <span className="num text-gold-400">{status?.divineRate ? `${trimNum(status.divineRate)} ex` : "—"}</span>
        </div>
        <div className="text-xs text-gray-500">
          시세 {timeAgo(status?.snapshotFetchedAt)} {status?.snapshotStale && <Pill tone="yellow">오래됨</Pill>}
        </div>
        <div className="ml-auto flex items-center gap-1">
          <span className="text-[11px] text-gray-500" title="단계는 캐릭터 진행도가 아니라 시장 상황을 뜻합니다">
            단계
          </span>
          {STAGES.map((s) => (
            <button key={s.key} type="button" onClick={() => setStage(s.key)} className={`rounded px-2 py-0.5 text-xs ${stage === s.key ? "bg-gold-500/25 text-gold-400" : "text-gray-400 hover:text-gray-200"}`}>
              {s.short}
            </button>
          ))}
          <button type="button" onClick={() => setStage(null)} className={`rounded px-2 py-0.5 text-xs ${!userStage ? "text-sky-300" : "text-gray-500 hover:text-gray-200"}`} title={status?.stageRecommendation.reason}>
            자동
          </button>
          <Button onClick={refresh} className="ml-2">
            시세 새로고침
          </Button>
          <Button variant="ghost" onClick={() => api.showWindow("settings")}>
            설정
          </Button>
        </div>
      </header>
      {refreshMsg && <div className="bg-ink-850 px-4 py-1 text-[11px] text-gray-400">{refreshMsg}</div>}
      {err && <div className="bg-rose-900/40 px-4 py-1 text-xs text-rose-200">{err}</div>}
      {status && !settings?.onboardingDone && (
        <div className="flex items-center gap-3 bg-sky-950/60 px-4 py-2 text-xs text-sky-200">
          <span>
            처음 실행 안내: PoE2 를 <b>창 모드 / 테두리 없는 창 모드</b>로 실행해야 오버레이가 보입니다. 아이템 위에서 <b>{settings?.hotkeys.price}</b>(시세) · <b>{settings?.hotkeys.analyze}</b>(분석) · <b>{settings?.hotkeys.craft}</b>(강화) · 대시보드 <b>{settings?.hotkeys.dashboard}</b>. EE2 와 같이 쓰면 시세 키(Ctrl+D)가 겹치니 설정에서 바꾸세요.
          </span>
          <Button
            onClick={() => {
              if (!settings) return;
              const s = { ...settings, onboardingDone: true };
              setSettings(s);
              api.saveSettings(s);
            }}
          >
            확인
          </Button>
        </div>
      )}
      <div className="px-4 pt-2">
        <Tabs<Tab>
          value={tab}
          onChange={setTab}
          items={[
            { key: "economy", label: "재화 시세" },
            { key: "manual", label: "수동 분석" },
            { key: "history", label: "최근 분석" },
            { key: "status", label: `상태${cfgStatus && cfgStatus.errors.length + (status?.dataErrors.length ?? 0) > 0 ? " ⚠" : ""}` },
          ]}
        />
      </div>
      <main className="min-h-0 flex-1 overflow-y-auto p-4">
        {tab === "economy" && <EconomyView snap={snap} settings={settings} onSettings={setSettings} lang={lang} />}
        {tab === "manual" && <ManualAnalyze key={manualText ?? "empty"} stage={stage} divineRate={status?.divineRate ?? null} llmEnabled={cfg?.llm.enabled ?? false} initialText={manualText} />}
        {tab === "history" && (
          <Card title="최근 분석한 아이템" right={`${history.length}개 (최대 200)`}>
            {history.length === 0 ? (
              <Empty>아직 기록이 없습니다.</Empty>
            ) : (
              <ul className="divide-y divide-ink-800">
                {history.map((h) => (
                  <li key={h.id} className="flex items-center justify-between gap-2 py-1.5 text-xs">
                    <div className="min-w-0">
                      <div className="truncate text-gray-200">{h.title}</div>
                      <div className="text-[11px] text-gray-500">
                        {h.summary} · {timeAgo(h.ts)}
                      </div>
                    </div>
                    <div className="flex shrink-0 gap-1">
                      <Button
                        onClick={() => {
                          setManualText(h.rawText);
                          setTab("manual");
                        }}
                      >
                        다시 분석
                      </Button>
                      <Button variant="ghost" onClick={() => api.showManualCapture(h.rawText, "analyze")}>
                        오버레이
                      </Button>
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </Card>
        )}
        {tab === "status" && <StatusView status={status} cfgStatus={cfgStatus} onRefresh={load} />}
      </main>
    </div>
  );
}
