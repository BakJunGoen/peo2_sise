# PO2NFORCE 기획 요약 (v0.3 · 2026-12-10)

> 전체 문서: `docs/PLANNING.md` · 설정: `config/seasons/poe2-1.0.toml`, `.env.example`

## 개요
- **무엇**: PoE2 1.0용 개인 오버레이. 아이템 위에서 단축키 → 시세 · 분석/잠재력 · 강화 가이드(ROI)를 한 화면에.
- **스택**: Rust + Tauri v2 / React + TS / Tailwind (Astryx는 시험 후 결정)
- **범위**: 개인용, 배포 안 함. 게임 안 자동화 금지 (단축키 1회 = 복사 키 입력 1회).
- **대상 시즌**: PoE2 1.0 (2026-12-11 출시, 리그 "Conquerors of Wraeclast")

## 기능
| 단축키 | 기능 | 핵심 |
|---|---|---|
| `Ctrl+D` | 시세 | 가치 높은 옵션 최대 4개, 수치 85%부터 검색하고 결과가 적으면 조건을 풀어 다시 검색 (최대 3회). 이상치 제거, 신뢰도 표시. 스택형 아이템은 로컬 시세 JSON |
| `Alt+D` | 분석 | 베이스 평가(메타 사용률, 최상위 티어 가능 ilvl) + 잠재력 점수 S/A/B/C와 근거 + LLM 해설 |
| `Ctrl+Alt+D` | 강화 가이드 | 목표 아이템, 경로, 비용(평균/p50/p90), 성공률, 예상 회수금 → "그냥 팔기 vs 강화 후 팔기" |
| `Ctrl+Shift+Space` | 대시보드 | 재화 시세 표·추이, `latest.json` 저장 (모든 계산에 사용) |
| 오버레이에서 `1/2/3` | 단계 전환 | Starter(0~7일) / Mid(8~30일) / End. 리그 경과일로 자동 추천 |

## 처리 흐름
단축키 → PoE2가 맨 앞 창인지 확인 → 클립보드 백업 → `Ctrl+Alt+C`(고급 설명: 접두/접미·티어·범위) → 파싱 → 원래 클립보드 복원 → 룰 엔진 결과를 바로 표시 → 시세·LLM 결과는 이어서 표시

## 데이터 출처
| 용도 | 출처 | 방식 |
|---|---|---|
| 파서, 한/영 사전 | **Exiled Exchange 2 (MIT)** — `Parser.ts`, `advanced-mod-desc.ts`, `{ko,en}/items·stats.ndjson`, `client_strings.js` | Rust로 포팅, EE2 테스트를 골든 테스트로 재사용 |
| 모드 풀·티어·가중치 | **Craft of Exile** `poec_data.json` (`tiers[mod][base].weighting/ilvl`), `poec_lang.kr.json` | `?v=` 버전 값이 바뀔 때만 다시 받음 |
| 고레벨 베이스 사용률 | **poe.ninja 빌드** 캐릭터 JSON (`baseType`, ilvl, 모드 ID) | Cloudflare 때문에 **ego-lite**로 하루 1회, 상위 200명 수집 → 메타 베이스 표 자동 생성 |
| 장비 시세 | pathofexile.com trade2 (한국어는 `poe.kakaogames.com`) | 응답 헤더 기반 요청 제한, 5분 캐시 |
| 재화 시세 | poe.ninja economy API (보조: Craft of Exile 시세 파일) | 30분 주기, 2시간 넘으면 "오래됨" 경고 |

## 계산
- **잠재력**: 규칙 점수 + 베이스(메타 등급, ilvl) + 티어 + 빈 칸 + 조합 − 감점 → 0~100. 규칙은 단계별 YAML 파일.
- **강화 확률**: `P = Σw(목표) / Σw(후보)`. 후보는 ilvl, 모드 그룹, 빈 칸, Omen 조건으로 거름. 여러 단계 경로는 몬테카를로 2만 회.
- **ROI**: 기대 회수금(성공 시 + 중간에 멈춘 경우) − 기대 비용 − 현재 판매가. 목표 아이템 가격은 거래소 하위 25% 가격으로 보수적으로 잡음.
- **원칙**: 숫자는 계산 로직만 만든다. LLM은 해설만.

## LLM — `agy acp` (Antigravity CLI)
- 로컬 Google 로그인 사용, API 키 없음. stdio JSON-RPC.
- 순서: `initialize` → `session/new` → `session/set_model gemini-4-hydrogen-low` (기본값이 neon-high라서 꼭 바꿈) → `session/prompt` → `session/update` 응답 조각을 이어 붙임
- 측정: 초기화 0.6초 / 세션 생성 2.6초 / 응답 2.8초 → 세션을 미리 만들어 두고 요청마다 새 세션
- 파일·터미널 접근 차단, 권한 요청은 항상 거절, 응답 JSON 검증(실패 시 1회 재요청), 시간 제한 10초, 하루 300회
- 짧은 질문에도 입력 토큰 약 10.5K → `agy usage`로 할당량 확인

## 설정 관리
- **시즌 설정 TOML**: 시즌마다 바뀌는 값 (리그, 엔드포인트, 데이터 경로, 모델, 기능 on/off). 수정하면 앱이 자동으로 다시 읽음.
- **환경변수** `PO2N__섹션__키`: 모든 키 덮어쓰기 (`.env`는 개발 빌드에서만 읽음)
- **우선순위**: 환경변수 > 사용자 설정 > TOML > 코드 기본값
- **미확정 값**: `"TBD"`(7개)와 `provisional`(7개)로 표시. TBD면 자동 탐지나 대체값을 쓰고 경고를 띄움.
- **리그 ID**: 이름이 일치하는 리그 → 상시 리그(Standard 등)를 뺀 첫 리그 → Standard 순으로 자동 선택

## 1.0 출시 당일 체크리스트 (요약)
1. 거래소·poe.ninja 리그 ID와 시작 시각 확정
2. poe.ninja type 목록, 재화 ID 매핑 확인
3. EE2 1.0 커밋으로 고정 → data-builder 실행 → 골든 테스트
4. Craft of Exile에 1.0 데이터가 올라왔는지 확인
5. 실제 1.0 아이템 클립보드 샘플 수집, 티어 번호 방향 확인
6. 패치 노트를 보고 크래프팅 기능 on/off, 방법 카탈로그 갱신
7. poe.ninja 1.0 리그 확인 후 빌드 수집 1회 실행
8. agy 모델 목록 확인 → 끝나면 TBD 목록 비우기

## 마일스톤
M0 기반(창·단축키·캡처·설정 로더) → M1 파서(en/ko) → M2 재화 시세 → M3 장비 시세 → M4 분석 → M5 LLM(agy) → M6 강화 가이드(Craft of Exile) → M7 빌드 데이터(ego-lite) → M8 안정화

## 남은 결정
- D1: 파서 Rust 포팅 (권장) vs EE2 TS 파서 그대로 사용
- D4: Tailwind vs Astryx
- D5: 가격 단위 자동 전환 (1 div 기준)
- D8: 지원 언어 한국어 + 영어
