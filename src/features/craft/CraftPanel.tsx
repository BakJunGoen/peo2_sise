import { useState } from "react";
import type { CraftGuide } from "../../bindings/CraftGuide";
import type { CraftPlanView } from "../../bindings/CraftPlanView";
import { Button, Pill, Spinner } from "../../components/ui";
import { formatPrice, pct, riskKo } from "../../lib/format";

export function CraftSummary({ g, loading, divineRate }: { g: CraftGuide | null; loading: boolean; divineRate: number | null }) {
  if (loading) return <Spinner label="강화 경로 계산 중…" />;
  if (!g) return <span className="text-gray-500">강화 탭에서 계산</span>;
  if (!g.available) return <span className="text-gray-400">{g.reason}</span>;
  const best = g.plans.find((p) => p.id === g.bestPlan) ?? g.plans[0];
  if (!best) return <span className="text-gray-400">경로 없음</span>;
  const r = best.roi;
  return (
    <span className="flex flex-wrap items-center gap-1.5">
      {r ? (
        <span className={`num font-semibold ${r.expectedProfitEx >= 0 ? "text-emerald-300" : "text-rose-300"}`}>
          기대 이익 {r.expectedProfitEx >= 0 ? "+" : "-"}
          {formatPrice(Math.abs(r.expectedProfitEx), divineRate)}
        </span>
      ) : (
        <span className="text-gray-300">비용 {formatPrice(best.sim.costMean, divineRate)}</span>
      )}
      <span className="text-gray-400">· 성공 {pct(best.sim.successRate)}</span>
      <Pill tone={g.verdict === "craft" ? "blue" : g.verdict === "sell_now" ? "green" : "gray"}>{g.verdict === "craft" ? "강화 추천" : g.verdict === "sell_now" ? "그냥 팔기" : "판단 보류"}</Pill>
    </span>
  );
}

function PlanCard({ p, divineRate, best }: { p: CraftPlanView; divineRate: number | null; best: boolean }) {
  const [open, setOpen] = useState(best);
  const r = p.roi;
  return (
    <div className={`rounded border ${best ? "border-gold-500/60" : "border-ink-700"} bg-ink-850 px-2 py-1.5`}>
      <button type="button" className="flex w-full items-center justify-between gap-2 text-left" onClick={() => setOpen(!open)}>
        <span className="truncate text-xs font-semibold text-gray-200">
          {best && "★ "}
          {p.titleKo}
        </span>
        <span className="flex shrink-0 items-center gap-1">
          <span className="num text-[11px] text-gray-400">성공 {pct(p.sim.successRate)}</span>
          {r && <Pill tone={r.risk === "low" ? "green" : r.risk === "mid" ? "yellow" : "red"}>위험 {riskKo(r.risk)}</Pill>}
        </span>
      </button>
      <div className="mt-0.5 text-[11px] text-gray-400">{p.summaryKo}</div>
      {open && (
        <div className="mt-1.5 space-y-1">
          <ol className="space-y-0.5">
            {p.steps.map((s, i) => (
              <li key={i} className="flex justify-between gap-2 text-[11px]">
                <span className="text-gray-300">
                  {i + 1}. {s.labelKo} <span className="text-gray-500">— {s.detailKo}</span>
                </span>
                <span className="num shrink-0 text-gray-400">
                  {formatPrice(s.costEx, divineRate)}
                  {s.costEstimated && "*"}
                </span>
              </li>
            ))}
          </ol>
          <div className="grid grid-cols-3 gap-1 text-center text-[11px]">
            <div className="rounded bg-ink-800 py-0.5">
              <div className="text-gray-500">평균 비용</div>
              <div className="num">{formatPrice(p.sim.costMean, divineRate)}</div>
            </div>
            <div className="rounded bg-ink-800 py-0.5">
              <div className="text-gray-500">p50</div>
              <div className="num">{formatPrice(p.sim.costP50, divineRate)}</div>
            </div>
            <div className="rounded bg-ink-800 py-0.5">
              <div className="text-gray-500">p90 (운 나쁨)</div>
              <div className="num">{formatPrice(p.sim.costP90, divineRate)}</div>
            </div>
          </div>
          {r && (
            <div className="text-[11px] text-gray-400">
              목표가 {formatPrice(r.targetPriceEx, divineRate)}
              {r.targetPriceEstimated && " (추정)"} · 실패 시 {formatPrice(r.failPriceEx, divineRate)} · 손실 확률 {pct(r.lossProbability)} · 예산 상한 {formatPrice(p.budgetCapEx, divineRate)}
              {p.sim.budgetStopRate > 0.01 && ` · 예산 초과로 중단 ${pct(p.sim.budgetStopRate)}`}
            </div>
          )}
          <div className="text-[10px] text-gray-500">
            시뮬레이션 {p.sim.iterations.toLocaleString()}회 · {p.sim.elapsedMs.toFixed(0)}ms{p.sim.firstStepHit > 0 && ` · 첫 1회 적중 ${pct(p.sim.firstStepHit, 1)}`}
          </div>
        </div>
      )}
    </div>
  );
}

export function CraftPanel({ g, loading, divineRate, onLoad }: { g: CraftGuide | null; loading: boolean; divineRate: number | null; onLoad?: () => void }) {
  if (loading) return <Spinner label="강화 경로 계산 중 (몬테카를로)…" />;
  if (!g)
    return (
      <div className="space-y-2 text-xs text-gray-400">
        <div>강화 가이드는 목표 아이템 시세를 거래소에서 검색합니다 (요청 예산 안에서).</div>
        {onLoad && (
          <Button variant="primary" onClick={onLoad}>
            강화 가이드 계산
          </Button>
        )}
      </div>
    );
  if (!g.available) return <div className="text-xs text-gray-400">{g.reason}</div>;
  return (
    <div className="space-y-2 text-xs">
      <div className={`rounded px-2 py-1 ${g.verdict === "craft" ? "bg-sky-900/40 text-sky-200" : g.verdict === "sell_now" ? "bg-emerald-900/40 text-emerald-200" : "bg-ink-800 text-gray-300"}`}>{g.verdictKo}</div>
      <div className="space-y-1">
        <div className="text-[11px] text-gray-500">목표 후보</div>
        {g.targets.map((t) => (
          <div key={t.id} className="rounded bg-ink-800/60 px-2 py-1">
            <div className="flex justify-between gap-2">
              <span className="text-gray-200">{t.labelKo}</span>
              <span className="num text-gray-400">
                {t.priceEx != null ? formatPrice(t.priceEx, divineRate) : "가격 없음"}
                {t.priceEstimated && t.priceEx != null && " (추정)"}
              </span>
            </div>
            <div className="truncate text-[10px] text-gray-500" title={t.desiredExamples.join(", ")}>
              노릴 옵션 {t.desiredCount}종: {t.desiredExamples.slice(0, 3).join(", ")}
            </div>
          </div>
        ))}
      </div>
      <div className="space-y-1">
        {g.plans.map((p) => (
          <PlanCard key={p.id} p={p} divineRate={divineRate} best={p.id === g.bestPlan} />
        ))}
      </div>
      {g.dataSeasonWarning && <div className="text-[11px] text-amber-300">⚠ {g.dataSeasonWarning}</div>}
      {g.notes.map((n, i) => (
        <div key={i} className="text-[11px] text-amber-300">
          ⚠ {n}
        </div>
      ))}
      <div className="text-[10px] text-gray-500">* 표시는 시세 JSON 에 없어 기본값으로 계산한 재화 · 모드 데이터: Craft of Exile ({g.dataVersion}){g.coeBase ? ` · ${g.coeBase}` : ""}</div>
    </div>
  );
}
