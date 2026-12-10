# PO2NFORCE — PoE2 아이템 분석 · 시세 · 강화 가이드 오버레이 (개인용)

게임 안에서 아이템에 마우스를 올리고 단축키를 누르면, **지금 리그 단계(Starter / Mid / End)** 기준으로
① 대략 얼마인지(시세), ② 쓸 만한 베이스인지·잠재력이 있는지(분석), ③ 어떻게 강화하면 얼마를 써서 얼마를 벌 수 있는지(강화 가이드)를
한 화면에 보여주는 오버레이 앱. 기획서: [docs/PLANNING.md](docs/PLANNING.md) · 요약: [docs/PLANNING_SUMMARY.md](docs/PLANNING_SUMMARY.md)

> 개인용 (배포·공개 안 함). 게임 안 자동화 없음: **단축키 1회 = 복사 키 입력 1회**.

## 기능과 단축키 (설정에서 변경)

| 단축키 | 기능 |
|---|---|
| `Ctrl+D` | 시세 — 가치 높은 옵션 최대 4개, 수치 85% 하한부터 검색 → 결과가 적으면 조건을 풀어 재검색(최대 3회). 계정 중복·IQR 이상치 제거, 신뢰도 표시. 스택형은 로컬 시세 JSON |
| `Alt+D` | 분석 — 메타 베이스(poe.ninja 빌드 집계) + 최상위 티어 ilvl(Craft of Exile) + 단계별 룰 엔진 점수 S/A/B/C 와 근거 + AI 해설(agy ACP) |
| `Ctrl+Alt+D` | 강화 가이드 — 목표 후보, 경로별 비용(평균/p50/p90)·성공률(몬테카를로 2만 회)·회수 예측 → "그냥 팔기 vs 강화 후 팔기" |
| `Ctrl+Shift+Space` | 대시보드 창 토글 — 재화 시세 표·추이, 수동 붙여넣기 분석, 최근 분석 200개, 설정/데이터/LLM 상태 |
| 오버레이 `1` `2` `3` / `Esc` | 단계 전환 / 닫기 |

PoE2 는 **창 모드 / 테두리 없는 창 모드**여야 오버레이가 보인다.

## 구조

```
src-tauri/src/
  config/    시즌 설정 로더 (TOML + settings.json + PO2N__ 환경변수, TBD/provisional 검사, 파일 변경 감지)
  capture/   전역 단축키, 전면 창(PoE2) 확인, Ctrl+Alt+C 전송, 클립보드 백업/복원, 오버레이 위치
  parser/    클립보드 → ParsedItem (EE2 파서 포팅, en/ko, 고급 설명 티어·범위)
  gamedata/  베이스/stat 사전 (data-builder 산출물)
  trade/     trade2 쿼리, 단계적 완화, 헤더 기반 요청 제한기, 캐시, 통계, 리그 자동 선택
  economy/   poe.ninja 시세 → prices/{league}/latest.json + 시간별 기록 (보조: Craft of Exile 시세)
  analysis/  단계 프로필(YAML), 룰 엔진, 메타 베이스, 잠재력 점수
  craft/     Craft of Exile 모드 풀, 방법 카탈로그, 확률, 몬테카를로, ROI
  collect/   Craft of Exile 버전 확인 수집, poe.ninja 빌드 수집(ego-lite) + 집계
  llm/       agy acp 클라이언트 (JSON-RPC stdio, 세션 예열, 권한 요청 거절, JSON 검증/재요청, 캐시, 하루 상한)
  store/     settings.json, SQLite 캐시/기록
src/          React + Tailwind (overlay / dashboard / settings 창), bindings/ = ts-rs 자동 생성 타입
config/seasons/poe2-1.0.toml   시즌마다 바뀌는 값 (§17)
rules/profiles/poe2-1.0/       starter / mid / end 평가 프로필
craft/methods.poe2-1.0.json    강화 방법 카탈로그
meta/                          메타 베이스 표 (번들 기본값 + 직접 관리 yaml)
data/poe2-1.0/                 data-builder 출력 (EE2 사전 + Craft of Exile 스냅샷)
tools/data-builder/            정적 데이터 빌드
tools/collectors/              ego-lite 에서 실행하는 poe.ninja 빌드 수집 스크립트
```

## 개발

필요: Rust (MSVC), Node 20+, WebView2 (Windows 기본).

```powershell
npm install
npm run data:build                 # EE2 사전 + Craft of Exile → data/poe2-1.0 (이미 커밋됨, 패치 때 다시 실행)
npm run tauri dev                  # 개발 실행
npm run tauri build                # 설치 파일 (src-tauri/target/release/bundle/nsis)
```

테스트:

```powershell
cd src-tauri; cargo test           # 파서 골든(en/ko 95%+), 설정 우선순위, 요청 제한, 확률/몬테카를로, ROI, 집계, ACP(가짜 서버) 등
cargo test --test e2e_online -- --ignored --nocapture   # 실제 poe.ninja/거래소/Craft of Exile 호출 (요청 최소)
cd ..; npm test; npm run typecheck
```

`cargo test` 는 ts-rs 로 `src/bindings/*.ts` 도 다시 만든다 (Rust 구조체 ↔ TS 타입 일치).

## 설정 우선순위 (§17.2)

1. 환경변수 `PO2N__<섹션>__<키>` (빈 값 무시, `.env` 는 debug 빌드에서만 읽음 — `.env.example` 참고)
2. 사용자 설정 `%APPDATA%/po2nforce/settings.json` (`configOverrides` = 설정 창에서 바꾼 시즌 값)
3. 시즌 설정 `config/seasons/<PO2N_SEASON>.toml` (수정하면 자동으로 다시 읽음)
4. 코드 기본값 `src-tauri/src/config/defaults.rs`

> 구현 메모: 기획서는 figment 를 제안했지만, 환경변수 문자열을 **기존 키의 타입에 맞춰** 변환해야(`trade_id = "123"` 같은 숫자 모양 문자열 보호) 해서 serde_json 트리 병합으로 직접 구현했다 (`config/env.rs`).

## 1.0 출시 당일 (§17.5)

설정 창/대시보드 **상태** 탭에 TBD·임시값 목록이 보인다. 체크리스트대로 `config/seasons/poe2-1.0.toml` 을 고치면 앱이 바로 다시 읽는다.
EE2 1.0 커밋으로 `gamedata.ee2_ref` 고정 → `npm run data:build` → `cargo test`(골든) → 대시보드 "데이터 다시 읽기".

## 확인된 사실 (2026-12-10, 구현 중 실제 호출로 검증)

- poe.ninja economy: `/poe2/api/economy/exchange/current/overview` 응답은 `core.primary`(divine) 기준 `primaryValue` + `core.rates`. **Omen 은 `type=Omens` 가 아니라 `Ritual` 에 있음** → `economy.types_fallback` 갱신.
- Craft of Exile: `poec_lang.kr.json` 은 메인 페이지에 `?v=` 가 없어 내용 해시로 변경 여부를 판단.
- trade2 검색/페치, 리그 목록(`/api/trade2/data/leagues`) 정상. 출시 전이라 리그 자동 선택은 `Standard`(fallback).

## 아직 실제 환경에서 확인 못 한 것

- 이 PC 에는 `agy`, `ego-browser` 가 설치돼 있지 않아 **ACP 는 가짜 서버(`src-tauri/tests/fixtures/mock-acp.mjs`)로**, 빌드 수집은 **집계 로직만** 검증했다. 설치 후 상태 탭에서 "LLM 다시 연결", "빌드 데이터 수집"으로 확인.
- 한국어 클라이언트의 줄 끝 표시("(rune)" 등)와 요구사항 줄 순서, 실제 1.0 클립보드 형식 → 실제 샘플을 `src-tauri/tests/fixtures/{en,ko}` 에 넣고 `expected.json` 에 기대값을 추가.
- Greater/Perfect 오브 최소 모드 레벨(35/50)은 0.x 기준 임시값 (`craft/methods.poe2-1.0.json`).
