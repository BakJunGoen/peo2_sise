#!/usr/bin/env node
// =============================================================================
// poe.ninja 빌드 수집 스크립트 (docs/PLANNING.md §3.4) — ego-lite 브라우저에서 실행
//
//   ego-browser nodejs tools/collectors/ninja-builds.mjs --base https://poe.ninja --league <leagueUrl> \
//       --out <폴더> --max 200 --min-level 90 --delay 1500 --paths '<JSON>'
//
// 왜 브라우저인가: 빌드/캐릭터 API 는 Cloudflare 보안 확인이 걸려 있어 일반 HTTP 요청은 403.
// 브라우저 안에서 페이지를 연 뒤 같은 출처로 fetch 하면 통과한다.
//
// 브라우저 연결 방식 (위에서부터 시도):
//   1) ego-browser nodejs 런타임이 전역으로 주는 `browser` / `ego.browser` (Playwright 호환 API 가정)
//   2) 환경변수 EGO_CDP_URL (또는 PO2N_CDP_URL) 이 있으면 playwright-core 로 CDP 연결
//   3) playwright 의 chromium 을 창 모드로 실행 (사람 확인 체크박스는 직접 누름)
// ※ ego-lite 의 실제 API 는 설치 환경에서 확인 후 connectBrowser() 만 고치면 된다.
//
// 동작:
//   1. {base}{builds_page} 를 열고 보안 확인 통과를 기다린다 (최대 3분, 창에서 직접 확인 가능)
//   2. 페이지 리소스 목록에서 version_pattern 으로 {version} 을 찾는다
//   3. 캐릭터 링크(레벨 순)를 읽어 상위 N 명의 캐릭터 JSON 을 page 안 fetch 로 받는다 (요청 사이 delay)
//   4. <out>/<account>__<name>.json 으로 저장. 같은 캐릭터는 updatedUtc 가 바뀌었을 때만 다시 받는다
// =============================================================================
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const argv = process.argv.slice(2);
const arg = (n, d) => {
  const i = argv.indexOf(n);
  return i >= 0 && argv[i + 1] !== undefined ? argv[i + 1] : d;
};
const BASE = arg("--base", "https://poe.ninja");
const LEAGUE = arg("--league");
const OUT = arg("--out");
const MAX = Number(arg("--max", "200"));
const MIN_LEVEL = Number(arg("--min-level", "90"));
const DELAY = Number(arg("--delay", "1500"));
const PATHS = JSON.parse(arg("--paths", "{}"));
if (!LEAGUE || !OUT) {
  console.error("사용법: --league <leagueUrl> --out <폴더> 필수");
  process.exit(2);
}
const P = {
  builds_page: "/poe2/builds/{league_url}",
  character: "/api/protected/characters/poe2/builds/{version}/character?account={account}&name={name}&overview={league_url}&timeMachine=",
  version_pattern: "/api/protected/poe2/builds/([0-9a-f]{64})/search",
  ...PATHS,
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const fill = (t, o) => t.replace(/\{(\w+)\}/g, (_, k) => encodeURIComponent(o[k] ?? ""));

async function connectBrowser() {
  const g = globalThis;
  if (g.browser?.newPage) return { browser: g.browser, owned: false };
  if (g.ego?.browser?.newPage) return { browser: g.ego.browser, owned: false };
  const cdp = process.env.EGO_CDP_URL || process.env.PO2N_CDP_URL;
  let pw;
  try {
    pw = await import("playwright-core");
  } catch {
    try {
      pw = await import("playwright");
    } catch {
      throw new Error("브라우저 API 를 찾지 못함 (ego-browser 런타임 또는 playwright 필요)");
    }
  }
  if (cdp) return { browser: await pw.chromium.connectOverCDP(cdp), owned: false };
  return { browser: await pw.chromium.launch({ headless: false }), owned: true };
}

async function main() {
  mkdirSync(OUT, { recursive: true });
  const { browser, owned } = await connectBrowser();
  const context = browser.contexts?.()[0] ?? browser;
  const page = await context.newPage();
  const resources = [];
  page.on?.("request", (r) => resources.push(r.url()));

  const pageUrl = BASE + fill(P.builds_page, { league_url: LEAGUE });
  console.log("open", pageUrl);
  await page.goto(pageUrl, { waitUntil: "domcontentloaded", timeout: 120000 });

  // 보안 확인 통과 + search 요청 대기 (최대 3분)
  const re = new RegExp(P.version_pattern);
  let version = null;
  for (let i = 0; i < 180 && !version; i++) {
    const fromPerf = await page.evaluate(() => performance.getEntriesByType("resource").map((e) => e.name)).catch(() => []);
    for (const u of [...resources, ...fromPerf]) {
      const m = u.match(re);
      if (m) { version = m[1]; break; }
    }
    if (!version) await sleep(1000);
  }
  if (!version) throw new Error("{version} 을 찾지 못함 (보안 확인 미통과 또는 API 경로 변경 → 시즌 설정 [ninja_builds.paths] 확인)");
  console.log("version", version);

  // 캐릭터 링크 (/poe2/builds/<league>/character/<account>/<name>) — 페이지 순서 = 레벨 순
  const links = await page.evaluate(() =>
    [...document.querySelectorAll("a[href*='/character/']")].map((a) => ({ href: a.getAttribute("href"), text: a.textContent || "" })),
  );
  const chars = [];
  const seen = new Set();
  for (const l of links) {
    const m = l.href.match(/\/character\/([^/]+)\/([^/?#]+)/);
    if (!m) continue;
    const key = `${m[1]}/${m[2]}`;
    if (seen.has(key)) continue;
    const lv = Number((l.text.match(/\b(\d{2,3})\b/) || [])[1] || 100);
    if (lv && lv < MIN_LEVEL) continue;
    seen.add(key);
    chars.push({ account: decodeURIComponent(m[1]), name: decodeURIComponent(m[2]) });
    if (chars.length >= MAX) break;
  }
  console.log("characters", chars.length);

  let saved = 0, skipped = 0, failed = 0;
  for (const c of chars) {
    const file = join(OUT, `${c.account}__${c.name}.json`.replace(/[\\/:*?"<>|]/g, "_"));
    const url = BASE + fill(P.character, { version, account: c.account, name: c.name, league_url: LEAGUE });
    try {
      const json = await page.evaluate(async (u) => {
        const r = await fetch(u, { credentials: "include" });
        if (!r.ok) throw new Error("HTTP " + r.status);
        return await r.json();
      }, url);
      if (existsSync(file)) {
        try {
          const old = JSON.parse(readFileSync(file, "utf8"));
          if (old.updatedUtc && old.updatedUtc === json.updatedUtc) { skipped++; await sleep(DELAY); continue; }
        } catch { /* 덮어씀 */ }
      }
      writeFileSync(file, JSON.stringify(json));
      saved++;
    } catch (e) {
      failed++;
      console.error("fail", c.account, c.name, e.message);
    }
    await sleep(DELAY + Math.floor(Math.random() * 500));
  }
  console.log(JSON.stringify({ version, characters: chars.length, saved, skipped, failed }));
  if (owned) await browser.close();
}

main().catch((e) => {
  console.error(e.message || e);
  process.exit(1);
});
