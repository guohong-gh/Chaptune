use chaptune_core::{track_builder::now_ms, AppError, AuthCheck, ErrorCode, SecretCookie};

use super::api::BilibiliApi;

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

#[cfg(test)]
mod tests;
