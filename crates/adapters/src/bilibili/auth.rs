use chaptune_core::{
    track_builder::now_ms, AccountProfile, AppError, AuthCheck, ErrorCode, QrLoginSession,
    QrLoginStatus, SecretCookie,
};

use super::api::BilibiliApi;
use super::QrLoginPollResult;

const MAX_COOKIE_BYTES: usize = 16 * 1024;

pub fn normalize_credential(input: &str) -> Result<SecretCookie, AppError> {
    let trimmed = input.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_COOKIE_BYTES
        || trimmed.chars().any(|c| matches!(c, '\r' | '\n' | '\0'))
    {
        return Err(AppError::new(ErrorCode::InvalidCookie));
    }

    if trimmed.contains('=') {
        let lower = trimmed.to_ascii_lowercase();
        let Some(index) = lower.find("sessdata=") else {
            return Err(AppError::new(ErrorCode::InvalidCookie));
        };
        let value = &trimmed[index + "sessdata=".len()..];
        let value = value.split(';').next().unwrap_or("").trim();
        if value.is_empty() {
            return Err(AppError::new(ErrorCode::InvalidCookie));
        }
        return Ok(SecretCookie::new(trimmed.to_string()));
    }

    if trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '%' | '.' | '_' | '~' | '-'))
    {
        return Ok(SecretCookie::new(format!("SESSDATA={trimmed}")));
    }

    Err(AppError::new(ErrorCode::InvalidCookie))
}

pub async fn check_auth(api: &BilibiliApi) -> Result<AuthCheck, AppError> {
    match api.get_json("/x/web-interface/nav", &[]).await {
        Ok(value) => {
            let is_login = value
                .get("isLogin")
                .and_then(|value| value.as_bool())
                .unwrap_or(false);
            Ok(AuthCheck {
                is_login,
                checked_at_ms: now_ms(),
            })
        }
        Err(error) if matches!(error.code, ErrorCode::AuthRequired | ErrorCode::AuthExpired) => {
            Ok(AuthCheck {
                is_login: false,
                checked_at_ms: now_ms(),
            })
        }
        Err(error) => Err(error),
    }
}

/// 读取个人中心需要的身份字段。未登录属于正常状态，不当作错误；
/// 网络失败仍然上报，让界面能和“没登录”区分开。
pub async fn account_profile(api: &BilibiliApi) -> Result<AccountProfile, AppError> {
    match api.get_json("/x/web-interface/nav", &[]).await {
        Ok(value) => {
            let is_login = value
                .get("isLogin")
                .and_then(|value| value.as_bool())
                .unwrap_or(false);
            if !is_login {
                return Ok(anonymous_profile());
            }
            Ok(AccountProfile {
                stored: false,
                is_login: Some(true),
                checked_at_ms: Some(now_ms()),
                nickname: value
                    .get("uname")
                    .and_then(|value| value.as_str())
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(|name| name.to_string()),
                mid: value
                    .get("mid")
                    .and_then(|value| value.as_i64())
                    .filter(|mid| *mid > 0),
                face_url: value
                    .get("face")
                    .and_then(|value| value.as_str())
                    .and_then(normalize_face_url),
                stale: false,
            })
        }
        Err(error) if matches!(error.code, ErrorCode::AuthRequired | ErrorCode::AuthExpired) => {
            Ok(anonymous_profile())
        }
        Err(error) => Err(error),
    }
}

fn anonymous_profile() -> AccountProfile {
    AccountProfile {
        is_login: Some(false),
        checked_at_ms: Some(now_ms()),
        ..AccountProfile::default()
    }
}

/// 头像统一走 https：CSP 只放行 `https://*.hdslb.com`，
/// B 站 nav 接口有时下发 http 或协议相对地址。
pub fn normalize_face_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("//") {
        return Some(format!("https://{rest}"));
    }
    if let Some(rest) = trimmed.strip_prefix("http://") {
        return Some(format!("https://{rest}"));
    }
    if trimmed.starts_with("https://") {
        return Some(trimmed.to_string());
    }
    None
}

const PASSPORT_QR_GENERATE: &str = "/x/passport-login/web/qrcode/generate";
const PASSPORT_QR_POLL: &str = "/x/passport-login/web/qrcode/poll";
const QR_SOURCE: &str = "main-fe-header";
const MAX_QR_KEY_BYTES: usize = 128;

/// 申请登录二维码。只接受 https 链接，避免把任意地址编码进二维码。
pub async fn login_qrcode(api: &BilibiliApi) -> Result<QrLoginSession, AppError> {
    let data = api
        .get_json_passport(PASSPORT_QR_GENERATE, &[("source", QR_SOURCE.to_string())])
        .await?;
    let url = data
        .get("url")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| value.starts_with("https://"))
        .ok_or_else(|| AppError::new(ErrorCode::ApiChanged))?;
    let key = data
        .get("qrcode_key")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| is_safe_qr_key(value))
        .ok_or_else(|| AppError::new(ErrorCode::ApiChanged))?;
    Ok(QrLoginSession {
        url: url.to_string(),
        qrcode_key: key.to_string(),
    })
}

/// 轮询扫码状态。`confirmed` 时优先从 `Set-Cookie` 取凭据，
/// 回调地址参数作兜底；值保持原样（SESSDATA 里的 `%2C` 不能解码）。
pub async fn poll_login_qrcode(
    api: &BilibiliApi,
    qrcode_key: &str,
) -> Result<QrLoginPollResult, AppError> {
    let key = qrcode_key.trim();
    if !is_safe_qr_key(key) {
        return Err(AppError::new(ErrorCode::InvalidInput));
    }
    let (data, headers) = api
        .get_json_passport_with_headers(
            PASSPORT_QR_POLL,
            &[
                ("qrcode_key", key.to_string()),
                ("source", QR_SOURCE.to_string()),
            ],
        )
        .await?;
    let code = data.get("code").and_then(|value| {
        value
            .as_i64()
            .or_else(|| value.as_str().and_then(|raw| raw.parse::<i64>().ok()))
    });
    let status = match code {
        Some(0) => QrLoginStatus::Confirmed,
        Some(86101) => QrLoginStatus::Pending,
        Some(86090) => QrLoginStatus::Scanned,
        Some(86038) => QrLoginStatus::Expired,
        _ => return Err(AppError::new(ErrorCode::ApiChanged)),
    };
    let cookie = if status == QrLoginStatus::Confirmed {
        let from_headers = cookie_from_headers(&headers);
        let from_url = data
            .get("url")
            .and_then(|value| value.as_str())
            .and_then(|url| cookie_from_login_url(url).ok());
        Some(
            from_headers
                .or(from_url)
                .ok_or_else(|| AppError::new(ErrorCode::ApiChanged))?,
        )
    } else {
        None
    };
    Ok(QrLoginPollResult { status, cookie })
}

fn is_safe_qr_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= MAX_QR_KEY_BYTES
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

fn cookie_from_login_url(url: &str) -> Result<SecretCookie, AppError> {
    if !url.starts_with("https://") {
        return Err(AppError::new(ErrorCode::ApiChanged));
    }
    let query = url.split_once('?').map(|(_, query)| query).unwrap_or("");
    build_cookie(
        query_param(query, "SESSDATA"),
        query_param(query, "bili_jct"),
        query_param(query, "DedeUserID"),
        query_param(query, "DedeUserID__ckMd5"),
    )
    .ok_or_else(|| AppError::new(ErrorCode::ApiChanged))
}

/// 扫码成功时 B 站会在轮询响应里下发 `Set-Cookie`；
/// 回调地址可能只带部分参数，因此头优先。
fn cookie_from_headers(headers: &reqwest::header::HeaderMap) -> Option<SecretCookie> {
    let mut sessdata = None;
    let mut bili_jct = None;
    let mut dede_user_id = None;
    let mut ck_md5 = None;
    for value in headers.get_all(reqwest::header::SET_COOKIE) {
        let Ok(raw) = value.to_str() else {
            continue;
        };
        let Some((name, rest)) = raw.split_once('=') else {
            continue;
        };
        let cookie_value = rest.split(';').next().unwrap_or("").trim().to_string();
        match name.trim() {
            "SESSDATA" => sessdata = Some(cookie_value),
            "bili_jct" => bili_jct = Some(cookie_value),
            "DedeUserID" => dede_user_id = Some(cookie_value),
            "DedeUserID__ckMd5" => ck_md5 = Some(cookie_value),
            _ => {}
        }
    }
    build_cookie(sessdata, bili_jct, dede_user_id, ck_md5)
}

fn build_cookie(
    sessdata: Option<String>,
    bili_jct: Option<String>,
    dede_user_id: Option<String>,
    ck_md5: Option<String>,
) -> Option<SecretCookie> {
    let sessdata = sessdata.filter(|value| is_cookie_value(value))?;
    let mut cookie = format!("SESSDATA={sessdata}");
    for (name, value) in [
        ("bili_jct", bili_jct),
        ("DedeUserID", dede_user_id),
        ("DedeUserID__ckMd5", ck_md5),
    ] {
        if let Some(value) = value.filter(|value| is_cookie_value(value)) {
            cookie.push_str(&format!("; {name}={value}"));
        }
    }
    Some(SecretCookie::new(cookie))
}

fn query_param(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name).then(|| value.to_string())
    })
}

fn is_cookie_value(value: &str) -> bool {
    !value.is_empty()
        && !value
            .chars()
            .any(|c| matches!(c, ';' | ' ' | '\r' | '\n' | '\0' | '='))
}

#[cfg(test)]
mod tests;
