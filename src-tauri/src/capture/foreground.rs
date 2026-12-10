//! 전면 창 확인 (프로세스 이름 / 창 제목)

use crate::config::constants::{POE2_PROCESS_NAMES, POE2_WINDOW_TITLES};

#[derive(Debug, Clone, Default)]
pub struct ForegroundInfo {
    pub title: String,
    pub process: String,
    pub is_poe: bool,
}

pub fn is_poe(title: &str, process: &str) -> bool {
    let p = process.rsplit(['\\', '/']).next().unwrap_or(process);
    POE2_PROCESS_NAMES.iter().any(|n| n.eq_ignore_ascii_case(p)) || POE2_WINDOW_TITLES.iter().any(|t| title.trim() == *t)
}

#[cfg(windows)]
pub fn foreground_info() -> ForegroundInfo {
    use windows::Win32::Foundation::{CloseHandle, HWND, MAX_PATH};
    use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId};
    unsafe {
        let hwnd: HWND = GetForegroundWindow();
        if hwnd.0.is_null() {
            return ForegroundInfo::default();
        }
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(hwnd, &mut buf);
        let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let mut process = String::new();
        if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut pbuf = [0u16; MAX_PATH as usize];
            let mut len = pbuf.len() as u32;
            if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(pbuf.as_mut_ptr()), &mut len).is_ok() {
                process = String::from_utf16_lossy(&pbuf[..len as usize]);
            }
            let _ = CloseHandle(h);
        }
        let poe = is_poe(&title, &process);
        ForegroundInfo { title, process, is_poe: poe }
    }
}

#[cfg(not(windows))]
pub fn foreground_info() -> ForegroundInfo {
    ForegroundInfo::default()
}

/// 마우스 커서 위치 (화면 좌표)
#[cfg(windows)]
pub fn cursor_pos() -> (i32, i32) {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

#[cfg(not(windows))]
pub fn cursor_pos() -> (i32, i32) {
    (0, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_poe() {
        assert!(is_poe("Path of Exile 2", "x.exe"));
        assert!(is_poe("whatever", r"C:\Games\PoE2\PathOfExile_x64Steam.exe"));
        assert!(!is_poe("Notepad", r"C:\Windows\notepad.exe"));
    }
}
