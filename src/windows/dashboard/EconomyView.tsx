// 재화 시세 대시보드 (§F5): 카테고리 탭, 이름·가격·변동·거래량, 즐겨찾기 고정, 시간별 추이 그래프
import { useEffect, useMemo, useState } from "react";
import { CartesianGrid, Line, LineChart, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";
import { api } from "../../lib/api";
import type { HistoryPoint } from "../../bindings/HistoryPoint";
import type { PriceSnapshot } from "../../bindings/PriceSnapshot";
import type { UserSettings } from "../../bindings/UserSettings";
import { Button, Card, Empty, Pill, Tabs } from "../../components/ui";
import { formatPrice, timeAgo, trimNum } from "../../lib/format";

export function EconomyView({ snap, settings, onSettings, lang }: { snap: PriceSnapshot | null; settings: UserSettings | null; onSettings: (s: UserSettings) => void; lang: "ko" | "en" }) {
  const [cat, setCat] = useState<string>("all");
  const [q, setQ] = useState("");
  const [sel, setSel] = useState<string | null>("divine");
  const [series, setSeries] = useState<HistoryPoint[]>([]);
  const div = snap?.rates?.divine ?? null;
  const favs = settings?.favorites ?? [];

  const cats = useMemo(() => {
    const s = new Set<string>();
    Object.values(snap?.items ?? {}).forEach((i) => i && s.add(i.category));
    return ["all", ...[...s].sort()];
  }, [snap]);

  const rows = useMemo(() => {
    const entries = Object.entries(snap?.items ?? {}).filter(([, v]) => v) as [string, NonNullable<PriceSnapshot["items"][string]>][];
    const ql = q.trim().toLowerCase();
    return entries
      .filter(([id, v]) => (cat === "all" || v.category === cat) && (!ql || id.includes(ql) || (v.name.en ?? "").toLowerCase().includes(ql) || (v.name.ko ?? "").includes(q.trim())))
      .sort((a, b) => {
        const fa = favs.includes(a[0]) ? 1 : 0;
        const fb = favs.includes(b[0]) ? 1 : 0;
        return fb - fa || b[1].value - a[1].value;
      });
  }, [snap, cat, q, favs]);

  useEffect(() => {
    if (!sel) return;
    api.priceHistory(sel).then(setSeries).catch(() => setSeries([]));
  }, [sel, snap?.fetchedAt]);

  const toggleFav = (id: string) => {
    if (!settings) return;
    const f = favs.includes(id) ? favs.filter((x) => x !== id) : [...favs, id];
    const s = { ...settings, favorites: f };
    onSettings(s);
    api.saveSettings(s).catch(() => {});
  };

  if (!snap) return <Empty>재화 시세가 아직 없습니다. 상단의 “시세 새로고침”을 누르세요.</Empty>;
  const selItem = sel ? snap.items[sel] : null;

  return (
    <div className="grid grid-cols-1 gap-3 xl:grid-cols-[minmax(0,1fr)_360px]">
      <Card
        title={
          <span className="flex items-center gap-2">
            재화 시세 <Pill>{snap.source}</Pill> <span className="text-xs font-normal text-gray-400">{snap.league}</span>
          </span>
        }
        right={`갱신 ${timeAgo(snap.fetchedAt)} · ${Object.keys(snap.items).length}종`}
      >
        <div className="mb-2 flex flex-wrap items-end gap-2">
          <div className="min-w-0 flex-1">
            <Tabs value={cat} onChange={setCat} items={cats.map((c) => ({ key: c, label: c === "all" ? "전체" : c }))} />
          </div>
          <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="검색 (영/한)" className="w-40 rounded border border-ink-600 bg-ink-850 px-2 py-1 text-xs outline-none focus:border-gold-500" />
        </div>
        <div className="max-h-[calc(100vh-260px)] overflow-auto">
          <table className="w-full text-xs">
            <thead className="sticky top-0 bg-ink-900 text-[11px] text-gray-500">
              <tr>
                <th className="w-6" />
                <th className="py-1 text-left">이름</th>
                <th className="text-right">가격</th>
                <th className="text-right">ex</th>
                <th className="text-right">변동</th>
                <th className="text-right">거래량(ex)</th>
              </tr>
            </thead>
            <tbody>
              {rows.map(([id, v]) => (
                <tr key={id} onClick={() => setSel(id)} className={`cursor-pointer border-t border-ink-800 hover:bg-ink-800/60 ${sel === id ? "bg-ink-800" : ""}`}>
                  <td>
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        toggleFav(id);
                      }}
                      className={favs.includes(id) ? "text-gold-400" : "text-gray-600 hover:text-gray-300"}
                    >
                      ★
                    </button>
                  </td>
                  <td className="py-1">
                    <div className="text-gray-200">{(lang === "ko" ? v.name.ko : null) ?? v.name.en ?? id}</div>
                    {lang === "ko" && v.name.ko && <div className="text-[10px] text-gray-500">{v.name.en}</div>}
                  </td>
                  <td className="num text-right text-gray-100">{formatPrice(v.value, div)}</td>
                  <td className="num text-right text-gray-400">{trimNum(v.value)}</td>
                  <td className={`num text-right ${v.change24h > 0 ? "text-emerald-300" : v.change24h < 0 ? "text-rose-300" : "text-gray-500"}`}>
                    {v.change24h > 0 ? "+" : ""}
                    {v.change24h.toFixed(1)}%
                  </td>
                  <td className="num text-right text-gray-500">{trimNum(v.volume)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </Card>
      <div className="space-y-3">
        <Card title="주요 환율">
          <div className="grid grid-cols-2 gap-2 text-center text-xs">
            <div className="rounded bg-ink-800 py-2">
              <div className="text-gray-500">1 Divine</div>
              <div className="num text-lg text-gold-400">{div ? `${trimNum(div)} ex` : "—"}</div>
            </div>
            <div className="rounded bg-ink-800 py-2">
              <div className="text-gray-500">1 Chaos</div>
              <div className="num text-lg text-gray-200">{snap.rates?.chaos ? `${trimNum(snap.rates.chaos)} ex` : "—"}</div>
            </div>
          </div>
        </Card>
        <Card title={selItem ? `${(lang === "ko" ? selItem.name.ko : null) ?? selItem.name.en ?? sel} 추이` : "추이"} right={`${series.length}개 스냅샷`}>
          {series.length < 2 ? (
            <Empty>기록이 2개 이상 쌓이면 그래프가 보입니다 (1시간 단위 스냅샷, 14일 보관)</Empty>
          ) : (
            <div className="h-56">
              <ResponsiveContainer width="100%" height="100%">
                <LineChart data={series.map((p) => ({ t: new Date(p.ts).toLocaleString("ko-KR", { month: "numeric", day: "numeric", hour: "numeric" }), v: p.value }))}>
                  <CartesianGrid stroke="#2a3044" strokeDasharray="3 3" />
                  <XAxis dataKey="t" tick={{ fill: "#6b7280", fontSize: 10 }} />
                  <YAxis tick={{ fill: "#6b7280", fontSize: 10 }} width={50} domain={["auto", "auto"]} />
                  <Tooltip contentStyle={{ background: "#11141d", border: "1px solid #3a4260", fontSize: 12 }} formatter={(v) => [`${trimNum(Number(v))} ex`, "가격"]} />
                  <Line type="monotone" dataKey="v" stroke="#d6a848" dot={false} strokeWidth={2} />
                </LineChart>
              </ResponsiveContainer>
            </div>
          )}
          {sel && (
            <div className="mt-2 flex justify-end">
              <Button variant="ghost" onClick={() => toggleFav(sel)}>
                {favs.includes(sel) ? "즐겨찾기 해제" : "즐겨찾기 고정"}
              </Button>
            </div>
          )}
        </Card>
      </div>
    </div>
  );
}
