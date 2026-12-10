// 설정 창 (§F7). 사용자 설정은 settings.json, 시즌 설정 값 덮어쓰기는 configOverrides 에 바뀐 키만 저장한다.
import { useEffect, useState, type ReactNode } from "react";
import { api } from "../../lib/api";
import type { RuntimeConfig } from "../../bindings/RuntimeConfig";
import type { UserSettings } from "../../bindings/UserSettings";
import type { AppStatus } from "../../bindings/AppStatus";
import { Button, Card } from "../../components/ui";

type Overrides = Record<string, Record<string, unknown>>;

function Field({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <label className="grid grid-cols-[180px_1fr] items-center gap-3 py-1 text-xs">
      <span className="text-gray-400">
        {label}
        {hint && <span className="block text-[10px] text-gray-600">{hint}</span>}
      </span>
      <span>{children}</span>
    </label>
  );
}

const input = "w-full rounded border border-ink-600 bg-ink-850 px-2 py-1 text-xs text-gray-200 outline-none focus:border-gold-500";

export function Settings() {
  const [s, setS] = useState<UserSettings | null>(null);
  const [cfg, setCfg] = useState<RuntimeConfig | null>(null);
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [ov, setOv] = useState<Overrides>({});
  const [msg, setMsg] = useState<string | null>(null);

  useEffect(() => {
    (async () => {
      const [u, c, st] = await Promise.all([api.settings(), api.runtimeConfig(), api.appStatus()]);
      setS(u);
      setCfg(c);
      setStatus(st);
      setOv((u.configOverrides as Overrides) ?? {});
    })().catch((e) => setMsg(String(e)));
  }, []);

  if (!s || !cfg) return <div className="p-4 text-xs text-gray-400">{msg ?? "불러오는 중…"}</div>;

  // 덮어쓴 값 → 없으면 현재 실효값
  const get = <T,>(section: string, key: string, fallback: T): T => (ov[section]?.[key] as T) ?? fallback;
  const set = (section: string, key: string, value: unknown) => setOv((o) => ({ ...o, [section]: { ...(o[section] ?? {}), [key]: value } }));
  const resetOv = (section: string, key: string) =>
    setOv((o) => {
      const sec = { ...(o[section] ?? {}) };
      delete sec[key];
      return { ...o, [section]: sec };
    });

  const save = async () => {
    try {
      const clean: Overrides = {};
      for (const [k, v] of Object.entries(ov)) if (v && Object.keys(v).length) clean[k] = v;
      await api.saveSettings({ ...s, configOverrides: clean });
      setMsg("저장했습니다. (단축키·LLM 변경은 바로 반영)");
      setCfg(await api.runtimeConfig());
    } catch (e) {
      setMsg(`저장 실패: ${e}`);
    }
  };

  const num = (v: string) => (v.trim() === "" ? undefined : Number(v));

  return (
    <div className="h-full overflow-y-auto p-4">
      <div className="mx-auto max-w-2xl space-y-3">
        <div className="flex items-center justify-between">
          <h1 className="text-sm font-bold text-gold-400">설정</h1>
          <div className="flex items-center gap-2">
            {msg && <span className="text-[11px] text-gray-400">{msg}</span>}
            <Button variant="primary" onClick={save}>
              저장
            </Button>
          </div>
        </div>

        <Card title="단축키" right="예: Ctrl+D, Alt+D, Ctrl+Alt+D, Ctrl+Shift+Space">
          {(
            [
              ["price", "시세 (F2)"],
              ["analyze", "분석 (F3)"],
              ["craft", "강화 가이드 (F4)"],
              ["dashboard", "대시보드 창 토글 (F5)"],
            ] as const
          ).map(([k, label]) => (
            <Field key={k} label={label}>
              <input className={input} value={s.hotkeys[k]} onChange={(e) => setS({ ...s, hotkeys: { ...s.hotkeys, [k]: e.target.value } })} />
            </Field>
          ))}
          {status?.hotkeyErrors.map((e, i) => (
            <div key={i} className="text-[11px] text-amber-300">
              ⚠ {e}
            </div>
          ))}
          <div className="text-[11px] text-gray-500">오버레이 안에서 1/2/3 = 단계 전환, Esc = 닫기. EE2 기본 시세 키도 Ctrl+D 입니다.</div>
        </Card>

        <Card title="리그 · 표시">
          <Field label="리그 직접 선택" hint="비우면 자동 선택">
            <input className={input} list="leagues" value={s.leagueOverride} placeholder={status?.tradeLeague} onChange={(e) => setS({ ...s, leagueOverride: e.target.value })} />
            <datalist id="leagues">
              {status?.tradeLeagues.map((l) => (
                <option key={l} value={l} />
              ))}
            </datalist>
          </Field>
          <Field label="표시 언어" hint="클라이언트 언어는 자동 감지">
            <select className={input} value={s.displayLang} onChange={(e) => setS({ ...s, displayLang: e.target.value })}>
              <option value="auto">자동</option>
              <option value="ko">한국어</option>
              <option value="en">English</option>
            </select>
          </Field>
        </Card>

        <Card title="오버레이">
          <Field label={`투명도 (${Math.round(s.overlay.opacity * 100)}%)`}>
            <input type="range" min={0.5} max={1} step={0.01} value={s.overlay.opacity} onChange={(e) => setS({ ...s, overlay: { ...s.overlay, opacity: Number(e.target.value) } })} className="w-full" />
          </Field>
          <Field label="크기 (가로 × 세로)">
            <span className="flex gap-2">
              <input className={input} type="number" value={s.overlay.width} onChange={(e) => setS({ ...s, overlay: { ...s.overlay, width: Number(e.target.value) } })} />
              <input className={input} type="number" value={s.overlay.height} onChange={(e) => setS({ ...s, overlay: { ...s.overlay, height: Number(e.target.value) } })} />
            </span>
          </Field>
          <Field label="커서 기준 위치 (x, y)">
            <span className="flex gap-2">
              <input className={input} type="number" value={s.overlay.offsetX} onChange={(e) => setS({ ...s, overlay: { ...s.overlay, offsetX: Number(e.target.value) } })} />
              <input className={input} type="number" value={s.overlay.offsetY} onChange={(e) => setS({ ...s, overlay: { ...s.overlay, offsetY: Number(e.target.value) } })} />
            </span>
          </Field>
          <Field label="창 밖 클릭 시 닫기">
            <input type="checkbox" checked={s.overlay.closeOnBlur} onChange={(e) => setS({ ...s, overlay: { ...s.overlay, closeOnBlur: e.target.checked } })} />
          </Field>
        </Card>

        <Card title="시세 검색 (시즌 설정 덮어쓰기)">
          <Field label="수치 하한 비율" hint={`기본 ${cfg.price_check.stat_min_ratio}`}>
            <input className={input} type="number" step={0.01} value={get("price_check", "stat_min_ratio", cfg.price_check.stat_min_ratio) as number} onChange={(e) => set("price_check", "stat_min_ratio", num(e.target.value))} />
          </Field>
          <Field label="완화 단계 하한 비율">
            <input className={input} type="number" step={0.01} value={get("price_check", "relax_min_ratio", cfg.price_check.relax_min_ratio) as number} onChange={(e) => set("price_check", "relax_min_ratio", num(e.target.value))} />
          </Field>
          <Field label="최대 옵션 수">
            <input className={input} type="number" value={get("price_check", "max_stat_filters", cfg.price_check.max_stat_filters) as number} onChange={(e) => set("price_check", "max_stat_filters", num(e.target.value))} />
          </Field>
          <Field label="온라인 매물만">
            <input type="checkbox" checked={get("price_check", "online_only", cfg.price_check.online_only) as boolean} onChange={(e) => set("price_check", "online_only", e.target.checked)} />
          </Field>
          <Field label="div 표시 기준 (div)" hint="이 값 이상이면 div 로 표시">
            <input className={input} type="number" step={0.1} value={get("price_check", "divine_display_threshold", cfg.price_check.divine_display_threshold) as number} onChange={(e) => set("price_check", "divine_display_threshold", num(e.target.value))} />
          </Field>
        </Card>

        <Card title="LLM — Antigravity CLI (agy acp)" right={status?.llm.state}>
          <Field label="사용">
            <input type="checkbox" checked={get("llm", "enabled", cfg.llm.enabled) as boolean} onChange={(e) => set("llm", "enabled", e.target.checked)} />
          </Field>
          <Field label="실행 명령" hint="PATH 에 없으면 전체 경로">
            <input className={input} value={get("llm", "command", cfg.llm.command) as string} onChange={(e) => set("llm", "command", e.target.value)} />
          </Field>
          <Field label="모델 ID">
            <select className={input} value={get("llm", "model", cfg.llm.model) as string} onChange={(e) => set("llm", "model", e.target.value)}>
              {[...new Set([...cfg.llm.allowed_models, ...(status?.llm.availableModels ?? []), cfg.llm.model])].map((m) => (
                <option key={m} value={m}>
                  {m}
                </option>
              ))}
            </select>
          </Field>
          <Field label="시간 제한 (ms)">
            <input className={input} type="number" value={get("llm", "timeout_ms", cfg.llm.timeout_ms) as number} onChange={(e) => set("llm", "timeout_ms", num(e.target.value))} />
          </Field>
          <Field label="하루 호출 상한">
            <input className={input} type="number" value={get("llm", "daily_call_limit", cfg.llm.daily_call_limit) as number} onChange={(e) => set("llm", "daily_call_limit", num(e.target.value))} />
          </Field>
          <div className="text-[11px] text-gray-500">
            상태: {status?.llm.state} {status?.llm.lastError && `— ${status.llm.lastError}`} · 로그인: `{cfg.llm.login_hint}`
          </div>
        </Card>

        <Card title="데이터 수집 · 시세">
          <Field label="Craft of Exile 수집">
            <input type="checkbox" checked={get("craftofexile", "enabled", cfg.craftofexile.enabled) as boolean} onChange={(e) => set("craftofexile", "enabled", e.target.checked)} />
          </Field>
          <Field label="poe.ninja 빌드 수집 (ego-lite)">
            <input type="checkbox" checked={get("ninja_builds", "enabled", cfg.ninja_builds.enabled) as boolean} onChange={(e) => set("ninja_builds", "enabled", e.target.checked)} />
          </Field>
          <Field label="수집할 캐릭터 수">
            <input className={input} type="number" value={get("ninja_builds", "max_characters", cfg.ninja_builds.max_characters) as number} onChange={(e) => set("ninja_builds", "max_characters", num(e.target.value))} />
          </Field>
          <Field label="ego-browser 명령">
            <input className={input} value={get("ninja_builds", "ego_browser_command", cfg.ninja_builds.ego_browser_command) as string} onChange={(e) => set("ninja_builds", "ego_browser_command", e.target.value)} />
          </Field>
          <Field label="시세 폴링 주기 (분)" hint="poe.ninja 는 약 1시간마다 갱신">
            <input className={input} type="number" value={get("economy", "poll_interval_min", cfg.economy.poll_interval_min) as number} onChange={(e) => set("economy", "poll_interval_min", num(e.target.value))} />
          </Field>
          <Field label="기록 보관 (일)">
            <input className={input} type="number" value={get("economy", "history_retention_days", cfg.economy.history_retention_days) as number} onChange={(e) => set("economy", "history_retention_days", num(e.target.value))} />
          </Field>
        </Card>

        {Object.keys(ov).some((k) => Object.keys(ov[k] ?? {}).length) && (
          <Card title="덮어쓴 시즌 설정 값">
            <ul className="space-y-0.5 text-[11px]">
              {Object.entries(ov).flatMap(([sec, kv]) =>
                Object.entries(kv ?? {}).map(([k, v]) => (
                  <li key={`${sec}.${k}`} className="flex justify-between">
                    <span className="text-gray-300">
                      {sec}.{k} = {JSON.stringify(v)}
                    </span>
                    <button type="button" className="text-gray-500 hover:text-gray-200" onClick={() => resetOv(sec, k)}>
                      되돌리기
                    </button>
                  </li>
                )),
              )}
            </ul>
          </Card>
        )}
      </div>
    </div>
  );
}
