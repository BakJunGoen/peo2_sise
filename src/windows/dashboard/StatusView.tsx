// 데이터 / 연결 상태 (§11.2) + 설정 상태 화면 (§17.3: TBD / provisional 목록)
import { useState, type ReactNode } from "react";
import { api } from "../../lib/api";
import type { AppStatus } from "../../bindings/AppStatus";
import type { ConfigStatus } from "../../bindings/ConfigStatus";
import { Button, Card, Pill } from "../../components/ui";
import { timeAgo } from "../../lib/format";

function KV({ k, children }: { k: string; children: ReactNode }) {
  return (
    <div className="flex justify-between gap-3 border-b border-ink-800 py-1 text-xs">
      <span className="shrink-0 text-gray-500">{k}</span>
      <span className="min-w-0 text-right text-gray-200">{children}</span>
    </div>
  );
}

export function StatusView({ status, cfgStatus, onRefresh }: { status: AppStatus | null; cfgStatus: ConfigStatus | null; onRefresh: () => void }) {
  const [busy, setBusy] = useState<string | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const run = async (name: string, f: () => Promise<unknown>) => {
    setBusy(name);
    setMsg(null);
    try {
      const r = await f();
      setMsg(`${name}: ${typeof r === "string" ? r.slice(0, 400) : "완료"}`);
    } catch (e) {
      setMsg(`${name} 실패: ${e}`);
    } finally {
      setBusy(null);
      onRefresh();
    }
  };
  if (!status) return null;
  const llm = status.llm;
  return (
    <div className="grid grid-cols-2 gap-3">
      <Card title="설정 상태" right={cfgStatus ? `TBD ${cfgStatus.tbd.length} · 임시값 ${cfgStatus.provisional.length} · 오류 ${cfgStatus.errors.length}` : ""}>
        {cfgStatus && (
          <div className="space-y-2 text-xs">
            <KV k="시즌">{cfgStatus.season}</KV>
            <KV k="설정 파일">
              <span className="break-all text-[11px]">{cfgStatus.configFile}</span>
            </KV>
            <KV k="읽은 시각">{timeAgo(cfgStatus.loadedAt)}</KV>
            {cfgStatus.errors.map((e, i) => (
              <div key={i} className="rounded bg-rose-900/40 px-2 py-1 text-rose-200">
                {e}
              </div>
            ))}
            <div>
              <div className="mb-1 text-[11px] text-gray-500">미확정 값 (TBD → 자동 탐지/대체값)</div>
              {cfgStatus.tbd.map((t) => (
                <div key={t.key} className="flex justify-between gap-2 py-0.5">
                  <Pill tone="yellow">{t.key}</Pill>
                  <span className="text-right text-[11px] text-gray-400">{t.fallback}</span>
                </div>
              ))}
              {cfgStatus.tbd.length === 0 && <div className="text-emerald-300">없음</div>}
            </div>
            <div>
              <div className="mb-1 text-[11px] text-gray-500">0.x 기준 임시값 (1.0 검증 필요)</div>
              <div className="flex flex-wrap gap-1">
                {cfgStatus.provisional.map((p) => (
                  <Pill key={p}>{p}</Pill>
                ))}
              </div>
            </div>
            {cfgStatus.tbdDeclaredButFilled.length > 0 && <div className="text-[11px] text-sky-300">값이 채워진 TBD 항목 (meta.tbd 에서 지우기): {cfgStatus.tbdDeclaredButFilled.join(", ")}</div>}
            {cfgStatus.envOverrides.length > 0 && <div className="text-[11px] text-gray-400">환경변수 덮어쓰기: {cfgStatus.envOverrides.join(", ")}</div>}
            {cfgStatus.userOverrides.length > 0 && <div className="text-[11px] text-gray-400">사용자 설정 덮어쓰기: {cfgStatus.userOverrides.join(", ")}</div>}
            {cfgStatus.disabledFeatures.map((d) => (
              <div key={d.feature} className="text-[11px] text-amber-300">
                꺼진 기능 {d.feature}: {d.reason}
              </div>
            ))}
            {cfgStatus.warnings.map((w, i) => (
              <div key={i} className="text-[11px] text-amber-300">
                ⚠ {w}
              </div>
            ))}
          </div>
        )}
      </Card>
      <div className="space-y-3">
        <Card title="리그 · 데이터">
          <KV k="거래소 리그">
            {status.tradeLeague} {status.tradeLeagueHow && <Pill>{status.tradeLeagueHow}</Pill>}
          </KV>
          <KV k="poe.ninja 리그">{status.ninjaLeague}</KV>
          <KV k="단계 추천">
            {status.stageRecommendation.stage} ({status.stageRecommendation.reason})
          </KV>
          <KV k="재화 시세">
            {status.snapshotItems}종 · {status.snapshotSource ?? "-"} · {timeAgo(status.snapshotFetchedAt)} {status.snapshotStale && <Pill tone="yellow">오래됨</Pill>}
          </KV>
          {status.economyError && <div className="py-1 text-[11px] text-rose-300">{status.economyError}</div>}
          <KV k="사전 (EE2)">
            베이스 {status.bases.toLocaleString()} · stat {status.stats.toLocaleString()}
          </KV>
          <KV k="Craft of Exile">
            {status.coeVersion ?? "없음"} · 리그 {status.coeLeagues.slice(0, 2).join(", ")}
          </KV>
          <KV k="메타 베이스">
            {status.metaSource} · 캐릭터 {status.metaSample}명 {status.metaGeneratedAt && `· ${timeAgo(status.metaGeneratedAt)}`}
          </KV>
          {status.offline && <Pill tone="yellow">오프라인 모드 (PO2N_OFFLINE)</Pill>}
          {[...status.dataErrors, ...status.hotkeyErrors].map((e, i) => (
            <div key={i} className="py-0.5 text-[11px] text-amber-300">
              ⚠ {e}
            </div>
          ))}
          <div className="mt-2 flex flex-wrap gap-1.5">
            <Button disabled={!!busy} onClick={() => run("리그 다시 확인", () => api.runCollector("leagues"))}>
              리그 다시 확인
            </Button>
            <Button disabled={!!busy} onClick={() => run("Craft of Exile 갱신", () => api.runCollector("coe"))}>
              Craft of Exile 갱신
            </Button>
            <Button disabled={!!busy} onClick={() => run("poe.ninja 빌드 수집", () => api.runCollector("ninja"))}>
              빌드 데이터 수집 (ego-lite)
            </Button>
            <Button disabled={!!busy} onClick={() => run("데이터 다시 읽기", async () => (await api.reloadData()).join("\n") || "오류 없음")}>
              데이터 다시 읽기
            </Button>
          </div>
          {busy && <div className="mt-1 text-[11px] text-gray-400">{busy} 진행 중…</div>}
          {msg && <div className="mt-1 whitespace-pre-wrap break-all text-[11px] text-gray-300">{msg}</div>}
        </Card>
        <Card title="LLM (agy ACP)" right={<Pill tone={llm.state === "ready" ? "green" : llm.state === "disabled" ? "gray" : "red"}>{llm.state}</Pill>}>
          <KV k="실행">
            <span className="break-all text-[11px]">{llm.resolvedPath ?? llm.command}</span>
          </KV>
          <KV k="모델">{llm.model}</KV>
          {llm.agentInfo && <KV k="에이전트">{llm.agentInfo}</KV>}
          <KV k="인증 방식">{llm.authMethods.join(", ") || "-"}</KV>
          <KV k="오늘 호출">
            {llm.callsToday} / {llm.dailyLimit}
          </KV>
          {llm.lastLatencyMs != null && <KV k="마지막 응답">{(llm.lastLatencyMs / 1000).toFixed(1)}초</KV>}
          {llm.lastError && <div className="py-1 text-[11px] text-rose-300 whitespace-pre-wrap">{llm.lastError}</div>}
          <div className="mt-1 text-[11px] text-gray-500">로그인이 필요하면 터미널에서 `{llm.loginHint}` · 할당량은 `agy usage`</div>
          <div className="mt-2">
            <Button disabled={!!busy || !llm.enabled} onClick={() => run("LLM 재시작", async () => (await api.llmRestart()).state)}>
              LLM 다시 연결
            </Button>
          </div>
        </Card>
        <Card title="수집 기록">
          <div className="max-h-40 overflow-y-auto font-mono text-[10px] text-gray-400">
            {status.collectorLog.length === 0 ? "아직 없음" : status.collectorLog.map((l, i) => <div key={i}>{l}</div>)}
          </div>
        </Card>
        <Card title="경로">
          <KV k="리소스">
            <span className="break-all text-[11px]">{status.resourceRoot}</span>
          </KV>
          <KV k="사용자 데이터">
            <span className="break-all text-[11px]">{status.appData}</span>
          </KV>
          <KV k="버전">PO2NFORCE {status.appVersion}</KV>
        </Card>
      </div>
    </div>
  );
}
