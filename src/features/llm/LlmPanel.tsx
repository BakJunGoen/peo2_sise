import type { LlmResponse } from "../../bindings/LlmResponse";
import { Pill, Spinner } from "../../components/ui";

export function LlmPanel({ r, loading, enabled }: { r: LlmResponse | null; loading: boolean; enabled: boolean }) {
  if (!enabled) return null;
  if (loading) return <Spinner label="💬 AI 해설 생성 중…" />;
  if (!r) return null;
  if (!r.ok || !r.advice) return <div className="text-[11px] text-gray-500">💬 AI 해설 없음 — {r.error}</div>;
  const a = r.advice;
  return (
    <div className="space-y-1 rounded bg-ink-800/60 px-2 py-1.5 text-xs">
      <div className="text-gray-200">💬 {a.summary_ko}</div>
      {a.highlights.length > 0 && (
        <ul className="text-[11px] text-emerald-300">
          {a.highlights.map((h, i) => (
            <li key={i}>+ {h}</li>
          ))}
        </ul>
      )}
      {a.concerns.length > 0 && (
        <ul className="text-[11px] text-rose-300">
          {a.concerns.map((h, i) => (
            <li key={i}>− {h}</li>
          ))}
        </ul>
      )}
      {a.extra_opportunities.length > 0 && (
        <ul className="text-[11px] text-sky-300">
          {a.extra_opportunities.map((o, i) => (
            <li key={i}>
              ◇ {o.idea} <span className="text-gray-500">({o.confidence})</span>
            </li>
          ))}
        </ul>
      )}
      <div className="flex gap-1 text-[10px] text-gray-500">
        <Pill>{r.model}</Pill>
        {r.cached ? <Pill>캐시</Pill> : <span>{(r.latencyMs / 1000).toFixed(1)}초</span>}
        <span>· 숫자는 계산 엔진 결과만 인용</span>
      </div>
    </div>
  );
}
