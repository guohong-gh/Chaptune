//! Bilibili WBI 签名。
//!
//! 只有账号态接口需要它（例如 `/x/space/wbi/arc/search`）。算法分两步：
//! 1. 从 `/x/web-interface/nav` 的 `wbi_img` 取出 img/sub 两个 key；
//! 2. 用固定的 64 项混淆表混出 32 位 mixin key，对排序后的参数做 md5。

use super::md5;

const MIXIN_KEY_ENC_TAB: [u8; 64] = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29,
    28, 14, 39, 12, 38, 41, 13, 37, 48, 7, 16, 24, 55, 40, 61, 26, 17, 0, 1, 60, 51, 30, 4, 22, 25,
    54, 21, 56, 59, 6, 63, 57, 62, 11, 36, 20, 34, 44, 52,
];

/// 从 `https://i0.hdslb.com/bfs/wbi/7cd084....png` 取文件名主干。
pub fn key_from_url(url: &str) -> Option<String> {
    let file = url.rsplit('/').next()?;
    let key = file.split('.').next()?.trim();
    if key.is_empty() || key.len() > 64 {
        return None;
    }
    if !key.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    Some(key.to_string())
}

pub fn mixin_key(img_key: &str, sub_key: &str) -> String {
    let raw = format!("{img_key}{sub_key}");
    let bytes = raw.as_bytes();
    let mut key = String::with_capacity(32);
    for index in MIXIN_KEY_ENC_TAB.iter().take(32) {
        if let Some(byte) = bytes.get(*index as usize) {
            key.push(*byte as char);
        }
    }
    key
}

/// B 站要求过滤 `!'()*` 后再签名，这里同时做 percent-encode。
fn sanitize(value: &str) -> String {
    let filtered: String = value
        .chars()
        .filter(|ch| !matches!(ch, '!' | '\'' | '(' | ')' | '*'))
        .collect();
    encode_component(&filtered)
}

fn encode_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            _ => out.push_str(&format!("%{:02X}", byte)),
        }
    }
    out
}

/// 返回可直接拼到 URL 的查询串（含 `wts` 与 `w_rid`）。
pub fn sign(params: &[(String, String)], mixin_key: &str, wts: u64) -> String {
    let mut entries: Vec<(String, String)> = params
        .iter()
        .map(|(key, value)| (key.clone(), sanitize(value)))
        .collect();
    entries.push(("wts".to_string(), wts.to_string()));
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    let query = entries
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&");
    let digest = md5::hex(format!("{query}{mixin_key}").as_bytes());
    format!("{query}&w_rid={digest}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_key_from_wbi_url() {
        assert_eq!(
            key_from_url("https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png"),
            Some("7cd084941338484aae1ad9425b84077c".to_string())
        );
        assert_eq!(
            key_from_url("https://i0.hdslb.com/bfs/wbi/not-hex.png"),
            None
        );
        assert_eq!(key_from_url(""), None);
    }

    #[test]
    fn mixin_key_is_32_chars_and_order_sensitive() {
        let key = mixin_key(
            "7cd084941338484aae1ad9425b84077c",
            "4932caf2ee5a8b16b0d4a0e1c0a1b0c0",
        );
        assert_eq!(key.len(), 32);
        let other = mixin_key(
            "4932caf2ee5a8b16b0d4a0e1c0a1b0c0",
            "7cd084941338484aae1ad9425b84077c",
        );
        assert_ne!(key, other);
    }

    #[test]
    fn sign_is_deterministic_and_sorted() {
        let params = vec![
            ("mid".to_string(), "2".to_string()),
            ("pn".to_string(), "1".to_string()),
            ("order".to_string(), "pubdate".to_string()),
        ];
        let query = sign(&params, "mixin-key-for-test", 1700000000);
        assert!(query.starts_with("mid=2&order=pubdate&pn=1&wts=1700000000&w_rid="));
        assert_eq!(
            query.len(),
            "mid=2&order=pubdate&pn=1&wts=1700000000&w_rid=".len() + 32
        );
        assert_eq!(query, sign(&params, "mixin-key-for-test", 1700000000));
        // 换 key 必须换签名
        assert_ne!(query, sign(&params, "another-key", 1700000000));
    }

    #[test]
    fn sign_strips_forbidden_characters() {
        let params = vec![("keyword".to_string(), "a!(b)*'c".to_string())];
        let query = sign(&params, "k", 1);
        assert!(query.contains("keyword=abc&"));
    }
}
