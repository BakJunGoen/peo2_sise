//! 전역 단축키 (§4.0) → 캡처 → 오버레이 표시

use std::str::FromStr;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::state::{AppState, CaptureEvent};

/// PO2N_CAPTURE_ANY=1 이면 PoE2 가 아닌 창에서도 캡처 (개발용)
fn require_poe() -> bool {
    !matches!(std::env::var("PO2N_CAPTURE_ANY").as_deref(), Ok("1") | Ok("true"))
}

pub fn make_event(st: &AppState, text: String, mode: String, advanced: bool, elapsed_ms: u32) -> CaptureEvent {
    let parsed = crate::services::parse_text(st, &text);
    // 파싱 실패/인식 못한 줄은 원문을 로그로 남겨 매칭 규칙 보완에 쓴다 (§13 안정성)
    match &parsed {
        Err(e) => tracing::warn!("파싱 실패: {e}\n----- 원문 -----\n{text}\n----------------"),
        Ok(item) if !item.unknown_lines.is_empty() => {
            tracing::warn!("인식 못한 줄 {}개: {:?}\n----- 원문 -----\n{text}\n----------------", item.unknown_lines.len(), item.unknown_lines)
        }
        _ => {}
    }
    let ev = CaptureEvent {
        id: st.next_capture_id(),
        mode,
        advanced,
        at: chrono::Utc::now().to_rfc3339(),
        item: parsed.as_ref().ok().cloned(),
        error: parsed.err(),
        text,
        elapsed_ms,
    };
    *st.last_capture.write().unwrap() = Some(ev.clone());
    ev
}

/// 오버레이를 커서 근처에 띄우고 캡처 이벤트를 보낸다 (여러 모니터·DPI 고려)
pub fn show_overlay(app: &AppHandle, ev: &CaptureEvent, near_cursor: bool) {
    let Some(w) = app.get_webview_window("overlay") else { return };
    let st = app.state::<Arc<AppState>>();
    let ov = st.settings.read().unwrap().overlay.clone();
    let scale = w.scale_factor().unwrap_or(1.0);
    let size = PhysicalSize::new((ov.width as f64 * scale) as u32, (ov.height as f64 * scale) as u32);
    let _ = w.set_size(size);
    if near_cursor {
        let (cx, cy) = crate::capture::foreground::cursor_pos();
        let mut x = cx + (ov.offset_x as f64 * scale) as i32;
        let mut y = cy + (ov.offset_y as f64 * scale) as i32;
        // 커서가 있는 모니터 안으로 제한
        if let Ok(mons) = w.available_monitors() {
            if let Some(m) = mons.iter().find(|m| {
                let p = m.position();
                let s = m.size();
                cx >= p.x && cx < p.x + s.width as i32 && cy >= p.y && cy < p.y + s.height as i32
            }) {
                let p = m.position();
                let s = m.size();
                if x + size.width as i32 > p.x + s.width as i32 {
                    x = cx - size.width as i32 - (ov.offset_x as f64 * scale) as i32;
                }
                if y + size.height as i32 > p.y + s.height as i32 {
                    y = (p.y + s.height as i32 - size.height as i32).max(p.y);
                }
                x = x.max(p.x);
            }
        }
        let _ = w.set_position(PhysicalPosition::new(x, y));
    } else {
        let _ = w.center();
    }
    let _ = w.show();
    let _ = w.set_always_on_top(true);
    // 1/2/3, Esc 를 받으려면 포커스가 필요 (Esc/바깥 클릭으로 닫으면 게임으로 돌아감)
    let _ = w.set_focus();
    let _ = app.emit_to("overlay", "capture", ev.clone());
}

fn on_item_hotkey(app: AppHandle, mode: &'static str) {
    std::thread::spawn(move || {
        let st = app.state::<Arc<AppState>>();
        match crate::capture::capture_item(require_poe()) {
            Ok(cap) => {
                let ev = make_event(&st, cap.text, mode.into(), cap.advanced, cap.elapsed_ms);
                show_overlay(&app, &ev, true);
            }
            Err(e) => {
                let msg = format!("{e:#}");
                if !msg.contains("PoE2 가 아님") {
                    tracing::info!("캡처 실패: {msg}");
                    let _ = app.emit("capture-error", msg);
                }
            }
        }
    });
}

fn toggle_dashboard(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("dashboard") {
        if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) {
            let _ = w.hide();
        } else {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
        }
    }
}

/// 사용자 설정의 단축키를 모두 다시 등록한다. 실패한 조합은 상태 화면에 표시.
pub fn register_all(app: &AppHandle) {
    let st = app.state::<Arc<AppState>>();
    let hk = st.settings.read().unwrap().hotkeys.clone();
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut errors = vec![];
    let entries: [(&str, String); 4] = [("price", hk.price), ("analyze", hk.analyze), ("craft", hk.craft), ("dashboard", hk.dashboard)];
    for (kind, accel) in entries {
        if accel.trim().is_empty() {
            continue;
        }
        let shortcut = match Shortcut::from_str(&accel) {
            Ok(s) => s,
            Err(e) => {
                errors.push(format!("{kind} 단축키 '{accel}' 형식 오류: {e}"));
                continue;
            }
        };
        let k = kind.to_string();
        let res = gs.on_shortcut(shortcut, move |app, _sc, ev| {
            if ev.state() != ShortcutState::Pressed {
                return;
            }
            match k.as_str() {
                "price" => on_item_hotkey(app.clone(), "price"),
                "analyze" => on_item_hotkey(app.clone(), "analyze"),
                "craft" => on_item_hotkey(app.clone(), "craft"),
                "dashboard" => toggle_dashboard(app),
                _ => {}
            }
        });
        if let Err(e) = res {
            errors.push(format!("{kind} 단축키 '{accel}' 등록 실패 (다른 앱과 충돌?): {e}"));
        }
    }
    for e in &errors {
        tracing::warn!("{e}");
    }
    *st.hotkey_errors.write().unwrap() = errors;
}
