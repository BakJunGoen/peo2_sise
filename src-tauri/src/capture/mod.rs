//! 아이템 캡처 (§F1): 단축키 → 전면 창 확인 → 클립보드 백업 → Ctrl+Alt+C 1회 → 변경 대기 → 복원
//! 원칙: 단축키 1회 = 복사 키 입력 1회 (고급 설명 실패 시에만 Ctrl+C 1회 재시도). 게임 안 다른 입력은 보내지 않는다.

pub mod clipboard;
pub mod foreground;
pub mod hotkey;
pub mod input;

use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/bindings/")]
pub struct CaptureResult {
    pub text: String,
    /// Ctrl+Alt+C 고급 설명을 얻었는가
    pub advanced: bool,
    pub elapsed_ms: u32,
    pub window_title: String,
}

/// 클립보드 변경을 최대 timeout 동안 interval 간격으로 확인
fn wait_clipboard_change(before_seq: u32, timeout: Duration, interval: Duration) -> Option<String> {
    let t0 = Instant::now();
    while t0.elapsed() < timeout {
        std::thread::sleep(interval);
        if clipboard::sequence_number() != before_seq {
            // 앱이 클립보드를 쓰는 중일 수 있어 잠깐 더 기다렸다 읽는다
            std::thread::sleep(Duration::from_millis(10));
            if let Some(t) = clipboard::get_text() {
                return Some(t);
            }
        }
    }
    None
}

/// 단축키 처리 본체. `require_poe` 가 false 면 전면 창 검사를 건너뛴다 (테스트/디버그용).
pub fn capture_item(require_poe: bool) -> Result<CaptureResult> {
    let t0 = Instant::now();
    let fg = foreground::foreground_info();
    if require_poe && !fg.is_poe {
        bail!("전면 창이 PoE2 가 아님 ({})", fg.title);
    }
    let backup = clipboard::get_text();
    let mut advanced = true;
    let seq = clipboard::sequence_number();
    input::send_copy(true)?;
    let mut text = wait_clipboard_change(seq, Duration::from_millis(300), Duration::from_millis(20));
    if text.is_none() {
        // 고급 설명 실패 → Ctrl+C 로 한 번 더 (티어 정보 없이 분석)
        advanced = false;
        let seq2 = clipboard::sequence_number();
        input::send_copy(false)?;
        text = wait_clipboard_change(seq2, Duration::from_millis(300), Duration::from_millis(20));
    }
    // 원래 클립보드 복원
    match &backup {
        Some(b) => clipboard::set_text(b),
        None => clipboard::clear(),
    }
    let Some(text) = text else { bail!("클립보드에 아이템 텍스트가 들어오지 않음 (아이템 위에 마우스를 올렸는지 확인)") };
    if text.contains('{') && text.contains('}') {
        advanced = true;
    } else if advanced {
        advanced = false;
    }
    Ok(CaptureResult { text, advanced, elapsed_ms: t0.elapsed().as_millis() as u32, window_title: fg.title })
}
