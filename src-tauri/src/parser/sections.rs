//! 클립보드 텍스트 → 구역(section) 나누기

pub const SEPARATOR: &str = "--------";

/// 줄바꿈 정규화 후 "--------" 기준으로 나눈다. 빈 줄은 버린다.
pub fn split_sections(text: &str) -> Vec<Vec<String>> {
    let norm = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out: Vec<Vec<String>> = vec![];
    let mut cur: Vec<String> = vec![];
    for line in norm.lines() {
        let l = line.trim_end();
        if l.trim() == SEPARATOR {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            continue;
        }
        if l.trim().is_empty() {
            continue;
        }
        cur.push(l.trim_start().to_string());
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// 해시용 정규화 (줄바꿈/공백 정리, 메모 줄 제외)
pub fn normalize_for_hash(text: &str, note_prefix: &str) -> String {
    text.replace("\r\n", "\n")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != SEPARATOR && !l.starts_with(note_prefix))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits() {
        let s = split_sections("Item Class: Boots\r\nRarity: Rare\r\nA\r\nB\r\n--------\r\nX: 1\r\n\r\n--------\r\nItem Level: 82\r\n");
        assert_eq!(s.len(), 3);
        assert_eq!(s[0], vec!["Item Class: Boots", "Rarity: Rare", "A", "B"]);
        assert_eq!(s[2], vec!["Item Level: 82"]);
    }
}
