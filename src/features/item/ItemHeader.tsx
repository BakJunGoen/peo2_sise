import type { ParsedItem } from "../../bindings/ParsedItem";
import { Pill } from "../../components/ui";

const RARITY_KO: Record<string, string> = {
  Normal: "일반",
  Magic: "마법",
  Rare: "희귀",
  Unique: "고유",
  Currency: "화폐",
  Gem: "젬",
  DivinationCard: "점술 카드",
  Quest: "퀘스트",
  Unknown: "?",
};

const RARITY_COLOR: Record<string, string> = {
  Normal: "text-gray-200",
  Magic: "text-sky-300",
  Rare: "text-yellow-300",
  Unique: "text-orange-400",
  Currency: "text-amber-200",
  Gem: "text-teal-300",
};

export function ItemHeader({ item }: { item: ParsedItem }) {
  const rare = item.rarity === "Rare" || item.rarity === "Magic";
  return (
    <div className="min-w-0">
      <div className={`truncate text-sm font-semibold ${RARITY_COLOR[item.rarity] ?? "text-gray-200"}`}>
        {item.name ? `${item.name} · ` : ""}
        {item.baseType}
      </div>
      <div className="mt-0.5 flex flex-wrap items-center gap-1 text-[11px] text-gray-400">
        {item.itemLevel != null && <span>ilvl {item.itemLevel}</span>}
        <span>· {RARITY_KO[item.rarity] ?? item.rarity}</span>
        {rare && item.flags.hasAdvanced && (
          <span>
            · 접두 {item.prefixCount}/{item.maxPrefixes} · 접미 {item.suffixCount}/{item.maxSuffixes}
          </span>
        )}
        {rare && !item.flags.hasAdvanced && <span>· 빈 칸 약 {item.openAffixes}</span>}
        {item.quality ? <span>· 퀄리티 {item.quality}%</span> : null}
        {item.flags.corrupted && <Pill tone="red">타락</Pill>}
        {item.flags.fractured && <Pill tone="blue">분열</Pill>}
        {item.flags.desecrated && <Pill tone="yellow">훼손</Pill>}
        {item.flags.unidentified && <Pill tone="yellow">미확인</Pill>}
        {!item.flags.hasAdvanced && rare && <Pill tone="yellow">티어 정보 없음</Pill>}
        <Pill>{item.lang.toUpperCase()}</Pill>
      </div>
    </div>
  );
}

export function ModList({ item }: { item: ParsedItem }) {
  return (
    <ul className="space-y-0.5 text-xs">
      {item.mods.map((m, i) => (
        <li key={i} className="flex items-baseline gap-1.5">
          <span className="w-12 shrink-0 text-[10px] uppercase text-gray-500">
            {m.kind === "Explicit" ? (m.generation === "prefix" ? "접두" : m.generation === "suffix" ? "접미" : "옵션") : m.kind}
          </span>
          {m.tier != null && <span className={`num w-6 shrink-0 text-[10px] ${m.tier <= 2 ? "text-gold-400" : "text-gray-500"}`}>T{m.tier}</span>}
          <span className={m.unmatched ? "text-rose-300" : "text-gray-200"} title={m.stats.map((s) => s.tradeId ?? "사전에 없음").join(", ")}>
            {m.stats.map((s) => s.text).join(" / ")}
          </span>
        </li>
      ))}
      {item.unknownLines.length > 0 && <li className="pt-1 text-[11px] text-rose-300">인식 못한 줄 {item.unknownLines.length}개 (로그 기록)</li>}
    </ul>
  );
}
