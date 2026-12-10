//! 복사 키 입력 1회 전송 (SendInput). 사용자가 누르고 있는 단축키 수식키는 잠시 떼었다가 원래대로 둔다.

use anyhow::Result;

#[cfg(windows)]
pub fn send_copy(advanced: bool) -> Result<()> {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;

    fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: 0 },
            },
        }
    }
    let held = |vk: VIRTUAL_KEY| unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 };
    let shift = held(VK_SHIFT);
    let ctrl = held(VK_CONTROL);
    let alt = held(VK_MENU);
    let lwin = held(VK_LWIN);

    let mut seq: Vec<INPUT> = vec![];
    // 방해되는 수식키 떼기 (Shift, Win, 고급 설명이 아닐 때 Alt)
    if shift {
        seq.push(key(VK_SHIFT, true));
    }
    if lwin {
        seq.push(key(VK_LWIN, true));
    }
    if alt && !advanced {
        seq.push(key(VK_MENU, true));
    }
    // 필요한 수식키 누르기
    if !ctrl {
        seq.push(key(VK_CONTROL, false));
    }
    if advanced && !alt {
        seq.push(key(VK_MENU, false));
    }
    seq.push(key(VK_C, false));
    seq.push(key(VK_C, true));
    if advanced && !alt {
        seq.push(key(VK_MENU, true));
    }
    if !ctrl {
        seq.push(key(VK_CONTROL, true));
    }
    // 사용자가 누르고 있던 키 상태 복원
    if alt && !advanced {
        seq.push(key(VK_MENU, false));
    }
    if shift {
        seq.push(key(VK_SHIFT, false));
    }
    let sent = unsafe { SendInput(&seq, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize != seq.len() {
        anyhow::bail!("키 입력 전송 실패 ({sent}/{})", seq.len());
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn send_copy(_advanced: bool) -> Result<()> {
    anyhow::bail!("Windows 에서만 지원")
}
