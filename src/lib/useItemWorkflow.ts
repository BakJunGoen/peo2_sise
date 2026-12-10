// 아이템 하나에 대한 분석 흐름: 로컬 분석(즉시) → 시세(거래소) → LLM 해설 / 강화 가이드(요청 시)
import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "./api";
import type { AnalyzeResponse } from "../bindings/AnalyzeResponse";
import type { CraftGuide } from "../bindings/CraftGuide";
import type { LlmResponse } from "../bindings/LlmResponse";
import type { PriceCheckResult } from "../bindings/PriceCheckResult";
import type { Stage } from "../bindings/Stage";

export interface WorkflowState {
  analysis: AnalyzeResponse | null;
  analysisError: string | null;
  price: PriceCheckResult | null;
  priceLoading: boolean;
  craft: CraftGuide | null;
  craftLoading: boolean;
  llm: LlmResponse | null;
  llmLoading: boolean;
}

const empty: WorkflowState = {
  analysis: null,
  analysisError: null,
  price: null,
  priceLoading: false,
  craft: null,
  craftLoading: false,
  llm: null,
  llmLoading: false,
};

export function useItemWorkflow(text: string | null, stage: Stage | null, opts: { autoPrice: boolean; autoCraft: boolean; autoLlm: boolean }) {
  const [s, setS] = useState<WorkflowState>(empty);
  const token = useRef(0);
  const patch = (t: number, p: Partial<WorkflowState>) => {
    if (t === token.current) setS((old) => ({ ...old, ...p }));
  };

  const loadCraft = useCallback(
    async (currentPrice?: number | null) => {
      if (!text) return;
      const t = token.current;
      patch(t, { craftLoading: true });
      try {
        const g = await api.craftGuide(text, stage ?? undefined, currentPrice ?? null, true);
        patch(t, { craft: g, craftLoading: false });
      } catch (e) {
        patch(t, { craftLoading: false, craft: null, analysisError: String(e) });
      }
    },
    [text, stage],
  );

  const reloadPrice = useCallback(async () => {
    if (!text) return;
    const t = token.current;
    patch(t, { priceLoading: true });
    try {
      const p = await api.priceCheck(text, stage ?? undefined);
      patch(t, { price: p, priceLoading: false });
    } catch (e) {
      patch(t, { priceLoading: false, analysisError: String(e) });
    }
  }, [text, stage]);

  const loadLlm = useCallback(
    async (price: PriceCheckResult | null) => {
      if (!text) return;
      const t = token.current;
      patch(t, { llmLoading: true });
      try {
        const r = await api.llmExplain(text, stage ?? undefined, price);
        patch(t, { llm: r, llmLoading: false });
      } catch (e) {
        patch(t, { llm: { ok: false, advice: null, error: String(e), cached: false, model: "", latencyMs: 0 }, llmLoading: false });
      }
    },
    [text, stage],
  );

  useEffect(() => {
    if (!text) {
      setS(empty);
      return;
    }
    const t = ++token.current;
    setS({ ...empty, priceLoading: opts.autoPrice });
    (async () => {
      try {
        const a = await api.analyze(text, stage ?? undefined);
        patch(t, { analysis: a });
      } catch (e) {
        patch(t, { analysisError: String(e), priceLoading: false });
        return;
      }
      let price: PriceCheckResult | null = null;
      if (opts.autoPrice) {
        try {
          price = await api.priceCheck(text, stage ?? undefined);
          patch(t, { price, priceLoading: false });
        } catch (e) {
          patch(t, { priceLoading: false, price: null, analysisError: String(e) });
        }
      }
      if (opts.autoLlm) loadLlmFor(t, price);
      if (opts.autoCraft) {
        patch(t, { craftLoading: true });
        try {
          const g = await api.craftGuide(text, stage ?? undefined, price?.valueEx ?? null, true);
          patch(t, { craft: g, craftLoading: false });
        } catch {
          patch(t, { craftLoading: false });
        }
      }
    })();

    async function loadLlmFor(tk: number, price: PriceCheckResult | null) {
      patch(tk, { llmLoading: true });
      try {
        const r = await api.llmExplain(text!, stage ?? undefined, price);
        patch(tk, { llm: r, llmLoading: false });
      } catch (e) {
        patch(tk, { llm: { ok: false, advice: null, error: String(e), cached: false, model: "", latencyMs: 0 }, llmLoading: false });
      }
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [text, stage, opts.autoPrice, opts.autoCraft, opts.autoLlm]);

  return { ...s, loadCraft, loadLlm, reloadPrice };
}
