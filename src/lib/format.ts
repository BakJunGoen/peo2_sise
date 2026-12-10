// 표시용 포맷 함수 (D5: 1 div 미만은 ex, 이상은 div)
import type { Stage } from "../bindings/Stage";

export function trimNum(v: number): string {
  const a = Math.abs(v);
  if (a >= 100) return v.toFixed(0);
  if (a >= 10) return v.toFixed(1).replace(/\.0$/, "");
  if (a >= 0.1) return v.toFixed(2).replace(/0+$/, "").replace(/\.$/, "");
  return v.toFixed(4).replace(/0+$/, "").replace(/\.$/, "");
}

export function formatPrice(valueEx: number | null | undefined, divineRate: number | null | undefined, thresholdDiv = 1): string {
  if (valueEx === null || valueEx === undefined || Number.isNaN(valueEx)) return "—";
  if (divineRate && divineRate > 0 && valueEx / divineRate >= thresholdDiv) return `${trimNum(valueEx / divineRate)} div`;
  return `${trimNum(valueEx)} ex`;
}

export function signed(text: string, v: number): string {
  return `${v >= 0 ? "+" : "-"}${text}`;
}

export function pct(v: number | null | undefined, digits?: number): string {
  if (v === null || v === undefined) return "—";
  const d = digits ?? (v > 0 && v < 0.1 ? 1 : 0);
  return `${(v * 100).toFixed(d)}%`;
}

export const STAGES: { key: Stage; label: string; short: string }[] = [
  { key: "starter", label: "리그 초반 (Starter)", short: "Starter" },
  { key: "mid", label: "미드 게임 (Mid)", short: "Mid" },
  { key: "end", label: "엔드 게임 (End)", short: "End" },
];

export function gradeColor(g: string | null | undefined): string {
  switch (g) {
    case "S":
      return "text-grade-s border-grade-s/60 bg-grade-s/10";
    case "A":
      return "text-grade-a border-grade-a/60 bg-grade-a/10";
    case "B":
      return "text-grade-b border-grade-b/60 bg-grade-b/10";
    default:
      return "text-grade-c border-grade-c/40 bg-grade-c/10";
  }
}

export function confidenceKo(c: string): string {
  return c === "high" ? "높음" : c === "mid" ? "보통" : "낮음";
}

export function riskKo(r: string): string {
  return r === "low" ? "낮음" : r === "mid" ? "보통" : "높음";
}

export function timeAgo(iso: string | null | undefined): string {
  if (!iso) return "없음";
  const t = Date.parse(iso);
  if (Number.isNaN(t)) return iso;
  const m = Math.round((Date.now() - t) / 60000);
  if (m < 1) return "방금";
  if (m < 60) return `${m}분 전`;
  const h = Math.round(m / 60);
  if (h < 48) return `${h}시간 전`;
  return `${Math.round(h / 24)}일 전`;
}
