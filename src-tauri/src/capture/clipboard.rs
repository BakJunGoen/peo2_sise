//! 클립보드 읽기/쓰기/백업 (arboard) + 변경 감지 (Windows GetClipboardSequenceNumber)

pub fn get_text() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok().filter(|s| !s.is_empty())
}

pub fn set_text(s: &str) {
    if let Ok(mut c) = arboard::Clipboard::new() {
        let _ = c.set_text(s.to_string());
    }
}

pub fn clear() {
    if let Ok(mut c) = arboard::Clipboard::new() {
        let _ = c.clear();
    }
}

#[cfg(windows)]
pub fn sequence_number() -> u32 {
    unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}

#[cfg(not(windows))]
pub fn sequence_number() -> u32 {
    // 다른 OS: 내용 해시로 대신
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    get_text().unwrap_or_default().hash(&mut h);
    h.finish() as u32
}
