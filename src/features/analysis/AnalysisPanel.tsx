import type { AnalysisResult } from "../../bindings/AnalysisResult";
import { GradeBadge, Pill } from "../../components/ui";

const REC_TONE: Record<string, "green" | "yellow" | "gray" | "blue"> = { craft: "blue", sell_now: "green", hold: "yellow", vendor: "gray" };

export function AnalysisSummary({ a }: { a: AnalysisResult }) {
  return (
    <span className="flex flex-wrap items-center gap-1.5">
      잠재력 <GradeBadge grade={a.grade} score={a.score} />
      <Pill tone={REC_TONE[a.recommendation] ?? "gray"}>{a.recommendationKo}</Pill>
    </span>
  );
}

export function AnalysisPanel({ a, showReasons = true }: { a: AnalysisResult; showReasons?: boolean }) {
  return (
    <div className="space-y-2 text-xs">
      <div className="flex items-center justify-between">
        <AnalysisSummary a={a} />
        <span className="text-[11px] text-gray-500">원점수 {a.rawScore}</span>
      </div>
      <ul className="space-y-0.5">
        {a.summaryLines.map((l, i) => (
          <li key={i} className={l.startsWith("✘") ? "text-rose-300" : l.startsWith("✔") ? "text-emerald-300" : "text-gray-300"}>
            {l}
          </li>
        ))}
      </ul>
      <div className="flex flex-wrap gap-1 text-[11px] text-gray-400">
        <span>베이스 메타:</span>
        {a.base.meta.grade ? <Pill tone="gold">{a.base.meta.grade}</Pill> : <Pill>정보 없음</Pill>}
        {a.base.meta.usagePct != null && <span>사용률 {a.base.meta.usagePct.toFixed(1)}%</span>}
        {a.base.meta.source !== "none" && <span>({a.base.meta.source === "override" ? "직접 관리" : "poe.ninja"})</span>}
        {a.base.meta.lowSample && a.base.meta.source === "ninja" && <Pill tone="yellow">표본 적음</Pill>}
        <span>· 최상위 티어 ilvl {a.base.topTierIlvl} ({a.base.ilvlSource === "craftofexile" ? "모드 데이터" : "기본값"})</span>
      </div>
      {showReasons && (
        <details className="rounded bg-ink-800/60 px-2 py-1">
          <summary className="cursor-pointer text-[11px] text-gray-400">점수 근거 {a.reasons.length}개</summary>
          <ul className="mt-1 space-y-0.5">
            {a.reasons.map((r, i) => (
              <li key={i} className="flex justify-between gap-2 text-[11px]">
                <span className="truncate text-gray-300">{r.label || r.id}</span>
                <span className={`num shrink-0 ${r.points >= 0 ? "text-emerald-300" : "text-rose-300"}`}>
                  {r.points >= 0 ? "+" : ""}
                  {r.points}
                </span>
              </li>
            ))}
          </ul>
        </details>
      )}
      {a.notes.map((n, i) => (
        <div key={i} className="text-[11px] text-amber-300">
          ⚠ {n}
        </div>
      ))}
    </div>
  );
}
