#!/usr/bin/env node
// =============================================================================
// PO2NFORCE data-builder (docs/PLANNING.md §10)
//
// 입력
//   ① Exiled Exchange 2 (MIT) renderer/public/data/{en,ko}/items.ndjson, stats.ndjson, client_strings.js
//      - gamedata.ee2_ref 로 버전 고정 (TBD 면 기본 브랜치 사용 + 경고)
//      - --ee2-dir <경로> 로 로컬 클론을 쓸 수 있음
//   ③ Craft of Exile poec_data.json, poec_common.json, poec_prices.json, poec_lang.{us,kr}.json
//      - 앱 안 수집기(collect::craftofexile)도 같은 파일을 받는다. 여기서는 오프라인 기본값으로 번들한다.
// 출력 (gamedata.data_dir, 기본 data/poe2-1.0/)
//   bases.json      베이스/유니크/재화 사전 (en/ko 이름, 분류, 태그, tradeTag)
//   stats.json      옵션 문장 ↔ stat ID 사전 (en/ko 매처, trade2 ID)
//   client_strings.{en,ko}.json  EE2 클라이언트 문구 (참고용, 파서는 Rust 쪽 포팅본 사용)
//   coe/*.json      Craft of Exile 원본 스냅샷 (JS 변수 대입 앞부분 제거 후 JSON)
//   manifest.json   출처 · 받은 시각 · 원본 버전 · 해시
//
// 사용법
//   node tools/data-builder/build.mjs                # 온라인 (캐시 우선)
//   node tools/data-builder/build.mjs --offline      # .cache 에 있는 것만 사용
//   node tools/data-builder/build.mjs --ee2-dir ../Exiled-Exchange-2 --refresh
// =============================================================================
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..", "..");
const args = process.argv.slice(2);
const flag = (n) => args.includes(n);
const opt = (n, d) => {
  const i = args.indexOf(n);
  return i >= 0 && args[i + 1] ? args[i + 1] : d;
};

const OFFLINE = flag("--offline");
const REFRESH = flag("--refresh");
const SEASON = opt("--season", process.env.PO2N_SEASON || "poe2-1.0");
const UA = "PO2NFORCE-data-builder/0.1 (personal use)";

// ---------------------------------------------------------------------------
// 시즌 설정 (TOML) 에서 필요한 키만 읽는다 — 의존성 없이 간단 파서 사용
// ---------------------------------------------------------------------------
function readSeason() {
  const file = join(root, "config", "seasons", `${SEASON}.toml`);
  const text = readFileSync(file, "utf8");
  const out = {};
  let section = "";
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.replace(/\s+#.*$/, "").trim();
    if (!line || line.startsWith("#")) continue;
    const sec = line.match(/^\[([^\]]+)\]$/);
    if (sec) { section = sec[1]; continue; }
    const kv = line.match(/^([A-Za-z0-9_]+)\s*=\s*(.+)$/);
    if (!kv) continue;
    let v = kv[2].trim();
    if (v.startsWith('"')) v = v.slice(1, v.indexOf('"', 1));
    out[`${section}.${kv[1]}`] = v;
  }
  return out;
}
const season = readSeason();
const env = (k) => process.env[`PO2N__${k.toUpperCase().replace(/\./g, "__")}`] || "";
const cfg = (k, d) => env(k) || season[k] || d;

const DATA_DIR = join(root, cfg("gamedata.data_dir", `data/${SEASON}`));
const EE2_REPO = cfg("gamedata.ee2_repo", "Kvan7/Exiled-Exchange-2");
const EE2_REF_RAW = cfg("gamedata.ee2_ref", "TBD");
const EE2_REF = EE2_REF_RAW === "TBD" ? "main" : EE2_REF_RAW;
const EE2_DATA_PATH = cfg("gamedata.ee2_data_path", "renderer/public/data/{lang}");
const EE2_DIR = opt("--ee2-dir", "");
const COE_BASE = cfg("craftofexile.base_url", "https://www.craftofexile.com");
const LANGS = ["en", "ko"];
const CACHE = join(here, ".cache");

const warnings = [];
const sha = (buf) => createHash("sha256").update(buf).digest("hex");

async function fetchText(url) {
  const res = await fetch(url, { headers: { "User-Agent": UA } });
  if (!res.ok) throw new Error(`${res.status} ${url}`);
  return await res.text();
}

/** 캐시 우선으로 원본을 가져온다 */
async function cached(name, url) {
  const p = join(CACHE, name);
  if (existsSync(p) && (!REFRESH || OFFLINE)) return readFileSync(p, "utf8");
  if (OFFLINE) throw new Error(`오프라인 모드인데 캐시에 없음: ${name}`);
  console.log("  ↓", url);
  const t = await fetchText(url);
  mkdirSync(dirname(p), { recursive: true });
  writeFileSync(p, t);
  return t;
}

async function ee2File(lang, file) {
  const rel = `${EE2_DATA_PATH.replace("{lang}", lang)}/${file}`;
  if (EE2_DIR) return readFileSync(join(EE2_DIR, rel), "utf8");
  return cached(`ee2/${EE2_REF}/${lang}/${file}`, `https://raw.githubusercontent.com/${EE2_REPO}/${EE2_REF}/${rel}`);
}

async function resolveEe2Commit() {
  if (EE2_DIR) {
    try {
      const { execFileSync } = await import("node:child_process");
      return execFileSync("git", ["-C", EE2_DIR, "rev-parse", "HEAD"], { encoding: "utf8" }).trim();
    } catch {
      return EE2_REF;
    }
  }
  if (OFFLINE) return EE2_REF;
  try {
    const t = await fetchText(`https://api.github.com/repos/${EE2_REPO}/commits/${EE2_REF}`);
    return JSON.parse(t).sha || EE2_REF;
  } catch (e) {
    warnings.push(`EE2 커밋 확인 실패: ${e.message}`);
    return EE2_REF;
  }
}

const ndjson = (t) => t.split(/\r?\n/).filter((l) => l.trim()).map((l) => JSON.parse(l));

// ---------------------------------------------------------------------------
// bases.json
// ---------------------------------------------------------------------------
function buildBases(itemsByLang) {
  const byRef = new Map();
  for (const it of itemsByLang.en) {
    const key = `${it.namespace}|${it.refName}|${it.unique?.base ?? ""}`;
    if (byRef.has(key)) continue;
    byRef.set(key, {
      ref: it.refName ?? it.name,
      ns: it.namespace,
      cat: it.craftable?.category ?? null,
      tags: it.tags ?? [],
      tradeTag: it.tradeTag ?? null,
      unique: it.unique?.base ?? null,
      map: it.map?.tier ?? null,
      names: { en: it.name },
    });
  }
  for (const lang of LANGS.filter((l) => l !== "en")) {
    for (const it of itemsByLang[lang]) {
      const key = `${it.namespace}|${it.refName}|${it.unique?.base ?? ""}`;
      const e = byRef.get(key);
      if (e) e.names[lang] = it.name;
    }
  }
  return [...byRef.values()];
}

// ---------------------------------------------------------------------------
// stats.json
// ---------------------------------------------------------------------------
function buildStats(statsByLang) {
  const byKey = new Map();
  const keyOf = (s) => s.id ?? `ref:${s.ref}`;
  for (const s of statsByLang.en) {
    const k = keyOf(s);
    if (byKey.has(k)) continue;
    byKey.set(k, {
      id: s.id ?? null,
      ref: s.ref,
      better: s.better ?? 1,
      trade: s.trade?.ids ?? {},
      matchers: { en: s.matchers.map(compactMatcher) },
    });
  }
  for (const lang of LANGS.filter((l) => l !== "en")) {
    for (const s of statsByLang[lang]) {
      const e = byKey.get(keyOf(s));
      if (e) e.matchers[lang] = s.matchers.map(compactMatcher);
    }
  }
  return [...byKey.values()];
}
function compactMatcher(m) {
  const o = { s: m.string };
  if (m.negate) o.negate = true;
  if (m.value !== undefined) o.value = m.value;
  return o;
}

// ---------------------------------------------------------------------------
// client_strings.js → JSON (정규식은 source 문자열로 저장)
// ---------------------------------------------------------------------------
async function buildClientStrings(lang, text) {
  const body = text.replace(/^[\s\S]*?export default/, "return ");
  // 신뢰된 고정 버전의 EE2 파일만 대상으로 한다 (개인용 빌드 도구)
  const obj = new Function(body)();
  const out = {};
  for (const [k, v] of Object.entries(obj)) out[k] = v instanceof RegExp ? { regex: v.source } : v;
  return out;
}

// ---------------------------------------------------------------------------
// Craft of Exile
// ---------------------------------------------------------------------------
const COE_FILES = {
  data: { path: "/json/poe2/main/poec_data.json", var: "poecd" },
  common: { path: "/json/poe2/poec_common.json", var: "poecc" },
  prices: { path: "/json/poe2/prices/poec_prices.json", var: "poecp" },
  lang_en: { path: "/json/poe2/lang/poec_lang.us.json", var: "poecl" },
  lang_ko: { path: "/json/poe2/lang/poec_lang.kr.json", var: "poecl" },
};

function stripJsVar(text, varName) {
  const i = text.indexOf("=");
  if (i < 0) throw new Error("JS 변수 대입 형식이 아님");
  const head = text.slice(0, i).trim();
  if (varName && !head.endsWith(varName)) warnings.push(`CoE 변수 이름이 예상과 다름: ${head} (예상 ${varName})`);
  return JSON.parse(text.slice(i + 1).trim().replace(/;\s*$/, ""));
}

async function coeVersions() {
  if (OFFLINE) return {};
  try {
    const html = await fetchText(`${COE_BASE}/?game=poe2`);
    const out = {};
    for (const [k, f] of Object.entries(COE_FILES)) {
      const file = f.path.split("/").pop().replace(/\./g, "\\.");
      const m = html.match(new RegExp(`${file}\\?v=(\\d+)`));
      if (m) out[k] = m[1];
    }
    return out;
  } catch (e) {
    warnings.push(`Craft of Exile 버전 확인 실패: ${e.message}`);
    return {};
  }
}

// ---------------------------------------------------------------------------
async function main() {
  console.log(`[data-builder] season=${SEASON} out=${DATA_DIR}`);
  if (EE2_REF_RAW === "TBD") warnings.push("gamedata.ee2_ref 가 TBD → EE2 기본 브랜치(main) 사용. 1.0 대응 커밋으로 고정 필요 (§17.5 #5)");
  mkdirSync(DATA_DIR, { recursive: true });
  const manifest = { schema: 1, season: SEASON, builtAt: new Date().toISOString(), sources: {}, outputs: {}, warnings };

  // ① EE2
  const commit = await resolveEe2Commit();
  const items = {}, stats = {};
  for (const lang of LANGS) {
    items[lang] = ndjson(await ee2File(lang, "items.ndjson"));
    stats[lang] = ndjson(await ee2File(lang, "stats.ndjson"));
    const cs = await buildClientStrings(lang, await ee2File(lang, "client_strings.js"));
    writeOut(`client_strings.${lang}.json`, cs);
  }
  manifest.sources.ee2 = { repo: EE2_REPO, ref: EE2_REF_RAW, commit, license: "MIT", local: EE2_DIR || null };
  writeOut("bases.json", { schema: 1, items: buildBases(items) });
  writeOut("stats.json", { schema: 1, stats: buildStats(stats) });

  // ③ Craft of Exile
  const versions = await coeVersions();
  mkdirSync(join(DATA_DIR, "coe"), { recursive: true });
  const coe = {};
  for (const [k, f] of Object.entries(COE_FILES)) {
    try {
      const v = versions[k] ?? "unknown";
      const text = await cached(`coe/${k}.${v}.js`, `${COE_BASE}${f.path}${versions[k] ? `?v=${versions[k]}` : ""}`);
      const json = stripJsVar(text, f.var);
      const rel = `coe/${k}.json`;
      writeOut(rel, json, false);
      coe[k] = { version: v, file: rel };
    } catch (e) {
      warnings.push(`Craft of Exile ${k} 실패: ${e.message}`);
    }
  }
  manifest.sources.craftofexile = { base: COE_BASE, files: coe, fetchedAt: new Date().toISOString() };
  try {
    const common = JSON.parse(readFileSync(join(DATA_DIR, "coe", "common.json"), "utf8"));
    manifest.sources.craftofexile.leagues = (common.leagues || []).map((l) => l.name);
  } catch { /* 없음 */ }

  manifest.outputs = outputs;
  writeFileSync(join(DATA_DIR, "manifest.json"), JSON.stringify(manifest, null, 2));
  console.log(`[data-builder] 완료. 경고 ${warnings.length}건`);
  for (const w of warnings) console.warn("  ⚠", w);
}

const outputs = {};
function writeOut(rel, obj, pretty = false) {
  const p = join(DATA_DIR, rel);
  mkdirSync(dirname(p), { recursive: true });
  const text = pretty ? JSON.stringify(obj, null, 2) : JSON.stringify(obj);
  writeFileSync(p, text);
  outputs[rel] = { bytes: Buffer.byteLength(text), sha256: sha(text) };
  console.log(`  ✓ ${rel} (${(Buffer.byteLength(text) / 1024).toFixed(0)} KB)`);
}

main().catch((e) => {
  console.error("[data-builder] 실패:", e);
  process.exit(1);
});
