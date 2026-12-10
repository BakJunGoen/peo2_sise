# PO2NFORCE 기획서 — PoE2 아이템 분석 · 시세 · 강화 가이드 오버레이

| 항목 | 내용 |
|---|---|
| 문서 버전 | v0.3 (개인용 전환, Craft of Exile·poe.ninja 빌드 데이터 사용, LLM을 agy ACP로 변경) |
| 작성일 | 2026-12-10 |
| 대상 게임 | Path of Exile 2 **1.0** (2026-12-11 출시, 런칭 리그 "Conquerors of Wraeclast") · PC, Windows 우선 |
| 시즌 설정 | `config/seasons/poe2-1.0.toml` (시즌마다 바뀌는 값), `.env.example` (환경변수) — §17 |
| 기술 스택 | Rust + Tauri v2 / React + TypeScript / Tailwind CSS (Astryx는 평가 후 결정) |
| LLM | **로컬에 로그인된 Antigravity CLI(`agy acp`)를 ACP(Agent Client Protocol)로 호출** — API 키 없음. 기본 모델 `gemini-4-hydrogen-low`, 설정에서 변경 (§7) |
| 사용 범위 | **개인용** (배포·공개 안 함) — §1.4 |
| 참조 오픈소스 | **Exiled Exchange 2 (MIT)** — 파서, 한/영 번역 사전, 거래소 쿼리 로직 |

---

## 0. 한 줄 요약

> 게임 안에서 아이템에 마우스를 올리고 단축키를 누르면, **지금 리그 단계(Starter / Mid / End)** 기준으로
> ① 대략 얼마인지(시세), ② 쓸 만한 베이스인지·잠재력이 있는지(분석), ③ 어떻게 강화하면 얼마를 써서 얼마를 벌 수 있는지(강화 가이드)를
> 한 화면에 보여주는 오버레이 앱.

---

## 1. 배경과 목표

### 1.1 문제
- 기존 오버레이(Exiled Exchange 2, Awakened PoE Trade, Sidekick)는 **"지금 얼마냐"(시세)** 에 집중한다.
- 실제 유저가 고민하는 건 그 다음이다.
  - "이거 **그냥 팔까, 강화해서 팔까?**"
  - "이 베이스가 **고레벨 유저들이 실제로 쓰는** 베이스인가?"
  - "시즌 초반인데, **지금 이 타이밍에** 비싼 옵션인가?" (예: 초반엔 이속 장화가 비쌈)
  - "강화하면 **재화가 얼마나 들고, 확률은 몇 %고, 손익분기는** 어디인가?"

### 1.2 목표
1. 단축키 한 번으로 아이템을 읽고 **1초 안에** 1차 결과(로컬 분석)를 보여준다.
2. 리그 단계별로 **판단 기준을 다르게** 적용한다 (Starter / Mid / End 프로필).
3. 강화 경로마다 **예상 비용, 성공 확률, 예상 회수금, 기대 이익**을 숫자로 보여준다.
4. 재화 시세를 주기적으로 가져와 대시보드에 보여주고, **JSON으로 저장해서** 모든 계산에 쓴다.
5. 한국어 클라이언트와 영어 클라이언트를 모두 지원한다.

### 1.3 비목표 (하지 않는 것)
- 게임 안 입력 자동화(자동 크래프팅, 매크로, 자동 거래). **단축키 1회 = 서버 요청/입력 1회** 원칙을 지킨다 (§12 정책 준수).
- 게임 메모리 읽기, 패킷 분석.
- 첫 버전에서 PoE1 지원 (구조는 열어두되 범위에서 뺀다).
- 빌드 플래너 기능 (Path of Building 영역).

### 1.4 사용 범위: 개인용 (배포·공개 안 함)
- 이 앱은 **본인 PC에서 본인만 쓴다.** 배포, 공개 저장소, 판매 계획이 없다.
- 그래서 다음 데이터를 **직접 수집해서 쓴다** (외부 공개를 전제로 한 제약을 적용하지 않음):
  - **Craft of Exile 데이터** — 모드 풀, 티어, **가중치**, 에센스, 룬, 한국어 사전 (§3.3)
  - **poe.ninja 빌드 데이터** — 고레벨 캐릭터의 장비 베이스 사용률 (§3.4)
- 배포를 전제로 했던 항목은 뺀다: 원격 데이터 배포 서버와 서명, 자동 업데이트, 클로즈드 베타, 크래시 리포트·동의 화면, 단축키 충돌 안내 마법사.
- **그대로 지키는 것**: 게임 안 자동화 금지, 거래소·poe.ninja·Craft of Exile 요청 횟수 최소화(캐시 필수). 개인용이어도 게임 계정 제재와 IP 차단 위험은 같다.

---

## 2. 사용자와 주요 시나리오

### 2.1 사용자
| 페르소나 | 설명 | 주로 쓰는 기능 |
|---|---|---|
| 리그 스타터 | 시즌 초반, 재화가 적다. 떨어진 템을 빨리 팔고 싶다. | 시세, Starter 분석 |
| 미드 파머 | 맵핑하며 레어템을 걸러 판다. 가끔 싸게 강화해서 이득을 본다. | 분석/잠재력, 강화 가이드 |
| 크래프터 | 고가 베이스를 사서 강화해 판다. 기대값이 중요하다. | 강화 가이드, ROI, 재화 대시보드 |

### 2.2 핵심 시나리오
1. **줍고 거르기**: 레어 장화 위에서 `분석` 단축키 → "Starter 기준 S등급: 이속 30%(T1) + 저항 2줄, 빈 접두 1칸. 바로 판매 추천, 예상 15~25 ex".
2. **팔까/강화할까**: ilvl 82 베이스 + T1 옵션 2개 → `강화 가이드` 단축키 → "Exalted 3회 + Omen 경로: 예상 비용 4.2 div, 성공 18%, 성공 시 예상가 30 div, 기대 이익 +1.1 div (위험 높음)".
3. **재화 확인**: 대시보드에서 Divine ↔ Exalted 환율, Omen·Essence 가격 추이 확인.

---

## 3. 참조 오픈소스와 라이선스 (필수 기록)

### 3.1 Exiled Exchange 2 (EE2) — 핵심 참조
- 저장소: https://github.com/Kvan7/Exiled-Exchange-2
- 라이선스: **MIT** (GitHub API로 확인, 2026-12-10 기준). Awakened PoE Trade(SnosMe)의 포크다.
- 2026-12-10 기준으로도 활발히 업데이트되고 있다 → **데이터 갱신은 EE2를 상류(upstream)로 추적**한다.

**참조/포팅할 부분**

| EE2 경로 | 내용 | 우리 쪽 활용 |
|---|---|---|
| `renderer/src/parser/Parser.ts` | 클립보드 아이템 텍스트 → 구조화 아이템 파서 | Rust로 포팅 (`src-tauri/src/parser`) |
| `renderer/src/parser/ParsedItem.ts` | 파싱 결과 타입 | Rust 구조체 + TS 타입의 기준 |
| `renderer/src/parser/advanced-mod-desc.ts` | Ctrl+Alt+C 고급 설명 파싱 (접두/접미, 모드 이름, **Tier**, 태그, desecrated/rune/fractured 등) | 티어 기반 분석의 핵심 |
| `renderer/src/parser/stat-translations.ts`, `modifiers.ts` | 옵션 문장 → stat ID 매칭 | 거래소 쿼리, 모드 풀 매칭 |
| `renderer/src/parser/calc-base.ts`, `calc-q20.ts` | 베이스 수치, 품질 20% 환산 | 방어/공격 수치 비교 |
| `renderer/public/data/{en,ko,...}/items.ndjson` | 베이스 아이템 사전 (언어별) | 한/영 베이스 이름 매핑 |
| `renderer/public/data/{en,ko,...}/stats.ndjson` | 옵션 문장 ↔ stat ID 사전 (언어별) | **한/영 번역 사전** |
| `renderer/public/data/{lang}/client_strings.js` | 클라이언트 고정 문구 정규식 ("Item Level:", "희귀도:" 등) | 파서의 언어별 문구 |
| `renderer/src/web/price-check/filters/create-stat-filters.ts`, `create-presets.ts`, `pseudo/` | 시세 검색용 필터 자동 생성 (수치 범위, pseudo 합산) | 느슨한 검색 전략의 출발점 |
| `renderer/src/web/price-check/trade/pathofexile-trade.ts`, `RateLimiter.ts`, `Cache.ts` | trade2 API 쿼리, 요청 제한, 캐시 | Rust `trade` 모듈 설계 참고 |
| `main/src/shortcuts/HostClipboard.ts`, `Shortcuts.ts` | 단축키 → 복사 키 입력 → 클립보드 읽기/복원 흐름 | Rust `capture` 모듈 설계 참고 |
| `dataParser/` (Python) | 게임/거래소 데이터 → 앱 데이터 빌드 파이프라인 | 우리 `tools/data-builder` 설계 참고 |
| `renderer/specs/` | 파서/거래소 테스트 | **골든 테스트 픽스처로 재사용** |

**라이선스 준수 사항**
- MIT 고지 의무는 배포할 때 생기지만, 출처를 추적하기 쉽게 `THIRD_PARTY_NOTICES.md`에 EE2와 Awakened PoE Trade 저작권 문구를 남겨 둔다.
- EE2 저장소의 `AI_POLICY.md`를 확인하고, 그 정책이 포팅·기여 방식에 영향을 주는지 검토한다.
- EE2 데이터 파일은 **빌드 시점에 가져와 우리 포맷으로 변환**한다 (런타임에 EE2 저장소를 직접 부르지 않는다).

### 3.2 그 밖의 참조
| 출처 | 용도 | 주의 |
|---|---|---|
| Awakened PoE Trade | EE2의 원본, 오버레이 UX 참고 | PoE1 중심 |
| Sidekick | 기능 구성, UX 참고 | 라이선스는 사용 전에 확인 |
| **Craft of Exile** | **모드 풀·티어·가중치의 1순위 출처** (§3.3) | 개인용으로 직접 수집. 하루 1회 이하로 받아 캐시 |
| **poe.ninja Builds** | **고레벨 유저 장비 베이스 사용률** (§3.4) | 개인용으로 직접 수집. Cloudflare 보안 확인이 걸려 있음 |
| poe.ninja Economy API | 재화/스택형 아이템 시세 | 공식 지원 엔드포인트. 과도한 호출 시 차단됨 |
| pathofexile.com trade2 | 장비 시세 검색 | 응답 헤더 기반 요청 제한 준수 |
| PoE2DB (poe2db.tw) | 모드·베이스 정보를 사람이 확인할 때 참고, Craft of Exile 데이터가 늦을 때 보조 | — |
| 게임 데이터 파일 (Bundles/`.datc64`) | Craft of Exile 갱신이 늦을 때의 비상 수단 | 장기 과제 |

**출처 우선순위 (확정)**
- 모드 풀/가중치: Craft of Exile → (늦어지면) PoE2DB 참고 → (장기) 게임 데이터 직접 추출
- 고레벨 베이스 사용률: poe.ninja Builds → 거래소 수요 지표(보조) → 직접 관리 표(덮어쓰기용)
- 모든 데이터에 **출처, 받은 시각, 원본 버전(`?v=` 값 등)** 을 기록한다.

### 3.3 Craft of Exile 데이터 (2026-12-10 직접 확인)

Craft of Exile PoE2 페이지(`https://www.craftofexile.com/?game=poe2`)가 아래 JSON 파일을 불러온다.
파일 내용은 `poecd={...}`처럼 **JS 변수 대입 형태**라서, 첫 `=` 앞부분을 잘라내고 JSON으로 파싱한다.

| 파일 (기준 주소 `https://www.craftofexile.com/`) | 변수 | 크기 | 내용 |
|---|---|---|---|
| `json/poe2/main/poec_data.json` | `poecd` | 약 3.0MB | 핵심 데이터 (아래) |
| `json/poe2/lang/poec_lang.{us,kr,…}.json` | `poecl` | 약 135KB | 이름 사전. **한국어(`kr`) 있음** |
| `json/poe2/poec_common.json` | `poecc` | 약 120KB | 리그 목록, 언어 목록 등 공통 정보 |
| `json/poe2/prices/poec_prices.json` | `poecp` | 약 28KB | 리그별 재화 시세 (poe.ninja 리그 이름으로 색인). 재화 시세의 **보조 출처**로 쓴다 |

- 파일 주소 뒤의 `?v=<숫자>`는 캐시 무효화용 버전 값이다. 메인 HTML에서 이 값을 읽어 **바뀌었을 때만 다시 받는다.**
- 확인한 시점에 사이트의 리그 목록은 0.x 시즌 기준이었다. **1.0 데이터가 언제 반영되는지 확인해야 한다** (출시 당일 체크리스트 §17.5).

**`poec_data.json` 주요 구조**
| 키 | 내용 | 우리 쪽 활용 |
|---|---|---|
| `bgroups.seq[]` | 아이템 그룹 (Body Armours, Boots …), `max_affix`, 에센스·크래프팅 가능 여부 | 아이템 종류 매핑 |
| `bases.seq[]` | 크래프팅 기준 베이스 분류 (예: "Boots (DEX/INT)") | 모드 풀 단위 |
| `bitems.seq[]` | 실제 베이스 아이템 (`name_bitem`, `drop_level`, `id_base`) | 클립보드 베이스 이름 → `id_base` 연결 |
| `modifiers.seq[]` | 모드 (`id_modifier`, `affix` 접두/접미, `modgroups`, `mtypes` 태그, `name_modifier` 문장) | 모드 그룹 충돌, 태그(Omen/Essence 조건) |
| `tiers[mod_id][base_id][]` | 티어별 `ilvl`(최소 아이템 레벨), **`weighting`(가중치)**, `nvalues`(수치 범위) | **확률 계산의 핵심** (§6.2) |
| `basemods[base_id]` | 베이스별로 붙을 수 있는 모드 ID 목록 | 후보 모드 풀 |
| `modbases[mod_id]` | 모드별로 붙는 베이스 목록 | 역방향 조회 |
| `mgroups.seq[]` | 모드 출처 그룹 (Base, Desecrated, Essence …) | 일반 모드와 특수 모드 구분 |
| `mtypes.seq[]` | 모드 태그 정의 | 태그 이름 |
| `essences`, `socketables` | 에센스 효과, 룬/소켓 아이템 | 강화 방법 카탈로그 |

**클립보드 아이템 ↔ Craft of Exile 연결**
1. 클립보드 베이스 이름 (한국어면 EE2 `ko/items.ndjson`으로 영어 이름 변환) → `bitems.name_bitem` → `id_base`
2. 클립보드 옵션 문장 → EE2 `stats.ndjson`으로 stat 정규화 → `modifiers.name_modifier`(`#` 자리표시) 문장 매칭 + 고급 설명의 접두/접미·티어로 후보를 좁힘
3. 매칭 실패한 옵션은 "알 수 없는 모드"로 표시하고 확률 계산에서 빼며, 로그에 남겨 매칭 규칙을 보완한다.

### 3.4 poe.ninja 빌드 데이터 (2026-12-10 직접 확인)

poe.ninja 빌드·캐릭터 페이지는 **Cloudflare 보안 확인**이 걸려 있어 일반 HTTP 요청(curl, reqwest)은 403을 받는다.
**ego-lite 브라우저로 열면 통과**되는 것을 확인했고, 그 상태에서 페이지가 부르는 API를 아래처럼 확인했다.

| 엔드포인트 (기준 `https://poe.ninja`) | 형식 | 보안 확인 | 내용 |
|---|---|---|---|
| `/poe2/api/data/index-state` | JSON | 필요 없음 | `economyLeagues`, `buildLeagues`, `oldBuildLeagues` — 리그 이름, URL 이름(`url`), 하드코어·비공개 여부 |
| `/poe2/api/data/build-index-state` | JSON | 필요 없음 | 리그별 캐릭터 수, 직업 비율 |
| `/api/protected/poe2/builds/{version}/search?overview={leagueUrl}` | protobuf | **필요** | 빌드 검색 집계 (직업, 무기 조합, **유니크 아이템 사용률**, 스킬, 키스톤 …) + 캐릭터 목록 |
| `/api/lookup/poe2/builds/dictionary/{hash}` | 자체 바이너리(`NDIC`) | **필요** | 검색 결과의 숫자 ID → 이름 사전 (직업, 유니크, 스킬, 키스톤 …) |
| `/api/protected/characters/poe2/builds/{version}/character?account={account}&name={name}&overview={leagueUrl}&timeMachine=` | **JSON** | **필요** | 캐릭터 상세. **장비마다 `baseType`, `rarity`, `ilvl`, `inventoryId`(슬롯), 모드 ID(`mods.explicit[].id`)와 수치** |

- `{version}`은 리그 데이터 스냅샷 해시다 (예: `d29affdc…`). 고정값이 아니므로 **빌드 페이지를 열었을 때 페이지가 부른 search 주소에서 읽어 온다.**
- 검색 집계에는 **유니크 아이템** 사용률만 있다. **레어 장비의 베이스 사용률은 캐릭터 상세 JSON을 모아서 직접 센다.**
- 이 API들은 poe.ninja 내부용이라 예고 없이 바뀔 수 있다 → 경로 템플릿은 모두 시즌 설정 `[ninja_builds]`에 두고, 바뀌면 설정만 고친다.

**수집 방식 — ego-lite 브라우저 사용**
1. Rust가 하루 1회(데이터가 24시간보다 오래됐을 때) `ego-browser nodejs`로 수집 스크립트(`tools/collectors/ninja-builds.mjs`)를 실행한다.
2. 스크립트는 ego-lite에서 `https://poe.ninja/poe2/builds/{leagueUrl}`을 열어 보안 확인을 통과하고, 페이지의 리소스 목록에서 `{version}`을 얻는다.
3. 페이지 안에서 캐릭터 목록 링크(레벨 순)를 읽고, 상위 N명(기본 200명)의 캐릭터 JSON을 `page.fetch()`로 받는다 (요청 사이 1~2초 간격).
4. 결과 JSON을 `%APPDATA%/po2nforce/ninja/<season>/characters/`에 저장한다. 같은 캐릭터는 `updatedUtc`가 바뀌었을 때만 다시 받는다.
5. 보안 확인이 사람 확인(체크박스)을 요구하면 브라우저 창을 띄워 직접 누르게 한다.
- 대안: ego-lite를 쓸 수 없을 때는 Tauri의 숨김 WebView2로 같은 흐름을 실행한다 (구조는 동일).

**집계 → 메타 베이스 표 자동 생성**
- 슬롯(`inventoryId`)별로 `rarity`가 Rare인 장비의 `baseType` 사용 횟수와 비율, 평균 ilvl, **자주 붙은 모드 ID 상위 10개**를 센다.
- 직업·주요 스킬별로 나눈 표도 만든다 (예: "Lich가 쓰는 장갑 베이스").
- 결과: `meta/bases.<season>.json` (§F3-a). 모드 ID는 Craft of Exile·EE2 데이터와 연결해 "고레벨 유저가 많이 쓰는 옵션"을 프로필 규칙에 반영한다.

---

## 4. 기능 명세

### 4.0 기능 목록과 단축키 (기본값, 모두 바꿀 수 있음)

| ID | 기능 | 기본 단축키 | 입력 | 출력 위치 |
|---|---|---|---|---|
| F1 | 아이템 캡처 (공통) | — | 아래 단축키가 내부적으로 실행 | — |
| F2 | 시세 (느슨한 검색) | `Ctrl+D` | 아이템 | 오버레이 |
| F3 | 분석 (베이스 · 잠재력) | `Alt+D` | 아이템 + 현재 단계 | 오버레이 |
| F4 | 강화 가이드 + ROI | `Ctrl+Alt+D` | 아이템 + 현재 단계 + 재화 시세 | 오버레이 (확장 패널) |
| F5 | 재화 시세 대시보드 | `Ctrl+Shift+Space` (창 토글) | — | 메인 창 |
| F6 | 단계 전환 | 오버레이 안에서 `1` `2` `3` | — | 오버레이 상단 탭 |
| — | 오버레이 닫기 | `Esc` 또는 마우스가 벗어나면 | — | — |

- EE2와 같이 쓰는 사용자를 위해 **처음 실행할 때 단축키 충돌을 검사**하고 다른 조합을 추천한다 (EE2 기본 시세 키도 `Ctrl+D`).
- 세 기능은 **같은 캡처 결과를 공유**한다. 결과 창에서 탭으로 F2/F3/F4를 오갈 수 있으니, 단축키 하나만 써도 된다.

---

### F1. 아이템 캡처 (클립보드)

PoE2는 아이템 위에서 `Ctrl+C`를 누르면 아이템 정보를 구조화된 텍스트로 클립보드에 복사하고,
`Ctrl+Alt+C`를 누르면 **고급 설명**(접두/접미 구분, 모드 이름, **Tier**, 수치 범위)까지 복사한다. 이 기능을 그대로 쓴다.

**처리 흐름**
```
[사용자 단축키]
   → (1) 전면 창이 PoE2인지 확인 (프로세스/창 제목). 아니면 무시
   → (2) 현재 클립보드 내용 백업
   → (3) Ctrl+Alt+C 키 입력 1회 전송 (분석·강화에는 고급 설명이 필요)
   → (4) 클립보드 변경을 최대 300ms 동안 확인 (20ms 간격)
   → (5) 텍스트 확보 → 원래 클립보드 복원
   → (6) 파서 실행 → ParsedItem
   → (7) 오버레이에 결과 표시 (마우스 커서 근처)
```
- 고급 설명을 얻지 못하면 `Ctrl+C` 결과로 한 번 더 시도하고, 티어 정보 없이 분석한다 (UI에 "티어 정보 없음" 표시).
- 수동 모드: 사용자가 직접 복사한 텍스트를 대시보드 입력창에 붙여 넣어도 분석할 수 있다 (테스트·디버깅용).
- 클라이언트 언어 감지: 첫 줄 (`Item Class:` / 한국어 대응 문구)로 판단 → 해당 언어 사전을 쓴다. 결과 표시 언어는 설정에서 따로 고른다.

**파서 출력에 꼭 들어갈 필드**: 아이템 종류, 희귀도, 이름, 베이스 타입, 아이템 레벨, 품질, 요구 레벨/능력치,
방어/공격 수치, 소켓·룬(augment), 암시(implicit)/인챈트/일반 옵션 줄, 각 옵션의 접두/접미·모드 이름·티어·수치·범위,
fractured/desecrated/corrupted 여부, 빈 접두·접미 칸 수.

---

### F2. 시세 — 느슨한 거래소 검색

목적: 정확한 감정이 아니라 **"대충 이 정도 가치"** 를 빠르게 알려준다.

**아이템 유형별 처리**
| 유형 | 방법 |
|---|---|
| 재화, 에센스, 오멘, 조각 등 스택형 | 거래소를 부르지 않고 **로컬 재화 시세 JSON(F5)** 에서 바로 조회 |
| 유니크 | 이름 + 주요 옵션 수치 범위로 trade2 검색 |
| 레어/매직 장비 | 아래의 **단계적 완화 검색** |
| 일반(Normal) 베이스 | 베이스 타입 + ilvl 하한 + 품질로 검색 |

**단계적 완화 검색 (레어)**
1. 옵션마다 "가치 가중치"를 매긴다 (§6.1 룰 엔진 + 단계 프로필). 가치 높은 옵션 위주로 최대 N개(기본 4)를 고른다.
2. 저항·생명력 같은 옵션은 **pseudo 합산 필터**로 묶는다 (EE2 `pseudo/` 참고).
3. 수치 하한 = 현재 값 × 85% (설정 가능). ilvl은 해당 옵션 티어가 나오는 최소 레벨 이상으로 잡는다.
4. 결과가 10건보다 적으면 → 가치가 가장 낮은 옵션을 빼고, 하한을 80%로 낮춰 다시 검색한다.
5. **한 번 누를 때 최대 3번까지만** 요청한다 (요청 제한 예산 안에서).

**결과 계산**
- 가장 싼 매물 20건을 가져와 Exalted/Divine으로 환산한다 (F5 환율 사용).
- 가격 조작 대응: 같은 계정의 중복 매물을 빼고, IQR로 이상치를 제거한다.
- 표시: `최저`, `하위 25%`, `중앙값`, 매물 수, **신뢰도**(높음/보통/낮음 — 매물 수와 완화 단계로 판단).
- "거래소에서 열기" 버튼: 같은 쿼리를 브라우저로 연다.

**요청 제한**
- 응답 헤더 `X-Rate-Limit-Rules`, `X-Rate-Limit-Ip`, `X-Rate-Limit-Ip-State`, `Retry-After`를 읽어 **동적으로** 맞춘다. 고정값을 하드코딩하지 않는다.
- 같은 아이템 해시는 5분 동안 캐시한다.
- 제한에 걸리면 UI에 남은 대기 시간을 보여주고 자동 재시도는 하지 않는다.
- trade2 엔드포인트의 stat ID, 아이템 분류 목록은 `/api/trade2/data/*`에서 가져와 하루 단위로 캐시한다.
- 거래소 호스트는 클라이언트 언어별로 다르다: 영어 `www.pathofexile.com`, **한국어 `poe.kakaogames.com`** (EE2 `Config.ts` 기준). 호스트·경로·제한값은 모두 시즌 설정 `[trade]`에서 관리한다.
- 리그 ID는 출시 후에 확정되므로 `league.resolve = "auto"`로 `/api/trade2/data/leagues` 목록에서 자동 선택한다 (§17.4).

---

### F3. 분석 — 베이스 · 잠재력 판정

두 가지를 판단한다.

#### F3-a. 베이스 평가 ("고레벨 유저들이 실제로 쓰는 베이스인가")
- **메타 베이스 표**(`meta/bases.<season>.json`)와 비교한다. 이 표는 **poe.ninja 빌드 데이터에서 자동 생성**한다 (§3.4).
  - 슬롯(아이템 종류)마다: 베이스 타입, **사용률(%)**, 사용 캐릭터 수, 주로 쓰는 직업/스킬, 같이 붙은 상위 옵션, 등급
  - 등급 기준 (기본값, 시즌 설정 `[ninja_builds]`): 사용률 상위 3개 또는 10% 이상 = S, 3% 이상 = A, 그 밖에 등장 = B
- 보조 신호와 덮어쓰기:
  - **거래소 수요 지표**: ilvl 82 이상 일반/매직 베이스의 시세·매물 수 (빌드 데이터가 아직 적은 리그 첫날~이틀에 특히 유용)
  - **직접 관리 표**(`meta/bases.override.<season>.yaml`): 자동 결과를 고치거나 빈 곳을 채울 때만 쓴다
- 함께 확인하는 것:
  - **ilvl 기준**: 그 베이스에서 최상위 티어 옵션이 나올 수 있는 레벨인지. Craft of Exile `tiers`의 `ilvl` 값으로 **베이스·모드별로 계산**한다 (고정값 82는 데이터가 없을 때만).
  - 품질, 소켓 수, corrupted 여부.
- 리그 첫날처럼 빌드 데이터가 적을 때(기본: 집계 캐릭터 200명 미만)는 등급 옆에 "표본 적음"을 표시한다.

#### F3-b. 잠재력 판정 ("고가치 옵션이 있거나 강화할 가치가 있는가")
1. **룰 엔진(결정적, 로컬)** 이 먼저 점수를 낸다 → 결과를 즉시 표시 (§6.1).
2. **LLM(agy ACP, 기본 Gemini 4 Hydrogen)** 이 룰 엔진 결과와 아이템 정보를 받아 **한국어 해설과 추가 의견**을 단다 → 약 3초 뒤에 이어서 표시 (§7).

**출력 예시**
```
[Mid Game] 잠재력 A (78/100)
✔ 베이스: Expert Hexer's Robe — 메타 S, ilvl 82 (최상위 티어 가능)
✔ T1 최대 에너지 보호막 (접두) / T2 지능 (접미)
✔ 빈 칸: 접두 1, 접미 1  → 강화 여지 있음
✘ 저항 옵션 없음
→ 추천: 강화 가이드 확인 (기대 이익 +)
💬 AI: 에너지 보호막 빌드에서 수요가 높은 조합입니다. 접미에 저항을 붙이면 …
```

---

### F4. 강화 가이드 + 투자 대비 회수 예측

**사용자에게 보여줄 것**
1. **목표 아이템**: "이 베이스로 노릴 만한 최종 형태" 후보 1~3개 (예: T1 ES + T1 ES% + 저항 2줄).
2. **강화 경로**: 단계별 사용 재화, 단계별 성공 확률, 실패 시 대처 (예: 망하면 Annulment / 판매로 전환).
3. **예상 비용**: 평균, 중앙값(p50), 운 나쁜 경우(p90). 재화 단위와 Divine 환산을 함께 표시.
4. **성공 확률**: 정해진 예산 안에서 목표에 도달할 확률.
5. **회수 예측**: 목표 아이템의 예상 판매가 (F2 방식으로 "목표 스펙"을 거래소에 검색) + 중간에 멈췄을 때의 예상 판매가.
6. **판단**: `지금 그대로 팔기` vs `강화 후 팔기`의 기대 이익 비교, 위험도(분산) 표시.

**강화 방법 카탈로그 (데이터로 관리)**
PoE2의 강화 방식은 패치마다 바뀌므로, **코드가 아니라 `data/craft/methods.json`으로 관리**한다. 각 항목에 넣는 내용:
- 재화 ID, 이름(한/영), 적용 조건 (희귀도, 빈 칸, corrupted 여부 등)
- 효과 모델: `add_random_mod`, `remove_random_mod`, `reroll_one` (Chaos), `upgrade_rarity`, `reroll_values` (Divine), `guarantee_tag` (Essence/Omen) 등
- 보조 조건: 최소 모드 레벨 (Greater/Perfect 등급 재화), 접두/접미 강제 (Omen), 특정 태그 강제 등
- 시세 연결 키 (F5 JSON의 아이템 ID)

초기 카탈로그 범위 (MVP): Transmutation, Augmentation, Regal, Exalted(+Greater/Perfect), Chaos(+Greater/Perfect), Alchemy, Annulment, Divine, Essence 계열, 주요 Omen.
그다음: Fracturing, Desecration(Abyss 계열), Vaal(corruption 결과 분포), 그 밖의 리그 메커니즘.

**계산 방식** → §6.2

---

### F5. 재화 시세 대시보드 + JSON 저장

**데이터 출처**
- poe.ninja PoE2 Economy API (공식 문서 기준)
  - 리그 목록: `GET https://poe.ninja/poe2/api/economy/leagues`
  - 시세: `GET https://poe.ninja/poe2/api/economy/exchange/current/overview?league={league}&type={type}`
  - `type` 값 (Currency, Fragments, Essences, Omens 등)과 응답 형식은 구현 전에 공식 문서(https://poe.ninja/docs/api)로 확정한다.
- poe.ninja 데이터는 약 1시간마다 갱신되므로 **기본 폴링 주기는 30분**, 수동 새로고침은 5분에 한 번으로 제한한다.
  (엔드포인트·type 목록·주기는 모두 시즌 설정 `[economy]`에서 관리한다. 1.0 출시 전이라 `economy.types`는 `TBD`이며, 그동안 `types_fallback`을 쓴다.)
- 보조 출처 (선택): GGG 공식 Currency Exchange API (OAuth 필요) — 장기 검토.

**저장 구조**
```
%APPDATA%/po2nforce/
  prices/{league}/latest.json          ← 계산에 쓰는 현재 시세
  prices/{league}/history/2026-12-10T09.json   ← 시간별 스냅샷 (기본 14일 보관)
  cache/trade/…                        ← 거래소 응답 캐시
  settings.json
```

**latest.json 스키마**
```json
{
  "schema": 1,
  "league": "Conquerors of Wraeclast",
  "source": "poe.ninja",
  "fetchedAt": "2026-12-10T09:00:00Z",
  "baseCurrency": "exalted",
  "rates": { "divine": 312.5, "chaos": 9.8 },
  "items": {
    "exalted-orb":         { "name": { "en": "Exalted Orb", "ko": "엑잘티드 오브" }, "category": "Currency", "value": 1.0,   "volume": 152340, "change24h": 0.0 },
    "divine-orb":          { "name": { "en": "Divine Orb",  "ko": "신성한 오브" },   "category": "Currency", "value": 312.5, "volume": 20311,  "change24h": -1.8 },
    "omen-of-dextral-exaltation": { "category": "Omens", "value": 85.0, "volume": 412, "change24h": 5.2 }
  }
}
```
(리그 이름, 한국어 아이템 이름, 수치는 예시이며 실제 값은 EE2 `ko/items.ndjson` 사전과 API 응답으로 채운다.)

**대시보드 화면**
- 상단: 리그 선택, 마지막 갱신 시각, Divine ↔ Exalted 환율
- 표: 카테고리 탭 (재화 / 에센스 / 오멘 / 조각 …), 이름 · 가격 · 24시간 변동 · 거래량, 즐겨찾기 고정
- 그래프: 선택한 재화의 시간별 추이 (history 스냅샷 기반)
- **오래된 데이터 경고**: 마지막 갱신이 2시간을 넘으면 강화 가이드/ROI 결과에 "시세 오래됨" 배지를 붙인다.

---

### F6. 리그 단계 (Starter / Mid / End)

- 기본값은 **리그 시작 후 경과일로 자동 추천**한다: 0~7일 Starter, 8~30일 Mid, 31일 이후 End.
  (리그 시작 시각은 `league.start_at`, 경계값은 `stage.starter_until_day` / `stage.mid_until_day` — 시즌 설정에서 관리)
- 사용자는 언제든 직접 고를 수 있다 (오버레이 상단 탭, 키 `1` `2` `3`). 선택은 리그별로 저장한다.
- 단계는 **판단 기준(가중치 프로필)** 을 바꾼다. 사용자의 캐릭터 진행도가 아니라 **시장 상황**을 뜻한다는 점을 UI에 설명한다.

---

### F7. 설정
- 리그, 클라이언트 언어(자동 감지) / 표시 언어
- 단축키, 오버레이 위치·투명도·크기
- 시세 검색: 수치 하한 비율, 최대 옵션 수, 온라인 매물만 보기, 가격 단위
- LLM(agy ACP): 사용 여부, CLI 실행 명령(`agy acp`), 모델 ID(기본 `gemini-4-hydrogen-low`), 시간 제한, 하루 호출 상한, 연결 상태·로그인 상태 표시
- 데이터 수집: Craft of Exile·poe.ninja 빌드 수집 주기, 수집할 캐릭터 수, ego-lite 사용 여부
- 데이터: 시세 폴링 주기, 기록 보관 기간, 정적 데이터 업데이트 확인

---

## 5. 단계별 평가 프로필 (Starter / Mid / End)

규칙은 `data/rules/profiles/{starter,mid,end}.yaml`에 두고, 패치·리그마다 코드 수정 없이 고친다.

| 관점 | Starter (리그 초반) | Mid Game | End Game |
|---|---|---|---|
| 시장 특성 | 재화 부족, 기본 생존·이동 옵션 수요 폭발 | 맵핑 효율, 저항 맞추기, 빌드 핵심 옵션 | 완성형 아이템, 최상위 티어, 크래프팅 베이스 |
| 높게 치는 옵션 (예) | 장화 이동 속도(25%+), 생명력, 원소 저항, 스킬 레벨 +(무기/주문 계열), 물리 피해 무기 | 3중 저항, T1~T2 생명력/에너지 보호막, Spirit, 공격/시전 속도 | T1 여러 줄, 메타 빌드 핵심 옵션, fractured T1, 완벽한 수치 |
| 베이스 기준 | 레벨 요구가 낮고 바로 쓸 수 있는 것 | 중상위 베이스 | 메타 S 베이스 + ilvl 82 이상 등 최상위 티어 가능 |
| 강화 가이드 성향 | 싼 재화(Transmute/Aug/Regal/Essence)만, 예산 상한 낮게 | Exalted/Essence 위주, 중간 예산 | Omen, Greater/Perfect 등급, Fracture/Desecration 포함, 고예산 |
| "그냥 팔기" 기준 | 즉시 판매를 더 많이 추천 (빨리 재화 확보) | 기대 이익이 분명할 때만 강화 | 분산까지 고려한 기대값 기준 |

**프로필 규칙 예시 (YAML)**
```yaml
profile: starter
item_class_rules:
  Boots:
    - id: ms_boots
      when: { stat: "explicit.stat_movement_speed", min: 25 }
      score: +35
      reason_ko: "초반 이속 장화는 수요가 매우 높음"
    - id: ms_plus_res
      when:
        all:
          - { stat: "explicit.stat_movement_speed", min: 20 }
          - { pseudo: "pseudo_total_elemental_resistance", min: 60 }
      score: +20
global_rules:
  - id: open_affix
    when: { open_prefix_or_suffix: ">=1" }
    score: +5
  - id: tier1_any
    when: { tier: 1, count: ">=1" }
    score: +10
```
(stat ID는 trade2 / EE2 `stats.ndjson`의 ID를 그대로 쓴다. 위 ID는 형식 예시.)

---

## 6. 핵심 계산 로직

### 6.1 잠재력 점수 (룰 엔진)

```
score = Σ(규칙 점수) + 베이스 점수 + 티어 점수 + 빈 칸 보너스 + 시너지 보너스 − 감점
  - 베이스 점수:  메타 등급 S/A/B → +20/+10/+0, 최상위 티어 가능 ilvl → +10
  - 티어 점수:    옵션마다 (최대 티어 수 − 현재 티어 + 1) / 최대 티어 수 × 옵션 가치 가중치(프로필)
  - 빈 칸 보너스: 남은 접두/접미 칸 × 프로필 계수 (corrupted이면 0)
  - 시너지:       프로필에 정의한 조합 (예: 이속 + 저항 2줄)
  - 감점:         쓸모없는 옵션이 칸을 차지함, corrupted이면서 칸이 빔, 요구 능력치 불일치 등
→ 0~100으로 정규화 → 등급 S(85+) / A(70+) / B(50+) / C
```
- 결과에는 **점수 근거(맞은 규칙 목록)** 를 항상 함께 보여준다.
- PoE2 티어 번호는 EE2와 같이 "Tier 1 = 최상위"로 해석한다 (EE2 `FilterModifierTiers.vue` 기준). **실제 클라이언트 표기를 픽스처로 확인**한다.

### 6.2 강화 확률과 비용 계산

**① 무작위 옵션 추가 1회 (Exalted 등)**
```
대상 후보 = 아이템 종류·태그에 맞고,
            ilvl ≥ 모드 최소 레벨 (Greater/Perfect 재화면 최소 모드 레벨 조건 추가),
            이미 있는 옵션과 같은 모드 그룹이 아니며,
            빈 접두/접미 칸에 들어갈 수 있고,
            Omen 조건(접두만/접미만 등)을 만족하는 모드
P(목표 모드) = Σ w(목표 모드들) / Σ w(대상 후보 전체)
```
- 데이터: 후보 모드 = Craft of Exile `basemods[id_base]`, 가중치 w와 최소 레벨 = `tiers[mod_id][id_base][].weighting / .ilvl`, 같은 그룹 판정 = `modifiers.modgroups`, 태그 조건 = `modifiers.mtypes` (§3.3).

**② 여러 단계 경로**: 확률을 손으로 곱하면 실패 분기(망한 뒤 Annul, 다시 시도 등)를 다루기 어려우므로 **몬테카를로 시뮬레이션**을 기본으로 한다.
- Rust에서 기본 20,000회 시뮬레이션 (목표: 200ms 이하)
- 각 시행: 재화 사용 → 결과 상태 → 경로 규칙(성공/중단/복구)에 따라 다음 행동
- 결과: 성공률, 비용 분포 (평균/p50/p90), 중단했을 때 상태 분포

**③ 투자 대비 회수 (ROI)**
```
기대 회수금 = P(성공) × 목표 아이템 예상가
           + Σ P(중간 상태 i) × 중간 상태 i 예상가     (중간에 멈추고 판매)
기대 이익   = 기대 회수금 − 기대 비용 − 현재 아이템 판매가(기회비용)
```
- 목표 아이템 예상가 = F2 방식으로 "목표 스펙"을 거래소에 검색한 **하위 25% 가격** (보수적으로)
- 모든 재화 비용은 F5 `latest.json` 기준. 시세가 오래됐으면 경고를 띄운다.
- 표시 예: `투자 4.2 div → 예상 회수 5.3 div (기대 이익 +1.1 div) · 성공 18% · 손실 확률 61%`

**④ 검증**: 단순 사례(Exalted 1회 등)는 Craft of Exile 같은 공개 계산기 결과와 손으로 대조한 **회귀 테스트**를 만든다.

---

## 7. LLM 활용 — Antigravity CLI(`agy`) ACP

### 7.1 원칙
- **숫자는 LLM이 만들지 않는다.** 확률·비용·시세·점수는 모두 결정적 로직(§6)이 계산하고, LLM은 그 결과를 **해설하고 보완 의견**을 낸다 (환각 방지).
- LLM이 없어도 모든 기능이 돌아간다 (`agy`가 없거나, 로그인이 안 됐거나, 시간 제한을 넘기면 룰 엔진 결과만 표시).
- **API 키를 쓰지 않는다.** 이 PC에 설치되고 Google 계정으로 로그인된 **Antigravity CLI(`agy`)** 를 ACP(Agent Client Protocol)로 호출한다.

### 7.2 연결 방식 (2026-12-10 로컬에서 직접 확인)
| 항목 | 확인 결과 |
|---|---|
| 실행 | `agy acp` — ACP 서버를 stdio(JSON-RPC 2.0, 한 줄에 메시지 하나)로 띄움. 확인한 버전: CLI 1.5.25 / ACP 서버 1.5.28 |
| 인증 | `initialize` 응답의 `authMethods`에 `oauth-personal`(Google 로그인)이 있음. **이미 로그인돼 있으면 추가 인증 없이 바로 세션이 열림.** 로그인이 필요하면 터미널에서 `agy acp --login` 실행 |
| 세션 | `session/new { cwd, mcpServers: [] }` → `sessionId`와 `models.availableModels`, `currentModelId` 반환 (기본값은 `gemini-4-neon-high`라서 **반드시 바꿔야 함**) |
| 모델 변경 | `session/set_model { sessionId, modelId }` → 성공 시 빈 결과 `{}` |
| 질문 | `session/prompt { sessionId, prompt: [{type:"text", text}] }` → 끝나면 `stopReason: "end_turn"`과 토큰 사용량 반환 |
| 응답 받기 | `session/update` 알림의 `agent_message_chunk` 텍스트를 이어 붙임 (그 밖에 `usage_update`, `config_option_update` 등이 옴) |
| 권한 요청 | 에이전트가 도구를 쓰려 하면 `session/request_permission`이 옴 → **항상 거절(cancelled)로 응답** |
| 기타 기능 | `_meta.antigravity.systemPrompt.append` 지원 (시스템 프롬프트 덧붙이기), 세션 `close`/`resume`/`fork` 지원 |
| 측정 속도 | 초기화 0.6초, 세션 생성 2.6초, `gemini-4-hydrogen-low`로 짧은 질문 응답 2.8초 |
| 주의 | 짧은 질문에도 입력 토큰이 약 10,500개 잡힘 (에이전트 기본 프롬프트 포함). 계정 할당량은 `agy usage`로 확인 |

**사용 가능한 모델 (`agy models`, 2026-12-10)**
- Gemini 4 **Hydrogen** (`gemini-4-hydrogen-low|medium|high|xhigh`) — 요청서의 "gemini hydrogen". **가장 가벼운 모델이라 기본값으로 쓴다.**
- Gemini 4 Carbon (`low|medium|high`), Gemini 4 Neon (`low|medium|high|xhigh`), Orchestrator 계열, Claude Opus/Sonnet 5.5
- 기본: `gemini-4-hydrogen-low` (빠름) → 해설 품질이 부족하면 `gemini-4-hydrogen-medium`. 강화 경로 해설처럼 긴 분석은 설정에서 따로 고를 수 있게 한다 (`llm.model_deep`).
- Flash-Lite 계열은 `agy` 모델 목록에 없으므로 쓰지 않는다.

### 7.3 앱 안에서의 동작
```
앱 시작 (LLM 사용 켜짐)
  → agy acp 프로세스 실행 (작업 폴더 = %APPDATA%/po2nforce/llm-sandbox, 빈 폴더)
     옵션: --disable-telemetry, --sandbox  (agy help acp에 있는 플래그. ACP와 함께 쓸 때 동작은 구현 때 확인)
  → initialize (clientCapabilities: fs 읽기/쓰기 false, terminal false → 파일·터미널 접근 차단)
  → 세션 1개를 미리 만들어 두고 set_model 적용 ("예열")

단축키로 분석 요청
  → 예열된 세션에 session/prompt  (응답 약 3초, 룰 엔진 결과는 이미 화면에 있음)
  → agent_message_chunk를 모아 JSON 파싱 → 화면에 이어서 표시
  → 사용한 세션은 닫고, 다음 요청용 세션을 백그라운드에서 다시 예열
     (한 세션에 대화가 쌓이면 토큰이 늘어나므로 요청마다 새 세션)

프로세스가 죽거나 응답이 없으면 → 자동 재시작 1회, 그래도 실패하면 LLM 표시만 끔
```

### 7.4 프롬프트와 출력
- 입력: ParsedItem 요약 (원문 텍스트 + 구조화 JSON), 단계, 룰 엔진 결과, 시세 요약, 메타 베이스 정보
- 지시문은 `systemPrompt.append`로 넣고, "도구를 쓰지 말고 아래 JSON 형식으로만 답하라"고 명시한다.
- ACP에는 출력 스키마를 강제하는 옵션이 없으므로, 받은 텍스트를 **serde로 검증**하고 틀리면 1회만 다시 요청한다. 그래도 실패하면 룰 결과만 둔다.
  ```json
  { "summary_ko": "…", "highlights": ["…"], "concerns": ["…"],
    "extra_opportunities": [{ "idea": "…", "confidence": "low|mid|high" }],
    "recommendation": "sell_now|craft|hold|vendor" }
  ```
- 대안: JSON 형식이 자주 깨지면 `agy -p --output-format json --json-schema <파일> --model <모델>` (print 모드, 스키마 강제)를 요청마다 실행하는 방식으로 바꿀 수 있다. 속도는 실제로 재 보고 정한다.
- 시간 제한: 기본 10초 (`llm.timeout_ms`). 넘으면 결과를 버린다.
- 캐시: (아이템 해시 + 단계 + 시세 스냅샷 시각) 기준으로 24시간.
- 할당량 관리: 하루 호출 상한 (기본 300회), 같은 아이템 반복 호출 막기.

### 7.5 개인정보
- 보내는 데이터는 **아이템 텍스트와 계산 결과뿐**이다. 계정 이름, 캐릭터 이름, 판매자 정보는 넣지 않는다.
- 개인용이라 동의 화면은 두지 않고, 설정에서 켜고 끌 수만 있게 한다.

---

## 8. 시스템 구조

### 8.1 전체 구성
```
┌──────────────────────── Tauri App ─────────────────────────┐
│  React (WebView)                                            │
│   ├─ Overlay Window   (투명, 항상 위, 커서 근처, 클릭 통과 전환) │
│   ├─ Dashboard Window (재화 시세, 기록, 수동 분석)              │
│   └─ Settings Window                                        │
│            ▲ events / invoke ▼                              │
│  Rust Core                                                  │
│   ├─ capture   : 전역 단축키, 전면 창 확인, 키 입력 전송, 클립보드 │
│   ├─ parser    : 아이템 텍스트 → ParsedItem (EE2 포팅, 다국어)  │
│   ├─ gamedata  : 베이스/모드/stat/번역 사전 로딩 (빌드 산출물)   │
│   ├─ trade     : trade2 쿼리 생성, 요청 제한기, 캐시            │
│   ├─ economy   : poe.ninja 수집 스케줄러, JSON 스냅샷 저장       │
│   ├─ analysis  : 룰 엔진, 단계 프로필, 잠재력 점수              │
│   ├─ craft     : 방법 카탈로그, 확률 계산, 몬테카를로, ROI       │
│   ├─ collect   : Craft of Exile 데이터, poe.ninja 빌드 수집 스케줄러 │
│   ├─ llm       : ACP 클라이언트 (agy acp 자식 프로세스), 프롬프트, 캐시 │
│   └─ store     : 설정, SQLite 캐시, 로그                       │
└─────────────────────────────────────────────────────────────┘
   │ HTTPS               │ HTTPS             │ HTTPS            │ stdio (JSON-RPC)    │ ego-browser nodejs
   pathofexile.com      poe.ninja         craftofexile.com   agy acp             ego-lite 브라우저
   /api/trade2          economy API       (JSON 데이터)       (로컬 Google 로그인)  (poe.ninja 빌드, Cloudflare 통과)
```

### 8.2 주요 라이브러리 (후보)
| 영역 | Rust | 프론트 |
|---|---|---|
| 앱 | `tauri` v2, `tauri-plugin-global-shortcut`, `tauri-plugin-clipboard-manager`, `tauri-plugin-store` | React 18+, TypeScript, Vite |
| 입력/창 | `windows` crate (SendInput, GetForegroundWindow) 또는 `enigo` | — |
| 네트워크 | `reqwest`, `tokio` | TanStack Query (화면 상태) |
| 데이터 | `serde`, `serde_json`, `rusqlite` | Zustand (전역 상태) |
| 계산 | `rand` / `rand_xoshiro`, `rayon` (병렬 시뮬레이션) | — |
| LLM (ACP) | `agent-client-protocol` crate (ACP 타입/클라이언트) 또는 `tokio::process` + `serde_json`으로 직접 구현 | — |
| 수집 | `std::process::Command`로 `ego-browser nodejs` 실행, Node 수집 스크립트 (`tools/collectors/*.mjs`) | — |
| 로그 | `tracing` | — |
| UI | — | **Tailwind CSS (권장)**, 필요하면 Radix/shadcn 컴포넌트, 차트는 Recharts 등 |

> **UI 프레임워크 (결정 필요 D4)**: 오버레이는 투명 배경, 작은 번들, 빠른 첫 렌더가 중요하다.
> Tailwind를 기본으로 권장한다. Astryx는 번들 크기, 투명 창 렌더링, 컴포넌트 범위를 시험해 본 뒤 결정한다.

### 8.3 오버레이 동작 (Windows)
- PoE2는 **창 모드 / 테두리 없는 창 모드**에서만 오버레이가 보인다 (전체 화면 독점 모드는 안 됨) → 첫 실행 안내에 넣는다.
- 오버레이 창: `transparent`, `decorations: false`, `alwaysOnTop`, `skipTaskbar`, 포커스를 빼앗지 않게 띄운다.
- 마우스가 결과 창 밖으로 크게 벗어나거나 `Esc`를 누르면 닫는다. 고정 핀 버튼으로 계속 띄워 둘 수 있다.
- 여러 모니터와 DPI 배율을 고려해 커서 기준으로 위치를 계산한다.

### 8.4 파서 구현 방식 (결정 필요 D1)
| 안 | 장점 | 단점 |
|---|---|---|
| **A. Rust로 포팅 (권장)** | 분석·강화·거래소 로직이 모두 Rust에 있어 한 곳에서 처리. 대용량 사전(수 MB ndjson)을 한 번만 로딩 | 초기 포팅 비용. EE2 갱신을 따라가는 수작업 |
| B. EE2 TS 파서를 React 쪽에서 그대로 사용 | MVP가 가장 빠름. EE2 갱신을 따라가기 쉬움 | Rust 엔진이 파싱 결과를 프론트에서 받아야 함. 로직이 두 언어로 나뉨 |

권장: **A안**. EE2 `renderer/specs`의 테스트 케이스와 실제 클립보드 샘플을 **골든 테스트**로 옮겨, 포팅 정확도와 EE2 갱신 차이를 자동으로 잡는다.
MVP 일정이 급하면 B로 시작하고 M4 전에 A로 옮기는 것도 가능하다.

---

## 9. 데이터 모델 (요약)

```rust
pub struct ParsedItem {
    pub lang: Lang,                    // En, Ko, …
    pub item_class: String,            // 정규화된 내부 ID
    pub rarity: Rarity,                // Normal | Magic | Rare | Unique | Currency | Gem …
    pub name: Option<String>,
    pub base_type: BaseRef,            // gamedata 베이스 ID
    pub item_level: Option<u8>,
    pub quality: Option<u8>,
    pub requirements: Requirements,
    pub properties: ItemProps,         // 방어/공격 수치, Spirit 등
    pub augments: Vec<Augment>,        // 룬/소켓
    pub mods: Vec<ModLine>,
    pub flags: ItemFlags,              // corrupted, fractured, desecrated, mirrored, unidentified …
    pub open_prefixes: u8,
    pub open_suffixes: u8,
    pub raw_text: String,
}

pub struct ModLine {
    pub kind: ModKind,                 // Implicit | Explicit | Enchant | Rune | Desecrated | Fractured …
    pub generation: Option<Affix>,     // Prefix | Suffix
    pub mod_name: Option<String>,      // 고급 설명의 모드 이름
    pub tier: Option<u8>,
    pub tags: Vec<String>,
    pub stats: Vec<StatValue>,         // stat_id + value + (min, max) 범위
}

pub struct CraftPlan {
    pub target: TargetSpec,
    pub steps: Vec<CraftStep>,         // method_id, 조건, 실패 시 분기
    pub sim: SimResult,                // success_rate, cost_mean, cost_p50, cost_p90
    pub roi: RoiResult,                // expected_return, expected_profit, loss_probability
    pub price_snapshot_at: DateTime<Utc>,
}
```
TS 타입은 `ts-rs` 또는 `specta`로 Rust 구조체에서 자동 생성해 두 언어의 타입을 맞춘다.

---

## 10. 정적 데이터 파이프라인

```
tools/data-builder  (Node 또는 Python 스크립트, 개발 PC에서 실행)
  입력:
    ① EE2 renderer/public/data/{en,ko}/items.ndjson, stats.ndjson, client_strings.js  (MIT, 버전 고정)
    ② trade2 /api/trade2/data/stats, items, static
    ③ 모드 풀/가중치: Craft of Exile poec_data.json + poec_lang.{us,kr}.json (§3.3)
    ④ 고레벨 베이스 사용률: poe.ninja 캐릭터 JSON 집계 결과 (§3.4, 수집기가 하루 1회 생성)
    ⑤ 직접 관리하는 파일: meta/bases.override.<season>.yaml, rules/profiles/<season>/*.yaml, craft/methods.<season>.json
  출력 (data/{season}/  예: data/poe2-1.0/ — 경로는 시즌 설정 gamedata.data_dir):
    bases.json, mods.json(모드 그룹·티어·레벨·태그·가중치), stats.json(stat ID ↔ ko/en 문장),
    translations.json, meta_bases.json, profiles.json, craft_methods.json, manifest.json(출처·버전·해시)
```
- 개인용이므로 데이터 배포 서버는 두지 않는다. data-builder 결과를 `data/<season>/`에 두고 앱이 직접 읽는다.
- Craft of Exile 데이터는 앱 안 수집기가 `?v=` 버전 값이 바뀌었을 때만 다시 받아 `%APPDATA%/po2nforce/coe/`에 저장하고, 모드 풀을 다시 만든다.
- 패치 당일 대응 절차: EE2 갱신 확인 → Craft of Exile 1.0 반영 확인 → data-builder 실행 → 골든 테스트 → 앱 재시작(또는 데이터 다시 읽기 버튼).

---

## 11. 화면 구성

### 11.1 오버레이 (단축키 결과)
```
┌──────────────────────────────────────────────┐
│ [Starter][Mid][End]        Expert Hexer's Robe │
│ ilvl 82 · Rare · 접두 2/3 · 접미 2/3     📌 ✕  │
├──── 시세 ──── 분석 ──── 강화 ────────────────┤
│ 시세  ≈ 18 ex  (12 ~ 25)  매물 34 · 신뢰도 보통 │
│ 잠재력 A (78)  ▸ 근거 보기                      │
│ 강화  기대 이익 +1.1 div · 성공 18%  ▸ 경로 보기 │
│ 💬 AI 해설 …                                    │
│                         [거래소에서 열기] [복사] │
└──────────────────────────────────────────────┘
```
- 맨 위 요약 3줄(시세/잠재력/강화)만 먼저 보이고, 세부 내용은 펼쳐서 본다.
- 색: 등급 S/A/B/C, 이익(초록)/손실(빨강), 데이터 오래됨(노랑).

### 11.2 대시보드
- 재화 시세 표 + 추이 그래프, 최근 분석한 아이템 기록 (최근 200개), 수동 붙여넣기 분석, 데이터/연결 상태 표시.

---

## 12. 게임 정책 · 외부 API 준수

| 항목 | 방침 |
|---|---|
| 입력 자동화 | 사용자 단축키 1회당 복사 키 입력 1회만 보낸다. 게임 안 행동(클릭, 크래프팅, 거래)은 절대 자동화하지 않는다. |
| 메모리/패킷 | 읽지 않는다. 클립보드 텍스트만 쓴다. |
| 거래소 API | 응답 헤더 기반 요청 제한 준수, 429 응답 시 `Retry-After` 존중. 앱을 알아볼 수 있는 User-Agent를 쓴다 (GGG 개발자 문서 https://www.pathofexile.com/developer/docs 의 서드파티 지침 참고). |
| POESESSID | 요구하지 않는다 (공개 검색만 사용). |
| poe.ninja | economy는 30분 주기. 빌드 데이터(내부 API)는 개인용으로 ego-lite를 통해 하루 1회만, 캐릭터 요청 사이 1~2초 간격, 바뀐 캐릭터만 다시 받기 (§3.4). |
| Craft of Exile | `?v=` 버전 값이 바뀔 때만 다시 받는다 (보통 하루 1회 확인). |

---

## 13. 비기능 요구사항

| 항목 | 목표 |
|---|---|
| 단축키 → 오버레이 표시 (로컬 분석) | 300ms 이하 |
| 시세 첫 결과 | 2초 이하 (요청 제한에 걸리지 않을 때) |
| 강화 시뮬레이션 (20,000회) | 200ms 이하 |
| 메모리 | 상시 250MB 이하 |
| 설치 파일 | 30MB 이하 (정적 데이터 포함) |
| 안정성 | 파싱 실패 시 앱이 죽지 않고 "인식 못한 줄"을 표시하며, 원문을 로그로 남겨 제보할 수 있게 한다 |
| 개인정보 | 외부로 나가는 것은 거래소·poe.ninja·Craft of Exile 요청과 agy(LLM) 요청뿐. 텔레메트리 없음 (`agy acp --disable-telemetry`) |

---

## 14. 위험 요소와 대응

| 위험 | 영향 | 대응 |
|---|---|---|
| 패치로 클립보드 형식/모드 데이터 변경 | 파서·확률 계산 오류 | EE2 상류 추적, 골든 테스트, 데이터만 다시 빌드 |
| Craft of Exile의 1.0 반영이 늦음 / JSON 구조 변경 (문서화 안 된 형식) | 강화 확률 계산 불가·오류 | 반영 전에는 0.x 데이터로 계산하고 "데이터 이전 시즌" 경고 표시, 구조 검증 실패 시 이전 캐시 유지, PoE2DB로 수동 보완 |
| poe.ninja 내부 API 변경, Cloudflare 정책 강화 | 메타 베이스 표 갱신 중단 | 경로를 설정으로 관리, 마지막 성공 데이터 유지, 거래소 수요 지표로 대체 |
| ego-lite 미실행/업데이트로 수집 스크립트 실패 | 빌드 데이터 갱신 중단 | 실패 시 알림만 띄우고 이전 데이터 사용, Tauri WebView2 수집으로 대체 가능하게 구조 분리 |
| agy CLI 업데이트로 ACP 동작 변경, 로그인 만료, 할당량 소진 | LLM 해설 중단 | 앱 시작 시 initialize·세션 생성으로 상태 확인, 실패하면 LLM만 끄고 이유 표시 (`agy acp --login`, `agy usage` 안내) |
| 거래소 요청 제한 / API 정책 변경 | 시세 기능 중단 | 헤더 기반 제한기, 캐시, 요청 예산, 정책 모니터링 |
| 가격 조작 매물 | 시세 왜곡 | 이상치 제거, 계정 중복 제거, 신뢰도 표시 |
| LLM 환각 | 잘못된 조언 | 숫자는 결정적 엔진만, LLM은 해설, 응답 JSON을 serde로 검증 |
| 리그 초반 빌드 데이터 표본 부족 | 베이스 평가 품질 | "표본 적음" 표시, 거래소 수요 지표·직접 관리 표로 보완 |
| 한국어 클라이언트 문구 차이 | 한국어 사용자 파싱 실패 | EE2 `ko` 사전 기반, 한국어 실제 샘플을 골든 테스트에 포함 |
| 오버레이가 전체 화면 독점 모드에서 안 보임 | 사용성 | 첫 실행 안내 |
| EE2 등 기존 앱과 단축키 충돌 | 사용성 | 충돌 감지, 다른 조합 추천 |

---

## 15. 개발 단계 (마일스톤)

| 단계 | 범위 | 완료 기준 |
|---|---|---|
| **M0 기반** | Tauri v2 + React + Tailwind 세팅, **설정 로더(§17)**, 오버레이/대시보드 창, 전역 단축키, 전면 창 확인, 클립보드 캡처·복원 | PoE2 위에서 단축키로 원문 텍스트를 오버레이에 띄움. 시즌 설정의 TBD 항목이 설정 상태 화면에 보임 |
| **M1 파서** | EE2 파서 포팅(en/ko), data-builder v1, 골든 테스트 | 테스트 샘플 95% 이상 정확 파싱 (영어·한국어 각각) |
| **M2 재화 시세** | poe.ninja 수집, latest.json/history, 대시보드 표·그래프 | 30분 주기 갱신, 오래됨 경고 |
| **M3 시세 검색** | trade2 쿼리 생성, 단계적 완화, 요청 제한기, 캐시, 결과 통계 | 레어/유니크/베이스 시세 표시, 429 없이 동작 |
| **M4 분석** | 룰 엔진, 단계 프로필 3종, 메타 베이스 표 v1, 잠재력 점수와 근거 표시 | 프로필별로 다른 등급, 근거 표시 |
| **M5 LLM** | agy ACP 클라이언트, 세션 예열, 모델 설정(Hydrogen), JSON 검증, 캐시 | agy 없거나 로그인 안 됐을 때도 정상 동작, 응답 약 3초 |
| **M6 강화 가이드** | Craft of Exile 데이터 수집·변환, 방법 카탈로그 v1, 확률 계산, 몬테카를로, ROI | 단순 사례가 Craft of Exile 계산기와 일치, 경로·비용·회수금 표시 |
| **M7 빌드 데이터** | ego-lite 수집 스크립트, 캐릭터 JSON 집계, 메타 베이스 표 자동 생성 | 슬롯별 베이스 사용률이 분석 화면에 반영 |
| **M8 안정화** | 설정 화면 완성, 패치 대응 절차 정리, 오류 로그 | 리그 기간 동안 매일 써도 문제없음 |

---

## 16. 결정이 필요한 사항

| ID | 내용 | 권장안 |
|---|---|---|
| D1 | 파서를 Rust로 포팅할지, EE2 TS 파서를 그대로 쓸지 | Rust 포팅 (§8.4) |
| D2 | "고레벨 유저 선호 베이스" 데이터 출처 | **결정됨**: poe.ninja 빌드 데이터(ego-lite 수집) + 거래소 수요 지표 보조 (§3.4) |
| D3 | 모드 가중치 데이터 출처 | **결정됨**: Craft of Exile 데이터 (§3.3) |
| D4 | Tailwind vs Astryx | Tailwind 기본, Astryx는 시험 후 결정 |
| D5 | 기본 가격 단위 (Exalted vs Divine) | 1 div 미만은 ex, 이상은 div로 자동 표시 |
| D6 | LLM 호출 방식과 모델 | **결정됨**: `agy acp`, 기본 `gemini-4-hydrogen-low` (§7) |
| D8 | 첫 버전 지원 언어 | 한국어 + 영어 |

---

## 17. 설정 · 상수 관리 (PoE2 1.0 대응)

PoE2 1.0은 2026-12-11에 출시되며, 리그 ID·거래소 데이터·아이템 DB·크래프팅 규칙이 출시 후에야 확정된다.
그래서 **시즌마다 바뀌거나 아직 정해지지 않은 값은 코드에 쓰지 않고** 아래 네 곳 중 한 곳에만 둔다.

### 17.1 값을 어디에 둘지
| 위치 | 넣는 값 | 예시 | 바꾸는 방법 |
|---|---|---|---|
| **시즌 설정** `config/seasons/poe2-1.0.toml` | 시즌/패치마다 바뀌는 게임·서비스 값, 미확정 값 | 리그 ID, 리그 시작 시각, 거래소 경로, poe.ninja type 목록, EE2 데이터 버전, 재화 ID 매핑, 단계 경계일, 검색 기본값, 크래프팅 기능 on/off, LLM 모델 ID | 파일 수정 → **앱 재빌드 없이** 다시 읽기 (파일 변경 감지) |
| **환경변수** (`.env`는 개발용) | 비밀값, 개발/테스트 오버라이드 | `PO2N_SEASON`, `PO2N_OFFLINE`, `PO2N__LLM__COMMAND`, `PO2N__TRADE__HOSTS__DEFAULT`(목 서버) | `.env.example` 복사 |
| **사용자 설정** `%APPDATA%/po2nforce/settings.json` | 사용자 취향 | 단축키, 표시 언어, 리그 직접 선택, 오버레이 위치 | 설정 화면 |
| **Rust 상수** `src-tauri/src/config/constants.rs` | 거의 안 바뀌는 앱 내부 값 | 앱 식별자, 파일/폴더 이름, JSON 스키마 버전, 기본 단축키 | 코드 수정 + 앱 배포 |

판단 기준: "다음 시즌/패치에 바뀔 수 있나?" → 시즌 설정. "비밀이거나 개발자만 바꾸나?" → 환경변수. "사용자가 고르나?" → 사용자 설정. 셋 다 아니면 → Rust 상수.

### 17.2 우선순위 (높은 것이 이김)
```
1. 환경변수 PO2N__<섹션>__<키>      (빈 값은 무시)
2. 사용자 설정 settings.json
3. 시즌 설정 파일 config/seasons/<PO2N_SEASON>.toml   (앱 밖 파일. 바뀌면 자동으로 다시 읽음)
4. 코드 기본값 config/defaults.rs
```
- 시즌 설정의 모든 키는 환경변수로 덮어쓸 수 있다. 중첩 키는 `__`로 구분한다.
  예) `[trade.limits] max_requests_per_check` → `PO2N__TRADE__LIMITS__MAX_REQUESTS_PER_CHECK=2`
- `.env`는 **debug 빌드에서만** 읽는다 (`dotenvy`). release 빌드는 OS 환경변수만 본다.
- 구현: Rust `figment` crate로 `Toml` + `Env::prefixed("PO2N__").split("__")`를 합치고, 빈 문자열 값은 걸러낸다. 결과는 `RuntimeConfig` 구조체 하나로 만든다.
- 프론트엔드(React)는 환경변수를 직접 읽지 않는다. Rust 명령 `get_runtime_config`로 **비밀값을 뺀** 설정을 받는다. (`VITE_*` 변수는 개발용 UI 플래그에만 쓴다.)

### 17.3 미확정 값 표기 규칙
- 값을 모르면 문자열 `"TBD"`를 넣고 `[meta].tbd` 목록에 키를 적는다.
- 0.x 시즌 기준으로 일단 넣어 둔 값은 `[meta].provisional` 목록에 키를 적는다.
- 앱 시작 시 `config/validate.rs`가 검사한다.
  - `TBD` 값은 쓰지 않고 **자동 탐지 또는 대체값**으로 동작한다 (예: `league.trade_id` → API에서 자동 선택, `economy.types` → `types_fallback`).
  - TBD/provisional 항목 수와 목록을 **설정 상태 화면**과 로그에 보여준다.
  - 필수 값이 TBD인데 대체 방법도 없으면 그 기능만 끄고 이유를 표시한다 (앱 전체는 계속 동작).

### 17.4 리그 ID 자동 선택 (출시 직후 대응)
```
league.resolve = "auto" 일 때
  1) league.trade_id가 TBD가 아니고 API 목록에 있으면 → 사용
  2) /api/trade2/data/leagues 목록에서 text가 league.display_name("Conquerors of Wraeclast")과 일치 → 사용
  3) exclude_patterns(Standard, Hardcore, HC, Ruthless, SSF, (PL…))를 뺀 첫 리그 → 사용
  4) 없으면 league.fallback_id ("Standard")
poe.ninja 리그 ID도 같은 방식으로 /poe2/api/economy/leagues 에서 고른다.
```
(EE2 `renderer/src/web/background/Leagues.ts`도 trade2 리그 목록에서 자동 선택한다. 다만 EE2는 목록의 순서(인덱스)에 의존하므로, 우리는 이름 일치를 먼저 본다.)

### 17.5 PoE2 1.0 출시 당일 체크리스트
| # | 할 일 | 바꿀 키 | 확인 방법 |
|---|---|---|---|
| 1 | 거래소/poe.ninja 리그 ID 확정 | `league.trade_id`, `league.hardcore_trade_id`, `league.ninja_id` | `/api/trade2/data/leagues`, `/poe2/api/economy/leagues` 응답 |
| 2 | 리그 시작 시각 확정 | `league.start_at` | 공식 공지 |
| 3 | poe.ninja type 목록 확정 | `economy.types` | 공식 API 문서, 응답 |
| 4 | 재화 ID 매핑 검증 | `[currency_ids]` | trade2 `/data/static`, poe.ninja 응답 |
| 5 | EE2 1.0 대응 커밋으로 데이터 고정 → data-builder 실행 | `gamedata.ee2_ref`, `gamedata.data_dir` | EE2 릴리스/커밋, 골든 테스트 통과 |
| 6 | Craft of Exile에 1.0 데이터가 반영됐는지 확인 (`poec_common.json`의 리그 목록, `poec_data.json`의 `?v=` 값) | `craftofexile.expected_league` | Craft of Exile 사이트 |
| 7 | 실제 1.0 아이템 클립보드 샘플 수집 (새 직업 Shadow·Duelist 관련 베이스 포함) | 테스트 픽스처 | `src-tauri/tests/fixtures/{en,ko}` |
| 8 | 티어 번호 방향, 최상위 티어 ilvl 확인 | `analysis.tier1_is_best`, `gamedata.max_tier_ilvl_fallback` | 실제 아이템 Ctrl+Alt+C |
| 9 | 패치 노트 기준 크래프팅 기능 on/off, 방법 카탈로그 갱신 | `[features]`, `craft.methods_file` | 1.0 패치 노트 |
| 10 | trade2 exchange 경로, 요청 제한 헤더 확인 | `trade.paths.exchange`, `trade.limits.fallback_rate_limit` | 실제 응답 헤더 |
| 11 | poe.ninja 빌드에 1.0 리그가 생겼는지 확인하고 수집 1회 실행 (API 경로가 바뀌었으면 수정) | `ninja_builds.league_url`, `[ninja_builds.paths]` | `/poe2/api/data/index-state`, ego-lite |
| 12 | agy 업데이트 후 ACP 동작·모델 목록 확인 | `llm.model`, `llm.command` | `agy models`, 앱 LLM 상태 표시 |
| 13 | 끝나면 `[meta].tbd` / `provisional` 목록에서 지우고 `meta.updated_at` 갱신 | `[meta]` | 설정 상태 화면에 경고 0건 |

### 17.6 다음 시즌 대응
- `config/seasons/poe2-1.0.toml`을 복사해 `poe2-1.1.toml`처럼 새 파일을 만들고 `PO2N_SEASON`만 바꾼다.
- 시즌별로 `data/<season>/`, `rules/profiles/<season>/`, `meta/bases.<season>.json`, `craft/methods.<season>.json`을 따로 둔다 → 이전 시즌 데이터와 섞이지 않고, 문제가 생기면 되돌리기 쉽다.

---

## 부록 A. 클립보드 텍스트 예시

**Ctrl+C (영어, 형식 예시)**
```
Item Class: Boots
Rarity: Rare
Gale Stride
Expert Shaman Sandals
--------
Energy Shield: 98 (augmented)
--------
Requires: Level 75, 120 Int
--------
Item Level: 82
--------
30% increased Movement Speed
+41% to Fire Resistance
+38% to Cold Resistance
+87 to maximum Life
```

**Ctrl+Alt+C (고급 설명, 형식 예시)**
```
{ Prefix Modifier "Hale" (Tier: 2) — Life }
+87(85-99) to maximum Life
{ Suffix Modifier "of the Wind" (Tier: 1) — Speed }
30% increased Movement Speed
{ Suffix Modifier "of the Volcano" (Tier: 2) — Elemental, Fire, Resistance }
+41(41-45)% to Fire Resistance
```
> 위 아이템 이름·수치·모드 이름은 **형식을 보여주는 예시**다. 실제 문구와 구분자는 EE2 `client_strings.js`, `advanced-mod-desc.ts`의 정규식과 실제 클라이언트 샘플로 확정한다.
> 한국어 클라이언트는 같은 구조에 한국어 문구가 들어가므로, `ko/client_strings.js` 기준으로 파싱한다.

## 부록 B. 프로젝트 폴더 구조 (안)

```
PO2NFORCE/
├─ src-tauri/
│  ├─ src/
│  │  ├─ main.rs, lib.rs, commands.rs
│  │  ├─ config/    (mod.rs, constants.rs, defaults.rs, season.rs, env.rs, validate.rs)  ← §17
│  │  ├─ capture/   (hotkey.rs, foreground.rs, input.rs, clipboard.rs)
│  │  ├─ parser/    (mod.rs, sections.rs, mods.rs, advanced.rs, lang/)
│  │  ├─ gamedata/  (loader.rs, bases.rs, mods.rs, stats.rs)
│  │  ├─ trade/     (client.rs, query.rs, relax.rs, ratelimit.rs, cache.rs, stats.rs)
│  │  ├─ economy/   (ninja.rs, scheduler.rs, snapshot.rs)
│  │  ├─ analysis/  (rules.rs, profile.rs, score.rs, meta_base.rs)
│  │  ├─ craft/     (catalog.rs, pool.rs, prob.rs, sim.rs, roi.rs)
│  │  ├─ collect/   (craftofexile.rs, ninja_builds.rs, scheduler.rs)
│  │  ├─ llm/       (acp_client.rs, session_pool.rs, prompt.rs, schema.rs, cache.rs)
│  │  └─ store/     (settings.rs, db.rs)
│  └─ tests/fixtures/{en,ko}/*.txt      ← 골든 테스트용 클립보드 샘플
├─ src/                                  ← React
│  ├─ windows/ (overlay/, dashboard/, settings/)
│  ├─ features/ (price/, analysis/, craft/, economy/)
│  ├─ components/, lib/, bindings/ (Rust에서 자동 생성한 타입)
├─ config/
│  └─ seasons/poe2-1.0.toml             ← 시즌마다 바뀌는 값 (§17)
├─ data/poe2-1.0/                        ← data-builder 출력 (시즌/패치별)
├─ tools/data-builder/
├─ tools/collectors/ninja-builds.mjs     ← ego-lite에서 실행하는 poe.ninja 빌드 수집 스크립트
├─ docs/PLANNING.md
├─ .env.example                          ← 환경변수 예시 (.env는 커밋 안 함)
└─ THIRD_PARTY_NOTICES.md               ← EE2 / Awakened PoE Trade MIT 고지
```

## 부록 C. 참고 링크
- Exiled Exchange 2: https://github.com/Kvan7/Exiled-Exchange-2 (MIT) · 문서 https://kvan7.github.io/Exiled-Exchange-2/
- poe.ninja API 문서: https://poe.ninja/docs/api
- GGG 개발자 문서: https://www.pathofexile.com/developer/docs
- Antigravity CLI: 로컬 `agy --help`, `agy help acp`, `agy models` (모델 목록은 계정에 따라 다름)
- ACP 모드 문서 (Gemini CLI 기준이지만 같은 프로토콜): https://geminicli.com/docs/cli/acp-mode/
- Craft of Exile PoE2: https://www.craftofexile.com/?game=poe2
- poe.ninja PoE2 빌드: https://poe.ninja/poe2/builds
- PoE2DB: https://poe2db.tw
- PoE2 1.0 출시 (2026-12-11, 런칭 리그 Conquerors of Wraeclast): https://www.rpgsite.net/news/21188-path-exile-2-reaches-its-10-full-release-on-december-11 · https://www.keengamer.com/articles/news/path-of-exile-2-adds-the-shadow-and-conquerors-of-wraeclast-league-at-its-december-11-launch/
