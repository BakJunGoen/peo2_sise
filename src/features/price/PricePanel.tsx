import { openUrl } from "@tauri-apps/plugin-opener";
import type { PriceCheckResult } from "../../bindings/PriceCheckResult";
import { Button, Pill, Spinner } from "../../components/ui";
import { confidenceKo } from "../../lib/format";

export function PriceSummary({ price, loading }: { price: PriceCheckResult | null; loading: boolean }) {
  if (loading) return <Spinner label="거래소 검색 중…" />;
  if (!price) return <span className="text-gray-500">—</span>;
  if (price.mode === "unavailable") return <span className="text-gray-400">{price.error ?? "시세 없음"}</span>;
  return (
    <span className="flex flex-wrap items-center gap-1.5">
      <span className="num font-semibold text-gray-100">{price.display}</span>
      {price.rangeDisplay && <span className="num text-gray-400">({price.rangeDisplay})</span>}
      {price.mode === "trade" && <span className="text-gray-400">매물 {price.stats?.count ?? 0}</span>}
      <Pill tone={price.confidence === "high" ? "green" : price.confidence === "mid" ? "yellow" : "gray"}>신뢰도 {confidenceKo(price.confidence)}</Pill>
      {price.stalePrices && <Pill tone="yellow">시세 오래됨</Pill>}
      {price.rateLimitedSecs != null && <Pill tone="red">요청 제한 {price.rateLimitedSecs}초</Pill>}
    </span>
  );
}

export function PricePanel({ price, loading, onRetry }: { price: PriceCheckResult | null; loading: boolean; onRetry?: () => void }) {
  return (
    <div className="space-y-2 text-xs">
      <PriceSummary price={price} loading={loading} />
      {!loading && onRetry && price && (price.rateLimitedSecs != null || price.mode === "unavailable" || price.error) && (
        <Button onClick={onRetry} title="자동 재시도는 하지 않습니다 (요청 제한 준수)">
          다시 검색
        </Button>
      )}
      {price && price.mode === "trade" && (
        <>
          <div className="grid grid-cols-4 gap-1 text-center">
            {[
              ["최저", price.stats?.min],
              ["하위 25%", price.stats?.p25],
              ["중앙값", price.stats?.median],
              ["최고", price.stats?.max],
            ].map(([k, v]) => (
              <div key={k as string} className="rounded bg-ink-800 px-1 py-1">
                <div className="text-[10px] text-gray-500">{k as string}</div>
                <div className="num text-gray-200">{v != null ? `${(v as number).toFixed(1)} ex` : "—"}</div>
              </div>
            ))}
          </div>
          <div className="text-[11px] text-gray-400">
            검색 결과 {price.total}건 · 완화 단계 {price.relaxStep} · 요청 {price.requestsUsed}회{price.cached ? " · 캐시" : ""}
            {price.stats && price.stats.removedOutliers + price.stats.removedDuplicates > 0 && (
              <> · 제외 (중복 {price.stats.removedDuplicates}, 이상치 {price.stats.removedOutliers})</>
            )}
          </div>
          {price.filters.length > 0 && (
            <ul className="space-y-0.5">
              {price.filters.map((f) => (
                <li key={f.id} className="flex justify-between gap-2 text-[11px] text-gray-300">
                  <span className="truncate">{f.label}</span>
                  <span className="num shrink-0 text-gray-500">≥ {f.min?.toFixed(1)}</span>
                </li>
              ))}
            </ul>
          )}
          {price.webUrl && (
            <Button variant="primary" onClick={() => openUrl(price.webUrl!)}>
              거래소에서 열기
            </Button>
          )}
        </>
      )}
      {price?.notes.map((n, i) => (
        <div key={i} className="text-[11px] text-amber-300">
          ⚠ {n}
        </div>
      ))}
      {price?.error && price.mode !== "unavailable" && <div className="text-[11px] text-rose-300">{price.error}</div>}
    </div>
  );
}
