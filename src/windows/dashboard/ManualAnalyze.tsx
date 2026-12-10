// 수동 붙여넣기 분석 (§F1 수동 모드) — 복사한 아이템 텍스트로 시세/분석/강화를 확인
import { useState } from "react";
import { api } from "../../lib/api";
import type { Stage } from "../../bindings/Stage";
import { useItemWorkflow } from "../../lib/useItemWorkflow";
import { Button, Card, Empty } from "../../components/ui";
import { ItemHeader, ModList } from "../../features/item/ItemHeader";
import { PricePanel } from "../../features/price/PricePanel";
import { AnalysisPanel } from "../../features/analysis/AnalysisPanel";
import { CraftPanel } from "../../features/craft/CraftPanel";
import { LlmPanel } from "../../features/llm/LlmPanel";

const SAMPLE = `Item Class: Rings
Rarity: Rare
Rune Loop
Prismatic Ring
--------
Requires: Level 45
--------
Item Level: 79
--------
{ Implicit Modifier — Elemental, Fire, Cold, Lightning, Resistance }
+8(7-10)% to all Elemental Resistances
--------
{ Prefix Modifier "Vaporous" (Tier: 3) — Defences }
+143(124-151) to Evasion Rating
{ Suffix Modifier "of the Wrestler" (Tier: 7) — Attribute }
+12(9-12) to Strength
{ Suffix Modifier "of the Penguin" (Tier: 7) — Elemental, Cold, Resistance }
+15(11-15)% to Cold Resistance`;

export function ManualAnalyze({ stage, divineRate, llmEnabled, initialText }: { stage: Stage; divineRate: number | null; llmEnabled: boolean; initialText?: string | null }) {
  const [draft, setDraft] = useState(initialText ?? "");
  const [text, setText] = useState<string | null>(initialText ?? null);
  const [withPrice, setWithPrice] = useState(false);
  const wf = useItemWorkflow(text, stage, { autoPrice: withPrice, autoCraft: false, autoLlm: false });
  const item = wf.analysis?.item ?? null;

  return (
    <div className="grid grid-cols-1 gap-3 lg:grid-cols-[340px_minmax(0,1fr)]">
      <Card title="아이템 텍스트 붙여넣기" right="게임에서 Ctrl+Alt+C 로 복사">
        <textarea
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          placeholder="Item Class: …"
          className="h-[calc(100vh-300px)] w-full resize-none rounded border border-ink-600 bg-ink-850 p-2 font-mono text-[11px] text-gray-200 outline-none focus:border-gold-500"
        />
        <div className="mt-2 flex flex-wrap items-center gap-1.5">
          <Button variant="primary" onClick={() => setText(draft.trim() || null)} disabled={!draft.trim()}>
            분석
          </Button>
          <label className="flex items-center gap-1 text-[11px] text-gray-400">
            <input type="checkbox" checked={withPrice} onChange={(e) => setWithPrice(e.target.checked)} /> 거래소 시세 포함
          </label>
          <Button onClick={() => draft.trim() && api.showManualCapture(draft.trim(), "analyze")} disabled={!draft.trim()}>
            오버레이로 보기
          </Button>
          <Button variant="ghost" onClick={() => setDraft(SAMPLE)}>
            예시
          </Button>
        </div>
      </Card>
      <div className="space-y-3">
        {!text && <Empty>아이템 텍스트를 붙여 넣고 “분석”을 누르세요.</Empty>}
        {wf.analysisError && <div className="rounded bg-rose-900/40 px-3 py-2 text-xs text-rose-200">{wf.analysisError}</div>}
        {item && (
          <>
            <Card title={<ItemHeader item={item} />}>
              <ModList item={item} />
            </Card>
            <div className="grid grid-cols-1 gap-3 xl:grid-cols-2">
              <Card title="분석 · 잠재력">{wf.analysis?.analysis && <AnalysisPanel a={wf.analysis.analysis} />}</Card>
              <Card title="시세" right={!withPrice && "체크 후 다시 분석"}>
                {withPrice ? <PricePanel price={wf.price} loading={wf.priceLoading} /> : <div className="text-xs text-gray-500">거래소 요청을 아끼려고 기본은 꺼 둠</div>}
              </Card>
            </div>
            <Card title="강화 가이드 + ROI">
              <CraftPanel g={wf.craft} loading={wf.craftLoading} divineRate={divineRate} onLoad={() => wf.loadCraft(wf.price?.valueEx ?? null)} />
            </Card>
            {llmEnabled && (
              <Card title="AI 해설" right={<Button onClick={() => wf.loadLlm(wf.price)}>해설 요청</Button>}>
                <LlmPanel r={wf.llm} loading={wf.llmLoading} enabled />
              </Card>
            )}
          </>
        )}
      </div>
    </div>
  );
}
