use chaptune_core::{AppError, ErrorCode};
use url::Url;

pub fn parse_bvid(input: &str) -> Result<String, AppError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(ErrorCode::InvalidUrl));
    }
    if is_bvid(trimmed) {
        return Ok(trimmed.to_string());
    }
    if trimmed.to_ascii_lowercase().contains("b23.tv") {
        return Err(AppError::new(ErrorCode::UnsupportedUrl));
    }
    let url = Url::parse(trimmed).map_err(|_| AppError::new(ErrorCode::InvalidUrl))?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || !matches!(
            url.host_str(),
            Some("www.bilibili.com") | Some("bilibili.com")
        )
    {
        return Err(AppError::new(ErrorCode::InvalidUrl));
    }
    let segments: Vec<_> = url.path_segments().map(|s| s.collect()).unwrap_or_default();
    if segments.len() < 2 || segments[0] != "video" || !is_bvid(segments[1]) {
        return Err(AppError::new(ErrorCode::InvalidUrl));
    }
    Ok(segments[1].to_string())
}

pub(crate) fn is_bvid(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 12
        && bytes[0] == b'B'
        && bytes[1] == b'V'
        && bytes[2..].iter().all(|b| b.is_ascii_alphanumeric())
}

/// 只接受 B 站图床（`hdslb.com` / `*.hdslb.com`）的 https 图片地址。
/// `//` 与 `http://` 自动升级为 https，其余一律丢弃。
///
/// 头像与封面共用这一份判定：两处各写一份时，先写的那份迟早会漂。
pub fn normalize_image_url(value: &str) -> Option<String> {
    let raw = value.trim();
    if raw.is_empty() {
        return None;
    }
    let candidate = if let Some(rest) = raw.strip_prefix("//") {
        format!("https://{rest}")
    } else if let Some(rest) = raw.strip_prefix("http://") {
        format!("https://{rest}")
    } else {
        raw.to_string()
    };
    let url = Url::parse(&candidate).ok()?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    if host != "hdslb.com" && !host.ends_with(".hdslb.com") {
        return None;
    }
    Some(url.to_string())
}

#[cfg(test)]
mod tests {
    use super::{normalize_image_url, parse_bvid};
    use chaptune_core::ErrorCode;

    #[test]
    fn accepts_bare_and_full_links() {
        assert_eq!(parse_bvid("BV1Xdnc6jEbL").unwrap(), "BV1Xdnc6jEbL");
        assert_eq!(
            parse_bvid("https://www.bilibili.com/video/BV1Xdnc6jEbL?p=2#x").unwrap(),
            "BV1Xdnc6jEbL"
        );
        assert_eq!(
            parse_bvid("https://bilibili.com/video/BV1Xdnc6jEbL/").unwrap(),
            "BV1Xdnc6jEbL"
        );
    }

    #[test]
    fn rejects_invalid_inputs_without_network() {
        for input in [
            "",
            "BV",
            "BV123",
            "https://example.com/video/BV1Xdnc6jEbL",
            "http://www.bilibili.com/video/BV1Xdnc6jEbL",
            "https://www.bilibili.com/",
            "https://b23.tv/abc",
        ] {
            assert!(parse_bvid(input).is_err(), "{input}");
        }
        assert_eq!(
            parse_bvid("https://b23.tv/abc").unwrap_err().code,
            ErrorCode::UnsupportedUrl
        );
    }

    /// A-02 回归：头像/封面只认 B 站图床，且拒绝 userinfo 与 fragment。
    #[test]
    fn image_url_only_accepts_the_hdslb_host() {
        assert_eq!(
            normalize_image_url("http://i0.hdslb.com/bfs/face/a.jpg").as_deref(),
            Some("https://i0.hdslb.com/bfs/face/a.jpg")
        );
        assert_eq!(
            normalize_image_url("//i0.hdslb.com/bfs/face/a.jpg").as_deref(),
            Some("https://i0.hdslb.com/bfs/face/a.jpg")
        );
        for rejected in [
            "https://evil.com/a.jpg",
            "https://i0.hdslb.com.evil.com/a.jpg",
            "https://user:pass@i0.hdslb.com/a.jpg",
            "https://i0.hdslb.com/a.jpg#fragment",
            "hdslb.com/a.jpg",
        ] {
            assert_eq!(normalize_image_url(rejected), None, "{rejected}");
        }
    }
}
