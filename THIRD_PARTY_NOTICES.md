# Third-Party Notices

PO2NFORCE 는 개인용 앱이며 배포하지 않는다. 출처 추적을 위해 참조/포팅한 오픈소스의 저작권 문구를 남긴다 (docs/PLANNING.md §3.1).

## Exiled Exchange 2

- 저장소: https://github.com/Kvan7/Exiled-Exchange-2
- 라이선스: MIT
- 사용 범위:
  - `renderer/src/parser/Parser.ts`, `advanced-mod-desc.ts` → `src-tauri/src/parser/` (Rust 로 단순화 포팅)
  - `renderer/public/data/{en,ko}/client_strings.js` → `src-tauri/src/parser/lang/{en,ko}.rs` (문구 포팅)
  - `renderer/public/data/{en,ko}/items.ndjson`, `stats.ndjson` → `tools/data-builder` 가 `data/<season>/bases.json`, `stats.json` 으로 변환
  - `renderer/specs/Parser/items.ts` 의 클립보드 샘플 → `src-tauri/tests/fixtures/en/*.txt` (골든 테스트)
  - `pathofexile-trade.ts`, `RateLimiter.ts` 등의 설계 참고

```
MIT License

Copyright (c) 2024 Kvan7

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Awakened PoE Trade

- 저장소: https://github.com/SnosMe/awakened-poe-trade (Exiled Exchange 2 의 원본)
- 라이선스: MIT — Copyright (c) 2020 Alexander Drozdov (SnosMe)

## 데이터 출처 (개인용 수집)

- Craft of Exile (https://www.craftofexile.com) — 모드 풀·티어·가중치, 한국어 이름 사전, 보조 시세. 버전(`?v=`)이 바뀔 때만 받는다.
- poe.ninja (https://poe.ninja) — Economy API (재화 시세), 빌드 데이터 (ego-lite 로 하루 1회).
- pathofexile.com / poe.kakaogames.com trade2 — 장비 시세 검색 (응답 헤더 기반 요청 제한 준수).
